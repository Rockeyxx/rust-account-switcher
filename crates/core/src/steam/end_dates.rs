//! When the saved logins of Steam end, from the lines that Steam writes into `connection_log*.txt`.

use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};

use time::{Duration, OffsetDateTime, PrimitiveDateTime};

use crate::accounts::{Account, EndsFrom};
use crate::dates::{steam_line_time, steam_login_time};
use crate::error::{Cause, Error, Result};
use crate::fsutil;
use crate::os::Clock;

/// Steam renews a login only if it is used in this time before its end.
pub(super) const RENEWED_BEFORE_END: Duration = Duration::days(60);
/// The shortest life that was measured for a login with "Remember me". The longest was 212 days.
const LIFE: Duration = Duration::days(210);
const LIFE_IF_NOT_REMEMBERED: Duration = Duration::days(30);
/// Steam saves a new login some seconds after the logon. 4 were measured.
const SAVED_WITHIN: Duration = Duration::minutes(1);
/// A line that is further in the future was written while the clock of the PC was wrong.
const WRONG_CLOCK: Duration = Duration::days(1);

/// The number of an account in Steam's log. It is the lower half of the SteamID64.
pub type Number = u32;

pub fn number_of(steam_id: &str) -> Option<Number> {
    const FIRST: u64 = 0x0110_0001_0000_0000;
    let number = steam_id.trim().parse::<u64>().ok()?.checked_sub(FIRST)?;
    number.try_into().ok()
}

/// A line that says something about a login.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Line {
    at: PrimitiveDateTime,
    account: Number,
    event: Event,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// Steam uses a login that ends at this local time.
    Uses(PrimitiveDateTime),
    LoggedOn,
    /// The login is no longer good, and the user has to sign in again.
    Refused,
    /// Another reason, such as no connection. It says nothing about the login.
    Failed,
}

impl Line {
    fn read(line: &str) -> Option<Self> {
        const ANSWER: &str = "] RecvMsgClientLogOnResponse() : ";
        let (at, rest) = line.strip_prefix('[')?.split_once(']')?;
        let (_, rest) = rest.split_once("[U:1:")?;
        let (account, _) = rest.split_once(']')?;
        let event = if let Some((_, answer)) = rest.split_once(ANSWER) {
            match answer.trim_end() {
                "processing complete" => Event::LoggedOn,
                a if a.ends_with("'License expired'") || a.ends_with("'Access Denied'") => {
                    Event::Refused
                }
                _ => Event::Failed,
            }
        } else if line.contains("Using JWT ") {
            let (_, ends) = rest.split_once("expiry: ")?;
            Event::Uses(steam_login_time(ends.trim_end())?)
        } else {
            return None;
        };
        Some(Self {
            at: steam_line_time(at)?,
            account: account.parse().ok()?,
            event,
        })
    }
}

/// What Steam's logs say about the login of one account.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct History {
    /// The last end date, with the time of its line.
    date: Option<(OffsetDateTime, OffsetDateTime)>,
    logon: Option<Logon>,
    /// Steam has refused the login, and nobody has signed in since.
    refused: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Logon {
    at: OffsetDateTime,
    /// The end of the login that Steam used for it. Nothing after a sign-in with a password.
    ends: Option<OffsetDateTime>,
}

impl History {
    pub fn last_logon(&self) -> Option<OffsetDateTime> {
        self.logon.map(|logon| logon.at)
    }
}

/// Reads all logs in Steam's folder.
pub fn read(folder: &Path, clock: &(impl Clock + ?Sized)) -> Result<BTreeMap<Number, History>> {
    Ok(histories(read_logs(folder, lines)?, clock))
}

