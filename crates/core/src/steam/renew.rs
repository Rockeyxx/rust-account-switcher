//! Renews saved logins by opening Steam, for one account after the other, and then goes back to the
//! earlier one. Also keeps `renew.json`.
//!
//! Steam saves a login again some seconds after a logon in its last 60 days, but it logs the new end
//! date only at the next logon. So each account is opened twice, and only this date proves the
//! renewal.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::{Date, OffsetDateTime};

use crate::accounts::Account;
use crate::error::{Cause, Error, Problem, Result};
use crate::fsutil;
use crate::journal::Kind;
use crate::launcher::{Confirmation, LoginNow, Progress, Step};
use crate::steam::end_dates::RENEWED_BEFORE_END;
use crate::switch::{Again, Done, Reached, Run, Stopped, Work, caught, launcher_call};
use crate::vault::random_name;

/// How long the app waits for Steam to save a login again, and for the new date in its log.
const SAVES_WITHIN: Duration = Duration::from_secs(60);
const PAUSE: Duration = Duration::from_millis(500);

/// What came out for one login.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// It has 60 days or more again. `ends` of the account says until when.
    Renewed,
    /// It had 60 days or more already, so nothing was done.
    NotNeeded,
    /// Steam has accepted the login, but not renewed it.
    NotRenewed,
    /// The login has ended. Only a new sign-in helps.
    Refused,
}

/// Why a renewal went back before all logins had their turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Early {
    /// The user has pressed Cancel or come back, or the app has to end.
    Cancelled,
    /// Steam did not log on in time. The reason is Steam or the network, and not this login.
    NotConfirmed,
}

/// Which logins to renew.
pub struct Order<'a> {
    pub accounts: &'a [String],
    /// Whether the daily check has started it. Then nobody is there to answer a question.
    pub automatic: bool,
    pub file: &'a RenewFile,
}

/// The caller has made sure that there is no note of another job.
pub fn run(work: Work<'_>, order: &Order<'_>) -> Result<Done, Stopped> {
    let mut run = Run::new(work);
    run.renews = true;
    let mut logins = Vec::new();
    let done = if order.automatic {
        order.file.begins(run.started)
    } else {
        Ok(())
    };
    let done = done.and_then(|()| caught(|| run.renew(order, &mut logins)));
    let result = match done {
        Ok(early) => run.go_back().map(|()| Done::Renewed { logins, early }),
        Err(error) => Err(run.back(error)),
    };
    let was_stopped = match &result {
        Ok(done) => matches!(
            done,
            Done::Renewed {
                early: Some(Early::NotConfirmed),
                ..
            }
        ),
        Err(stopped) => !matches!(stopped.error, Error::Cancelled),
    };
    if order.automatic {
        let written = if was_stopped {
            order.file.has_stopped(run.work.system.now())
        } else {
            order.file.has_ended()
        };
        run.log_error("renew_file", written);
    }
    run.log_end(&result);
    result
}

