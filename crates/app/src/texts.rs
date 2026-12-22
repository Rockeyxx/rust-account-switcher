//! All texts that do not stand in a `.slint` file.

use crate::views::{Life, Moment};

/// "1 login", "2 logins".
pub fn plural(count: usize, word: &str) -> String {
    format!("{count} {word}{}", if count == 1 { "" } else { "s" })
}

/// When an account was used last.
pub fn used(last: Option<Moment>, now: Moment) -> String {
    let Some(last) = last else {
        return "Never".into();
    };
    match now.days_since(last) {
        ..=0 => "Today".into(),
        1 => "Yesterday".into(),
        days @ 2..7 => format!("{days} days ago"),
        7..14 => "Last week".into(),
        days @ 14..30 => format!("{} weeks ago", days / 7),
        30..60 => "Last month".into(),
        days @ 60..365 => format!("{} months ago", days / 30),
        365..730 => "Last year".into(),
        days => format!("{} years ago", days / 365),
    }
}

/// The days that a login lasts, as they stand in the list.
pub fn days(life: Life) -> String {
    match life {
        Life::None => String::new(),
        Life::Days(1) => "1 day".into(),
        Life::Days(days) => format!("{days} days"),
        Life::Ended => "Expired".into(),
        Life::Unknown => "Unknown".into(),
    }
}

pub fn renew(logins: usize) -> String {
    format!("Renew {}", plural(logins, "login"))
}

/// The main button. A login that has ended needs a new sign-in.
pub fn switch_to(name: &str, life: Life) -> String {
    let action = if life == Life::Ended {
        "Sign in to"
    } else {
        "Switch to"
    };
    format!("{action} {name}")
}

pub fn update_to(version: &str) -> String {
    format!("Update to {version}")
}

pub fn signed_in_to(launcher: &str) -> String {
    format!("Signed in to {launcher}")
}

pub const NO_ACCOUNT: &str = "No account yet";

pub fn no_account(launcher: &str) -> String {
    format!("Press Add account and sign in to {launcher}. RASwitcher then saves the login.")
}

pub const NO_LAUNCHER: &str = "No launcher yet";
pub const NO_LAUNCHER_YET: &str = "This early version cannot switch real accounts.";

/// The line in place of an empty list.
pub fn empty_list(launcher: &str, query: &str, has_accounts: bool) -> String {
    if has_accounts {
        format!("No account matches “{query}”.")
    } else {
        format!("Your {launcher} accounts will be listed here.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_use_is_told_in_words() {
        let now = Moment(1_800_000_000);
        let words = |days: i64| used(Some(now.plus_days(-days)), now);
        for (days, text) in [
            (-1, "Today"),
            (0, "Today"),
            (1, "Yesterday"),
            (3, "3 days ago"),
            (7, "Last week"),
            (14, "2 weeks ago"),
            (29, "4 weeks ago"),
            (30, "Last month"),
            (60, "2 months ago"),
            (364, "12 months ago"),
            (365, "Last year"),
            (800, "2 years ago"),
        ] {
            assert_eq!(words(days), text, "{days} days");
        }
        assert_eq!(used(None, now), "Never");
    }

    #[test]
    fn yesterday_begins_at_midnight() {
        let midnight = Moment(1_800_057_600);
        assert_eq!(used(Some(Moment(midnight.0 - 1)), midnight), "Yesterday");
        assert_eq!(used(Some(midnight), Moment(midnight.0 + 86_399)), "Today");
    }

    #[test]
    fn one_is_not_plural() {
        assert_eq!(renew(1), "Renew 1 login");
        assert_eq!(renew(2), "Renew 2 logins");
        assert_eq!(days(Life::Days(1)), "1 day");
    }
}