fn histories(
    mut logs: Vec<VecDeque<Line>>,
    clock: &(impl Clock + ?Sized),
) -> BTreeMap<Number, History> {
    let latest = clock.now() + WRONG_CLOCK;
    for log in &mut logs {
        log.retain(|line| clock.local_to_utc(line.at) <= latest);
    }
    let mut histories = BTreeMap::<_, History>::new();
    let mut used = BTreeMap::new();
    for line in in_order(logs) {
        let at = clock.local_to_utc(line.at);
        let history = histories.entry(line.account).or_default();
        match line.event {
            Event::Uses(ends) => {
                let ends = clock.local_to_utc(ends);
                history.date = Some((at, ends));
                used.insert(line.account, ends);
            }
            Event::LoggedOn => {
                let ends = used.remove(&line.account);
                history.logon = Some(Logon { at, ends });
                history.refused = None;
            }
            Event::Refused => {
                used.remove(&line.account);
                history.refused = Some(at);
            }
            Event::Failed => {
                used.remove(&line.account);
            }
        }
    }
    histories
}

/// Puts the lines of all logs together by their time. The lines of one log stay in their order,
/// because the clock can have been set back between two of them.
fn in_order(mut logs: Vec<VecDeque<Line>>) -> Vec<Line> {
    let next = || {
        let logs = logs.iter_mut().filter(|log| !log.is_empty());
        let earliest = logs.min_by_key(|log| log.front().map(|line| line.at));
        earliest?.pop_front()
    };
    std::iter::from_fn(next).collect()
}

fn logs(folder: &Path) -> Result<Vec<PathBuf>> {
    let folder = folder.join("logs");
    let failed = |error| Error::system(|| format!("read {}", folder.display()))(error);
    let entries = match fs::read_dir(&folder).map_err(failed) {
        Err(error) if error.cause() == Some(Cause::NotFound) => return Ok(Vec::new()),
        entries => entries?,
    };
    let mut logs = Vec::new();
    for entry in entries {
        let path = entry.map_err(failed)?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if name.starts_with("connection_log") && name.ends_with(".txt") {
            logs.push(path);
        }
    }
    // `connection_log.previous.txt` comes before `connection_log.txt`, as it was written first.
    logs.sort();
    Ok(logs)
}

/// The lines of all logs. A log that was full and the one after it count as one, because the clock
/// can have been set back between them.
fn read_logs(
    folder: &Path,
    lines: impl Fn(&[u8]) -> VecDeque<Line>,
) -> Result<Vec<VecDeque<Line>>> {
    let mut all = BTreeMap::<_, VecDeque<_>>::new();
    for log in logs(folder)? {
        let name = log.file_name().unwrap_or_default().to_string_lossy();
        let name = name.replace(".previous.", ".");
        all.entry(name).or_default().extend(lines(&read_log(&log)?));
    }
    Ok(all.into_values().collect())
}

fn read_log(log: &Path) -> Result<Vec<u8>> {
    match fsutil::read(log) {
        // Steam has just renamed it.
        Err(error) if error.cause() == Some(Cause::NotFound) => Ok(Vec::new()),
        bytes => bytes,
    }
}

fn lines(bytes: &[u8]) -> VecDeque<Line> {
    let text = String::from_utf8_lossy(bytes);
    text.lines().filter_map(Line::read).collect()
}

/// How far Steam's logs go now, to find what it writes from here on. The time of a line cannot
/// tell this, because the clock can change.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LogEnd(Vec<Start>);

/// The length of a log and its checksum. The name does not count, because Steam renames a log that
/// is full.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Start {
    length: usize,
    checksum: u32,
}

impl LogEnd {
    pub fn now(folder: &Path) -> Result<Self> {
        let mut ends = Vec::new();
        for log in logs(folder)? {
            let bytes = read_log(&log)?;
            ends.push(Start {
                length: bytes.len(),
                checksum: crc32fast::hash(&bytes),
            });
        }
        // An empty log is the beginning of every other one.
        ends.sort_by_key(|end| std::cmp::Reverse(end.length));
        Ok(Self(ends))
    }