impl Run<'_> {
    fn renew(
        &mut self,
        order: &Order<'_>,
        logins: &mut Vec<(Account, Outcome)>,
    ) -> Result<Option<Early>> {
        self.step(Step::Checking);
        if self.work.launcher.find().is_none() {
            return Err(Problem::LauncherNotFound.into());
        }
        self.was_open = self.work.launcher.is_open()?;
        self.refresh();
        let saved = self.work.accounts.read()?;
        let mut accounts = saved.of(self.key()).to_vec();
        accounts.retain(|a| a.removed_at.is_none() && order.accounts.contains(&a.id));
        // An unknown date comes first, because this login can end at any time.
        accounts.sort_by_key(|account| account.ends);
        for account in accounts {
            if self.display.cancelled() {
                return Ok(Some(Early::Cancelled));
            }
            self.display.account(&account.id);
            let Some(outcome) = self.renew_one(&account)? else {
                // During an update of Steam, Cancel ends the wait for the logon as well.
                return Ok(Some(if self.display.cancelled() {
                    Early::Cancelled
                } else {
                    Early::NotConfirmed
                }));
            };
            let last = Try {
                at: self.work.system.now(),
                outcome,
                told: !order.automatic,
            };
            // Without this, the daily check could renew the same login without end.
            let written = order.file.tried(&account.id, last);
            if order.automatic {
                written?;
            } else {
                self.log_error("renew_file", written);
            }
            self.refresh();
            let saved = self.work.accounts.read().ok();
            let saved = saved.and_then(|saved| saved.find(self.key(), &account.id).cloned());
            logins.push((saved.unwrap_or(account), outcome));
        }
        Ok(None)
    }

    /// Nothing means that Steam did not log on in time.
    fn renew_one(&mut self, account: &Account) -> Result<Option<Outcome>> {
        let (first, before) = match self.open_as(account)? {
            Opened::Refused => return Ok(Some(Outcome::Refused)),
            Opened::NotConfirmed => return Ok(None),
            Opened::As { now, before } => (now, before),
        };
        if self.is_long(first.ends) {
            return Ok(Some(Outcome::NotNeeded));
        }
        // Without a readable entry, only the new date can tell.
        let can_tell = before.is_some();
        let is_new = |now: &LoginNow| now.entry.is_some() && now.entry != before;
        let saved = self.wait_for(account, is_new)?;
        if can_tell && !saved {
            return Ok(Some(Outcome::NotRenewed));
        }
        // The new entry belongs to this logon. After the next one, a date that has not changed would
        // look older than the renewal.
        self.refresh();
        let long = match self.open_as(account)? {
            Opened::Refused => return Ok(Some(Outcome::Refused)),
            // The next login shows whether Steam or the network is the reason.
            Opened::NotConfirmed => None,
            Opened::As { .. } => {
                self.wait_for(account, |now| now.ends.is_some())?;
                let ends = self.work.launcher.login_now(account)?.ends;
                ends.map(|ends| self.is_long(Some(ends)))
            }
        };
        // Until Steam logs a date, the app counts 210 days, if it has seen that the login is new.
        Ok(Some(if long.unwrap_or(can_tell) {
            Outcome::Renewed
        } else {
            Outcome::NotRenewed
        }))
    }

    /// Closes Steam and opens it as this account.
    fn open_as(&mut self, account: &Account) -> Result<Opened> {
        // Asked each time, because a game can have been started in between.
        match launcher_call!(self, check(Some(account))) {
            Err(Error::Problem(Problem::LoginUnusable)) => return Ok(Opened::Refused),
            other => other?,
        }
        let is_first = self.reached == Reached::Start;
        if is_first {
            self.reached = Reached::Closed;
        }
        self.step(Step::Closing);
        launcher_call!(self, close())?;
        if is_first {
            self.save_previous()?;
        }
        let before = self.work.launcher.login_now(account)?.entry;
        self.write(Kind::Renew, Some(account))?;
        self.mark_opened()?;
        self.step(Step::Starting);
        launcher_call!(self, start(true))?;
        self.step(Step::Confirming);
        Ok(match launcher_call!(self, confirm(account))? {
            Confirmation::Confirmed => Opened::As {
                now: self.work.launcher.login_now(account)?,
                before,
            },
            Confirmation::Refused => Opened::Refused,
            Confirmation::NotConfirmed => Opened::NotConfirmed,
        })
    }

    fn wait_for(&self, account: &Account, is_there: impl Fn(&LoginNow) -> bool) -> Result<bool> {
        let system = self.work.system;
        let end = system.now() + SAVES_WITHIN;
        loop {
            if is_there(&self.work.launcher.login_now(account)?) {
                return Ok(true);
            }
            if system.now() >= end {
                return Ok(false);
            }
            system.sleep(PAUSE);
        }
    }

    fn is_long(&self, ends: Option<OffsetDateTime>) -> bool {
        ends.is_some_and(|ends| ends - self.work.system.now() >= RENEWED_BEFORE_END)
    }

    /// Brings the end dates in the app's list up to date.
    fn refresh(&self) {
        let refreshed = self.work.accounts.change(|accounts| {
            let accounts = accounts.of_mut(self.key());
            self.work.launcher.refresh(accounts)
        });
        self.log_error("refresh", refreshed.and_then(|result| result));
    }

    /// After the last login. If nothing was closed, there is nothing to go back to.
    fn go_back(&mut self) -> Result<(), Stopped> {
        if self.reached == Reached::Start {
            return Ok(());
        }
        self.put_previous_back(self.was_open)?;
        self.finish(true)
            .map_err(|error| self.stopped(error, Again::Open))
    }
}

enum Opened {
    As {
        now: LoginNow,
        /// Checksum of the saved login right before this start.
        before: Option<u32>,
    },
    Refused,
    NotConfirmed,
}

// renew.json

