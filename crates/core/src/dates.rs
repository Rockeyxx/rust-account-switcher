//! Days left, "3 weeks ago", and the date formats of Steam's log.

use std::fmt;

use time::format_description::BorrowedFormatItem;
use time::macros::format_description;
use time::{OffsetDateTime, PrimitiveDateTime};

use crate::os::Clock;

/// The full days until the end of a login, so 59 days and 23 hours are 59, and 0 is the last day.
/// Nothing means that the end has passed.
pub fn days_left(ends: OffsetDateTime, now: OffsetDateTime) -> Option<u32> {
    if ends <= now {
        return None;
    }
    u32::try_from((ends - now).whole_days()).ok()
}

/// How long ago something was, in the words of the account list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ago {
    Never,
    Today,
    Yesterday,
    Days(u32),
    LastWeek,
    Weeks(u32),
    LastMonth,
    Months(u32),
    LastYear,
    Years(u32),
}

impl Ago {
    /// "Yesterday" means the day before in the time zone of the PC.
    pub fn of(then: Option<OffsetDateTime>, clock: &(impl Clock + ?Sized)) -> Self {
        let Some(then) = then else {
            return Self::Never;
        };
        let day = |time| clock.utc_to_local(time).date();
        let days = (day(clock.now()) - day(then)).whole_days();
        // A time in the future comes from a PC whose clock was wrong.
        Self::from_days(u32::try_from(days).unwrap_or(0))
    }

    fn from_days(days: u32) -> Self {
        match days {
            0 => Self::Today,
            1 => Self::Yesterday,
            2..7 => Self::Days(days),
            7..14 => Self::LastWeek,
            14..30 => Self::Weeks(days / 7),
            30..60 => Self::LastMonth,
            60..365 => Self::Months((days / 30).min(11)),
            365..730 => Self::LastYear,
            _ => Self::Years(days / 365),
        }
    }
}

impl fmt::Display for Ago {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Never => f.write_str("Never"),
            Self::Today => f.write_str("Today"),
            Self::Yesterday => f.write_str("Yesterday"),
            Self::Days(n) => write!(f, "{n} days ago"),
            Self::LastWeek => f.write_str("Last week"),
            Self::Weeks(n) => write!(f, "{n} weeks ago"),
            Self::LastMonth => f.write_str("Last month"),
            Self::Months(n) => write!(f, "{n} months ago"),
            Self::LastYear => f.write_str("Last year"),
            Self::Years(n) => write!(f, "{n} years ago"),
        }
    }
}

/// The time at the start of a line in Steam's logs, without its brackets: `2026-08-01 18:00:05`.
/// It is local.
pub fn steam_line_time(text: &str) -> Option<PrimitiveDateTime> {
    const FORMAT: &[BorrowedFormatItem<'_>] =
        format_description!("[year]-[month]-[day] [hour]:[minute]:[second]");
    PrimitiveDateTime::parse(text, FORMAT).ok()
}

/// The dates of a login in Steam's log: `Sat Aug  1 18:00:03 2026`. They are local, and a day with
/// one digit has a space in front.
pub fn steam_login_time(text: &str) -> Option<PrimitiveDateTime> {
    const FORMAT: &[BorrowedFormatItem<'_>] = format_description!(
        "[weekday repr:short] [month repr:short] [day padding:space] [hour]:[minute]:[second] [year]"
    );
    PrimitiveDateTime::parse(text, FORMAT).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::fake::Fake;
    use std::time::Duration;
    use time::macros::datetime;

    const DAY: Duration = Duration::from_secs(24 * 60 * 60);

    #[test]
    fn only_full_days_count() {
        let now = datetime!(2026-12-22 06:00 UTC);
        let left = |time: Duration| days_left(now + time, now);
        assert_eq!(left(60 * DAY), Some(60));
        assert_eq!(left(60 * DAY - Duration::from_secs(1)), Some(59));
        assert_eq!(left(DAY), Some(1));
        assert_eq!(left(DAY - Duration::from_secs(1)), Some(0));
        assert_eq!(left(Duration::from_secs(1)), Some(0));
        assert_eq!(left(Duration::ZERO), None);
        assert_eq!(days_left(now - 5 * DAY, now), None);
    }

    #[test]
    fn the_age_is_in_the_words_of_the_list() {
        let words = [
            (0, "Today"),
            (1, "Yesterday"),
            (2, "2 days ago"),
            (6, "6 days ago"),
            (7, "Last week"),
            (13, "Last week"),
            (14, "2 weeks ago"),
            (29, "4 weeks ago"),
            (30, "Last month"),
            (59, "Last month"),
            (60, "2 months ago"),
            (364, "11 months ago"),
            (365, "Last year"),
            (729, "Last year"),
            (730, "2 years ago"),
        ];
        for (days, text) in words {
            assert_eq!(Ago::from_days(days).to_string(), text, "{days} days");
        }
    }

    #[test]
    fn yesterday_is_the_day_before_on_this_pc() {
        // 09:00 on 22 December in the time zone of the stand-in.
        let clock = Fake::new("/unused");
        let ago = |then| Ago::of(Some(then), &clock).to_string();
        assert_eq!(ago(datetime!(2026-12-21 21:00 UTC)), "Today");
        assert_eq!(ago(datetime!(2026-12-21 20:59:59 UTC)), "Yesterday");
        assert_eq!(ago(datetime!(2026-12-25 06:00 UTC)), "Today");
        assert_eq!(Ago::of(None, &clock), Ago::Never);
    }

    #[test]
    fn the_dates_of_steams_log_are_read() {
        assert_eq!(
            steam_line_time("2026-08-01 18:00:05"),
            Some(datetime!(2026-08-01 18:00:05))
        );
        assert_eq!(
            steam_login_time("Sat Aug  1 18:00:03 2026"),
            Some(datetime!(2026-08-01 18:00:03))
        );
        assert_eq!(
            steam_login_time("Sun Feb 28 18:00:03 2027"),
            Some(datetime!(2027-02-28 18:00:03))
        );
        assert_eq!(
            steam_login_time("Tue Feb 29 00:00:00 2028"),
            Some(datetime!(2028-02-29 00:00))
        );
    }

    #[test]
    fn anything_else_is_not_a_date() {
        for text in [
            "",
            "2026-08-01",
            "2026-13-01 18:00:05",
            "[2026-08-01 18:00:05]",
            "2026-08-01 18:00:05 ",
        ] {
            assert_eq!(steam_line_time(text), None, "{text:?}");
        }
        for text in [
            "",
            "Sat Aug  1 2026",
            "Mon Feb 29 18:00:03 2027",
            "Sat Aug 32 18:00:03 2026",
            "Sat Aug  1 18:00:03 2026,",
        ] {
            assert_eq!(steam_login_time(text), None, "{text:?}");
        }
    }
}