    /// What has happened since then, in order.
    pub fn events_since(&self, folder: &Path) -> Result<Vec<(Number, Event)>> {
        let new = read_logs(folder, |bytes| {
            let known = self.0.iter().find(|end| {
                let start = bytes.get(..end.length);
                start.is_some_and(|start| crc32fast::hash(start) == end.checksum)
            });
            lines(&bytes[known.map_or(0, |end| end.length)..])
        })?;
        let new = in_order(new).into_iter();
        Ok(new.map(|line| (line.account, line.event)).collect())
    }
}

/// What `local.vdf` says about the login of an account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Saved {
    /// The file cannot be read, so only the dates count.
    Unknown,
    Missing,
    /// It is there, with this checksum.
    There(u32),
}

/// Brings the end date of an account up to date.
pub fn update(
    account: &mut Account,
    history: &History,
    saved: Saved,
    remembered: bool,
    now: OffsetDateTime,
) {
    let life = if remembered {
        LIFE
    } else {
        LIFE_IF_NOT_REMEMBERED
    };
    let ended_before = account.ends.filter(|ends| *ends <= now);
    let counted = (account.ends_from == Some(EndsFrom::Counted)).then_some(account.ends);
    let counted_from = history.logon.map(|logon| logon.at).filter(|at| {
        // The mark for "Remember me" can have changed since then.
        let lives = [LIFE, LIFE_IF_NOT_REMEMBERED].map(|life| Some(*at + life));
        counted.is_some_and(|ends| lives.contains(&ends))
    });

    // Steam logs the date at the start of a logon, so this one was logged before the renewal. After
    // another logon, only the longest life tells when that was.
    let is_old = |at| {
        counted_from.is_some_and(|from| at <= from)
            || counted.flatten().is_some_and(|ends| at <= ends - LIFE)
    };
    if let Some((_, ends)) = history.date.filter(|(at, _)| !is_old(*at)) {
        account.ends = Some(ends);
        account.ends_from = Some(EndsFrom::Logged);
    }
    if let Saved::There(new) = saved {
        let changed = match account.entry.replace(new) {
            Some(old) => old != new,
            // Steam logs a date whenever it uses a saved login. Without one, or with one that had
            // passed by then, the last logon was a sign-in with a password.
            None => history.logon.is_some_and(|logon| {
                let date = history.date;
                date.is_none_or(|(_, ends)| ends <= logon.at)
            }),
        };
        if let Some(logon) = history.logon.filter(|_| changed)
            && history.date.is_none_or(|(at, _)| at <= logon.at)
            && logon
                .ends
                .is_none_or(|ends| ends - logon.at < RENEWED_BEFORE_END)
        {
            account.ends = Some(logon.at + life);
            account.ends_from = Some(EndsFrom::Counted);
        }
    }
    let is_new = history
        .last_logon()
        .is_some_and(|logon| now - logon <= SAVED_WITHIN);
    let ended = match (history.refused, saved) {
        (Some(refused), _) => Some(refused.min(now)),
        (None, Saved::Missing) if !is_new => Some(ended_before.unwrap_or(now)),
        _ => None,
    };
    if let Some(ended) = ended {
        account.ends = Some(account.ends.map_or(ended, |ends| ends.min(ended)));
        account.ends_from = Some(EndsFrom::Logged);
    }
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;
    use crate::dates::days_left;
    use crate::os::fake::Fake;

    const GRIZZLY: Number = 1;

    /// A line of the log. Its time and the end date are local, 3 hours after UTC.
    fn uses(at: &str, account: Number, ends: &str) -> String {
        format!(
            "[{at}] [Connecting, 4, 0] Using JWT 1234567890, persistence: 1, steamid: \
             [U:1:{account}], issued: Sat Aug  1 18:00:03 2026, expiry: {ends}\r\n"
        )
    }

    fn logged_on(at: &str, account: Number) -> String {
        answer(at, account, "processing complete")
    }

    fn answer(at: &str, account: Number, answer: &str) -> String {
        format!(
            "[{at}] [Logged On, 4, 1] [U:1:{account}] RecvMsgClientLogOnResponse() : {answer}\r\n"
        )
    }

    fn history(log: &str) -> History {
        let clock = Fake::new("/unused");
        let lines = log.lines().filter_map(Line::read).collect();
        let mut histories = histories(vec![lines], &clock);
        histories.remove(&GRIZZLY).unwrap_or_default()
    }

    const NOW: OffsetDateTime = datetime!(2026-12-22 06:00 UTC);

    fn updated(account: &Account, log: &str, saved: Saved) -> Account {
        let mut account = account.clone();
        update(&mut account, &history(log), saved, true, NOW);
        account
    }

    fn left(account: &Account) -> Option<u32> {
        account.ends.and_then(|ends| days_left(ends, NOW))
    }

    #[test]
    fn a_number_is_the_lower_half_of_the_id() {
        assert_eq!(number_of("76561197960265729"), Some(1));
        assert_eq!(number_of(" 76561202255233023 "), Some(u32::MAX));
        for id in ["", "1", "76561202255233024", "76561197960265727", "x"] {
            assert_eq!(number_of(id), None, "{id}");
        }
    }

    #[test]
    fn only_these_lines_count() {
        let read = |line: &str| Line::read(line).map(|line| (line.account, line.event));
        assert_eq!(
            read(&uses("2026-08-01 18:00:05", 7, "Sun Feb 28 18:00:03 2027")),
            Some((7, Event::Uses(datetime!(2027-02-28 18:00:03))))
        );
        let at = "2026-08-01 18:00:05";
        assert_eq!(read(&logged_on(at, 7)), Some((7, Event::LoggedOn)));
        for refusal in ["'License expired'", "'Access Denied'"] {
            let line = answer(at, 7, &format!("[I:0:0] {refusal}"));
            assert_eq!(read(&line), Some((7, Event::Refused)), "{line}");
        }
        let failed = answer(at, 7, "[I:0:0] 'No Connection'");
        assert_eq!(read(&failed), Some((7, Event::Failed)));
        for line in [
            "",
            "[2026-08-01 18:00:05] [U:1:7] something else",
            "[2026-08-01 18:00:05] Using JWT 1, steamid: [U:1:7], expiry: Sun Feb 28 18:0",
            "[2026-08-01] [U:1:7] RecvMsgClientLogOnResponse() : processing complete",
            "[2026-08-01 18:00:05] [U:1:99999999999] RecvMsgClientLogOnResponse() : processing complete",
        ] {
            assert_eq!(read(line), None, "{line}");
        }
    }

    /// Steam opened the account in the morning with a login that ends on this day.
    fn opened(ends: &str) -> String {
        uses("2026-12-20 09:00:00", GRIZZLY, ends) + &logged_on("2026-12-20 09:00:02", GRIZZLY)
    }

    #[test]
    fn the_last_date_in_the_log_counts() {
        let old = uses("2026-08-01 18:00:05", GRIZZLY, "Sun Feb 28 18:00:03 2027");
        let of_another = uses("2026-12-21 18:00:05", 2, "Mon Mar  1 18:00:03 2027");
        let short = opened("Tue Jan 19 09:00:00 2027");
        let account = updated(
            &Account::default(),
            &(old + &short + &of_another),
            Saved::Unknown,
        );
        assert_eq!(account.ends, Some(datetime!(2027-01-19 06:00 UTC)));
        assert_eq!(account.ends_from, Some(EndsFrom::Logged));
        assert_eq!(left(&account), Some(28));
        // The log is new, so the date stays as it was.
        assert_eq!(updated(&account, "", Saved::Unknown), account);
        assert_eq!(updated(&Account::default(), "", Saved::There(5)).ends, None);
    }

    #[test]
    fn a_renewal_is_noticed_only_in_the_last_60_days() {
        let account = Account {
            entry: Some(5),
            ..Account::default()
        };
        // 60 days and 59 days, 23:59:59 after the logon at 09:00:02
        for (ends, renewed) in [
            ("Thu Feb 18 09:00:02 2027", false),
            ("Thu Feb 18 09:00:01 2027", true),
        ] {
            let same = updated(&account, &opened(ends), Saved::There(5));
            assert_eq!(same.ends_from, Some(EndsFrom::Logged), "{ends}");
            let changed = updated(&account, &opened(ends), Saved::There(6));
            assert_eq!(changed.entry, Some(6));
            assert_eq!(changed.ends_from == Some(EndsFrom::Counted), renewed);
            assert_eq!(left(&changed), Some(if renewed { 208 } else { 58 }));
        }
    }

    #[test]
    fn a_counted_date_stays_until_steam_logs_a_new_one() {
        let account = Account {
            entry: Some(5),
            ..Account::default()
        };
        let log = opened("Tue Jan 19 09:00:00 2027");
        let counted = updated(&account, &log, Saved::There(6));
        assert_eq!(counted.ends, Some(datetime!(2027-07-18 06:00:02 UTC)));
        assert_eq!(updated(&counted, &log, Saved::There(6)), counted);
        assert_eq!(updated(&counted, &log, Saved::Unknown), counted);

        let next = uses("2026-12-21 09:00:00", GRIZZLY, "Mon Jul 19 09:00:00 2027");
        let logged = updated(&counted, &(log + &next), Saved::There(6));
        assert_eq!(logged.ends, Some(datetime!(2027-07-19 06:00 UTC)));
        assert_eq!(logged.ends_from, Some(EndsFrom::Logged));
    }

    #[test]
    fn a_refused_login_has_ended_until_the_next_sign_in() {
        let refused = uses("2026-12-20 09:00:00", GRIZZLY, "Sun Feb 28 18:00:03 2027")
            + &answer("2026-12-20 09:00:02", GRIZZLY, "[I:0:0] 'Access Denied'");
        let account = Account {
            entry: Some(5),
            ..Account::default()
        };
        let ended = updated(&account, &refused, Saved::There(5));
        assert_eq!(ended.ends, Some(datetime!(2026-12-20 06:00:02 UTC)));
        assert_eq!(updated(&ended, &refused, Saved::There(5)), ended);

        // The user types the password, and Steam logs no date for this.
        let again = refused + &logged_on("2026-12-20 09:05:00", GRIZZLY);
        let new = updated(&ended, &again, Saved::There(6));
        assert_eq!(new.ends_from, Some(EndsFrom::Counted));
        assert_eq!(left(&new), Some(208));
    }

    #[test]
    fn a_date_before_a_failed_logon_does_not_belong_to_the_next_one() {
        let log = uses("2026-12-20 09:00:00", GRIZZLY, "Mon Mar  1 18:00:03 2027")
            + &answer("2026-12-20 09:00:02", GRIZZLY, "[I:0:0] 'No Connection'")
            + &logged_on("2026-12-20 09:05:00", GRIZZLY);
        let account = Account {
            entry: Some(5),
            ..Account::default()
        };
        assert_eq!(left(&updated(&account, &log, Saved::There(5))), Some(69));
        assert_eq!(left(&updated(&account, &log, Saved::There(6))), Some(208));
    }

    #[test]
    fn a_counted_login_can_be_refused() {
        let account = Account {
            ends: Some(NOW + Duration::days(100)),
            ends_from: Some(EndsFrom::Counted),
            ..Account::default()
        };
        // The clock of the PC was an hour ahead.
        let refused = answer("2026-12-22 10:00:00", GRIZZLY, "[I:0:0] 'Access Denied'");
        let ended = updated(&account, &refused, Saved::Unknown);
        assert_eq!(
            (ended.ends, ended.ends_from),
            (Some(NOW), Some(EndsFrom::Logged))
        );
    }

    #[test]
    fn a_login_without_an_entry_has_ended() {
        let log = opened("Sun Feb 28 18:00:03 2027");
        let account = updated(&Account::default(), &log, Saved::There(5));
        assert_eq!(left(&account), Some(68));
        let ended = updated(&account, &log, Saved::Missing);
        assert_eq!((ended.ends, ended.entry), (Some(NOW), Some(5)));
        // It must not look like a new change every time.
        let mut later = ended.clone();
        update(
            &mut later,
            &history(&log),
            Saved::Missing,
            true,
            NOW + Duration::DAY,
        );
        assert_eq!(later, ended);
        assert_eq!(left(&updated(&ended, &log, Saved::There(5))), Some(68));
    }

    #[test]
    fn a_new_account_counts_from_its_first_sign_in() {
        // Steam saves the login some seconds after the logon.
        let log = logged_on("2026-12-22 08:59:30", GRIZZLY);
        let waiting = updated(&Account::default(), &log, Saved::Missing);
        assert_eq!((waiting.ends, waiting.entry), (None, None));
        let new = updated(&waiting, &log, Saved::There(5));
        assert_eq!(left(&new), Some(209));
        assert_eq!(new.ends_from, Some(EndsFrom::Counted));

        // A minute is enough for Steam.
        let log = logged_on("2026-12-22 08:58:59", GRIZZLY);
        let ended = updated(&Account::default(), &log, Saved::Missing);
        assert_eq!(ended.ends, Some(NOW));
        // Something was slower all the same.
        assert_eq!(left(&updated(&ended, &log, Saved::There(5))), Some(209));

        // It was in Steam before, and that login has ended.
        let log = uses("2026-08-01 18:00:05", GRIZZLY, "Sat Oct 31 18:00:03 2026") + &log;
        assert_eq!(
            left(&updated(&Account::default(), &log, Saved::There(5))),
            Some(209)
        );

        // An account that has been there for long: Steam used a login with a date, and nobody knows
        // if it was renewed.
        let old = opened("Tue Jan 19 09:00:00 2027");
        let found = updated(&Account::default(), &old, Saved::There(5));
        assert_eq!(left(&found), Some(28));
    }

    #[test]
    fn a_counted_date_stays_after_a_sign_in_with_a_password() {
        let account = Account {
            entry: Some(5),
            ..Account::default()
        };
        let log = opened("Thu Dec 24 09:00:00 2026");
        let counted = updated(&account, &log, Saved::There(6));
        assert_eq!(left(&counted), Some(208));
        let log = log + &logged_on("2026-12-21 09:00:00", GRIZZLY);
        assert_eq!(updated(&counted, &log, Saved::There(6)), counted);
        assert_eq!(left(&updated(&counted, &log, Saved::There(7))), Some(209));
    }

    #[test]
    fn a_login_without_remember_me_lasts_30_days() {
        let mut account = Account {
            entry: Some(5),
            ..Account::default()
        };
        let log = history(&logged_on("2026-12-20 09:00:02", GRIZZLY));
        for _ in 0..2 {
            update(&mut account, &log, Saved::There(6), false, NOW);
            assert_eq!(left(&account), Some(28));
        }

        // An older date does not come back when the account gets the mark "Remember me".
        let log = uses("2026-12-20 09:00:00", GRIZZLY, "Thu Dec 24 18:00:03 2026")
            + &logged_on("2026-12-20 09:00:02", GRIZZLY);
        assert_eq!(left(&updated(&account, &log, Saved::There(6))), Some(28));
    }

    #[test]
    fn lines_from_a_wrong_clock_do_not_count() {
        let future = uses("2029-01-01 09:00:00", GRIZZLY, "Sun Feb 28 18:00:03 2027")
            + &answer("2029-01-01 09:00:02", GRIZZLY, "[I:0:0] 'License expired'");
        let log = future + &opened("Mon Mar  1 18:00:03 2027");
        let account = updated(&Account::default(), &log, Saved::Unknown);
        assert_eq!(left(&account), Some(69));
    }

    #[test]
    fn a_sign_in_after_a_refusal_counts_although_the_clock_was_set_back() {
        let log = answer("2026-12-20 12:00:00", GRIZZLY, "[I:0:0] 'Access Denied'")
            + &logged_on("2026-12-20 11:00:00", GRIZZLY);
        assert_eq!(history(&log).refused, None);
    }

    #[test]
    fn the_lines_of_several_logs_are_put_together_by_their_time() {
        let refused = |at| answer(at, GRIZZLY, "[I:0:0] 'Access Denied'");
        let log = |text: String| lines(text.as_bytes());
        let one = refused("2026-12-20 09:00:00") + &refused("2026-12-20 11:00:00");
        let other = logged_on("2026-12-20 10:00:00", GRIZZLY);
        for logs in [[one.clone(), other.clone()], [other, one]] {
            let events: Vec<_> = in_order(logs.map(log).into());
            let events: Vec<_> = events.iter().map(|line| line.event).collect();
            assert_eq!(events, [Event::Refused, Event::LoggedOn, Event::Refused]);
        }
    }

    #[test]
    fn a_full_log_comes_first_although_the_clock_was_set_back() {
        let folder = tempfile::tempdir().unwrap();
        let steam = folder.path();
        let log = steam.join("logs").join("connection_log.txt");
        fs::create_dir(steam.join("logs")).unwrap();
        let end = LogEnd::now(steam).unwrap();
        let full = log.with_file_name("connection_log.previous.txt");
        fs::write(full, logged_on("2026-12-20 12:00:00", GRIZZLY)).unwrap();
        let refused = answer("2026-12-20 11:00:00", GRIZZLY, "[I:0:0] 'Access Denied'");
        fs::write(&log, refused).unwrap();

        let events = end.events_since(steam).unwrap();
        let events: Vec<_> = events.into_iter().map(|(_, event)| event).collect();
        assert_eq!(events, [Event::LoggedOn, Event::Refused]);
        let histories = read(steam, &Fake::new("/unused")).unwrap();
        assert!(histories[&GRIZZLY].refused.is_some());
    }

    #[test]
    fn new_lines_are_found_in_every_log() {
        let folder = tempfile::tempdir().unwrap();
        let steam = folder.path();
        assert_eq!(LogEnd::now(steam).unwrap(), LogEnd::default());
        assert!(read(steam, &Fake::new("/unused")).unwrap().is_empty());

        let log = steam.join("logs").join("connection_log.txt");
        fs::create_dir(steam.join("logs")).unwrap();
        fs::write(&log, logged_on("2026-12-20 09:00:02", 1)).unwrap();
        fs::write(
            steam.join("logs").join("other.txt"),
            logged_on("2026-12-20 09:00:02", 9),
        )
        .unwrap();
        let end = LogEnd::now(steam).unwrap();
        assert_eq!(end.events_since(steam).unwrap(), []);

        // The clock was set back, and still the line is a new one.
        let text = fs::read_to_string(&log).unwrap() + &logged_on("2026-12-19 09:00:02", 2);
        fs::write(&log, text).unwrap();
        assert_eq!(end.events_since(steam).unwrap(), [(2, Event::LoggedOn)]);

        // The file was full, and Steam has begun a new one.
        fs::rename(&log, log.with_file_name("connection_log.previous.txt")).unwrap();
        fs::write(&log, logged_on("2026-12-21 09:00:02", 3)).unwrap();
        let events = end.events_since(steam).unwrap();
        assert_eq!(events, [(2, Event::LoggedOn), (3, Event::LoggedOn)]);
        assert_eq!(read(steam, &Fake::new("/unused")).unwrap().len(), 3);
    }
}