/// What the app remembers about renewals and notifications.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) code: Option<Code>,
    /// The day of the last check that came to its end.
    #[serde(with = "day::option")]
    pub last_check: Option<Date>,
    #[serde(with = "day::option")]
    pub last_notified: Option<Date>,
    /// When the last automatic renewal was stopped. After a crash, when it began.
    #[serde(with = "time::serde::rfc3339::option")]
    pub stopped_at: Option<OffsetDateTime>,
    /// How many of them were stopped in a row.
    pub stops: u32,
    /// The last try of each login, by the ID of the account.
    pub tries: BTreeMap<String, Try>,
}

time::serde::format_description!(day, Date, "[year]-[month]-[day]");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Try {
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
    pub outcome: Outcome,
    /// Whether the user knows about it.
    pub told: bool,
}

/// The one-time code of the latest notification, and the logins that it named.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Code {
    code: String,
    accounts: Vec<String>,
}

#[derive(Serialize)]
struct Written {
    version: u64,
    #[serde(flatten)]
    state: State,
}

const VERSION: u64 = 1;
const CODE_LENGTH: usize = 32;

/// `renew.json`. It has no second copy like the other files, because an older copy could bring back
/// a code that was used already.
pub struct RenewFile {
    path: PathBuf,
    changing: Mutex<()>,
}

impl RenewFile {
    pub fn new(folder: &Path) -> Self {
        Self {
            path: folder.join("renew.json"),
            changing: Mutex::new(()),
        }
    }

    /// A damaged file counts as an empty one, so no code is valid.
    pub fn read(&self) -> Result<State> {
        let bytes = match fsutil::read(&self.path) {
            Err(error) if error.cause() == Some(Cause::NotFound) => return Ok(State::default()),
            bytes => bytes?,
        };
        let Ok(json) = serde_json::from_slice::<Value>(&bytes) else {
            return Ok(State::default());
        };
        match json.get("version").and_then(Value::as_u64) {
            Some(version) if version > VERSION => Err(Problem::DataFromNewerVersion.into()),
            Some(VERSION) => Ok(serde_json::from_value(json).unwrap_or_default()),
            _ => Ok(State::default()),
        }
    }

    fn change<R>(&self, change: impl FnOnce(&mut State) -> R) -> Result<R> {
        let _one_at_a_time = self.changing.lock().unwrap_or_else(|e| e.into_inner());
        let mut state = self.read()?;
        let result = change(&mut state);
        let written = Written {
            version: VERSION,
            state,
        };
        let bytes = serde_json::to_vec_pretty(&written)
            .map_err(|_| Error::unexpected("the renewals cannot be written as JSON"))?;
        fsutil::write(&self.path, &bytes)?;
        Ok(result)
    }

    /// Makes the code for a new notification. The code of an older one is not valid any more.
    pub fn new_code(&self, accounts: Vec<String>) -> Result<String> {
        let code = random_name()? + &random_name()?;
        self.change(|state| {
            state.code = Some(Code {
                code: code.clone(),
                accounts,
            });
        })?;
        Ok(code)
    }

    /// The logins of the notification with this code, but only once. Nothing for any other code.
    pub fn take(&self, code: &str) -> Result<Option<Vec<String>>> {
        // If the file cannot be written, the code could be used again, so it does not count then.
        self.change(|state| {
            let taken = state.code.take_if(|saved| is_same(&saved.code, code));
            taken.map(|taken| taken.accounts)
        })
    }

    /// The notification of this day was shown.
    pub fn notified(&self, day: Date) -> Result<()> {
        self.change(|state| state.last_notified = Some(day))
    }

    /// The check of this day is done.
    pub fn checked(&self, day: Date) -> Result<()> {
        self.change(|state| state.last_check = Some(day))
    }

    /// The user knows now that these accounts need a new sign-in.
    pub fn told(&self, accounts: &[String]) -> Result<()> {
        self.change(|state| {
            for (_, last) in state
                .tries
                .iter_mut()
                .filter(|(id, _)| accounts.contains(id))
            {
                last.told = true;
            }
        })
    }

    fn tried(&self, id: &str, last: Try) -> Result<()> {
        self.change(|state| {
            state.tries.insert(id.into(), last);
        })
    }

    /// An automatic renewal begins. Until it has ended as planned, the daily check starts no other.
    fn begins(&self, now: OffsetDateTime) -> Result<()> {
        self.change(|state| {
            state.stopped_at = Some(now);
            state.stops = state.stops.saturating_add(1);
        })
    }

    /// The pause begins now, because a renewal can take longer than the pause.
    fn has_stopped(&self, now: OffsetDateTime) -> Result<()> {
        self.change(|state| state.stopped_at = Some(now))
    }

    fn has_ended(&self) -> Result<()> {
        self.change(|state| {
            state.stopped_at = None;
            state.stops = 0;
        })
    }
}

/// Takes the same time for every wrong code. Nothing is the same as a code that is not whole.
fn is_same(saved: &str, code: &str) -> bool {
    let differences = saved
        .bytes()
        .zip(code.bytes())
        .fold(0, |all, (a, b)| all | (a ^ b));
    saved.len() == CODE_LENGTH && code.len() == CODE_LENGTH && differences == 0
}

#[cfg(test)]
mod tests {
    use time::macros::{date, datetime};

    use super::*;

    fn file() -> (tempfile::TempDir, RenewFile) {
        let folder = tempfile::tempdir().unwrap();
        let file = RenewFile::new(folder.path());
        (folder, file)
    }

    fn logins(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|&id| id.into()).collect()
    }

    #[test]
    fn a_code_works_once_and_only_for_the_latest_notification() {
        let (_folder, file) = file();
        assert_eq!(file.take("").unwrap(), None);
        let old = file.new_code(logins(&["a"])).unwrap();
        let code = file.new_code(logins(&["b", "c"])).unwrap();
        assert_eq!(code.len(), CODE_LENGTH);
        assert_ne!(old, code);
        let long = code.clone() + "0";
        let other = code.replace(&code[31..], if code.ends_with('0') { "1" } else { "0" });
        for wrong in ["", &old, &code[..31], &long, &other, &code.to_uppercase()] {
            // A code of digits alone is the same in upper case.
            if wrong != code {
                assert_eq!(file.take(wrong).unwrap(), None, "{wrong}");
            }
        }
        assert_eq!(file.take(&code).unwrap(), Some(logins(&["b", "c"])));
        assert_eq!(file.take(&code).unwrap(), None);
    }

    #[test]
    fn a_damaged_file_knows_no_code() {
        let (_folder, file) = file();
        let code = file.new_code(logins(&["a"])).unwrap();
        let good = std::fs::read_to_string(&file.path).unwrap();
        let empty = good.replace(&code, "");
        let short = good.replace(&code, "0");
        let without_version = good.replace("\"version\": 1", "\"version\": 0");
        for damaged in ["", "{", "null", &good[..good.len() - 3], &without_version] {
            std::fs::write(&file.path, damaged).unwrap();
            assert_eq!(file.read().unwrap(), State::default(), "{damaged}");
            assert_eq!(file.take(&code).unwrap(), None);
        }
        // Somebody has emptied or cut the code.
        for (damaged, code) in [(empty, ""), (short, "0")] {
            std::fs::write(&file.path, damaged).unwrap();
            assert_eq!(file.take(code).unwrap(), None);
        }
    }

    #[test]
    fn a_code_does_not_count_if_it_cannot_be_deleted() {
        let (_folder, file) = file();
        let code = file.new_code(logins(&["a"])).unwrap();
        let newer = std::fs::read_to_string(&file.path).unwrap();
        let newer = newer.replace("\"version\": 1", "\"version\": 2");
        std::fs::write(&file.path, &newer).unwrap();
        assert!(file.take(&code).is_err());
        assert!(file.begins(datetime!(2026-12-22 09:00 UTC)).is_err());
        assert_eq!(std::fs::read_to_string(&file.path).unwrap(), newer);
    }

    #[test]
    fn everything_is_there_again_after_a_new_start() {
        let (folder, file) = file();
        let now = datetime!(2026-12-22 09:00 UTC);
        let day = date!(2026 - 12 - 22);
        file.checked(day).unwrap();
        file.notified(day).unwrap();
        file.begins(now).unwrap();
        let last = Try {
            at: now,
            outcome: Outcome::Refused,
            told: false,
        };
        file.tried("a", last).unwrap();
        file.tried("b", last).unwrap();
        file.told(&logins(&["a"])).unwrap();

        let again = RenewFile::new(folder.path());
        let state = again.read().unwrap();
        assert_eq!(
            (state.last_check, state.last_notified),
            (Some(day), Some(day))
        );
        assert_eq!(state.stopped_at, Some(now));
        assert_eq!(state.tries["a"], Try { told: true, ..last });
        assert_eq!(state.tries["b"], last);
        file.begins(now).unwrap();
        assert_eq!(file.read().unwrap().stops, 2);
        again.has_ended().unwrap();
        let ended = file.read().unwrap();
        assert_eq!((ended.stopped_at, ended.stops), (None, 0));
        let text = std::fs::read_to_string(&file.path).unwrap();
        assert!(text.contains("\"last_check\": \"2026-12-22\""), "{text}");
    }
}
