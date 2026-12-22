//! Turns accounts into rows for the window.
//!
//! The types here are what the window needs to know about a launcher and its accounts. The code
//! that will read them from `core` has to fill only these.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::pictures::Picture;

/// The longest life of a Steam login, in days.
pub const LIFE: i64 = 211;
/// Steam renews a login only when fewer days than this are left.
pub const RENEWABLE: i64 = 60;

const DAY: i64 = 24 * 60 * 60;

/// A point in time, in seconds since 1970, UTC.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Moment(pub i64);

impl Moment {
    pub fn now() -> Self {
        let since = SystemTime::now().duration_since(UNIX_EPOCH);
        Self(since.map_or(0, |time| time.as_secs().cast_signed()))
    }

    #[must_use]
    pub fn plus_days(self, days: i64) -> Self {
        Self(self.0 + days * DAY)
    }

    /// Whole days from `earlier` to this moment, counted from midnight to midnight.
    pub fn days_since(self, earlier: Self) -> i64 {
        self.0.div_euclid(DAY) - earlier.0.div_euclid(DAY)
    }
}

/// The four kinds of launchers that the design tells apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Steam,
    Recipe,
    Xbox,
    Store,
}

/// Everything that the window shows.
#[derive(Clone, Debug, Default)]
pub struct Content {
    pub launchers: Vec<Launcher>,
    /// A newer version that can be installed.
    pub update: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Launcher {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// The logo as SVG.
    pub icon: &'static [u8],
    pub accounts: Vec<Account>,
    /// The ID of the account that is signed in now.
    pub signed_in: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Account {
    pub id: String,
    /// What the launcher calls the account.
    pub name: String,
    pub login: String,
    /// Set by the user, like `own_picture`. Without them, the launcher's own ones are shown.
    pub label: Option<String>,
    pub picture: Option<Picture>,
    pub own_picture: Option<Picture>,
    pub last_used: Option<Moment>,
    /// When the login ends. Only Steam logins have a known end.
    pub ends: Option<Moment>,
}

impl Account {
    pub fn shown_name(&self) -> &str {
        self.label.as_deref().unwrap_or(&self.name)
    }

    pub fn shown_picture(&self) -> Option<&Picture> {
        self.own_picture.as_ref().or(self.picture.as_ref())
    }

    /// The letter that takes the place of a missing picture.
    pub fn letter(&self) -> String {
        let first = self.shown_name().chars().find(|c| c.is_alphanumeric());
        first.map_or_else(|| "?".into(), |c| c.to_uppercase().collect())
    }

    /// The line below the name: the login, after the launcher's own name if a label hides it.
    pub fn detail(&self) -> String {
        if self.label.is_none() || self.name == self.shown_name() || self.name == self.login {
            self.login.clone()
        } else {
            format!("{} · {}", self.name, self.login)
        }
    }

    fn matches(&self, query: &str) -> bool {
        let query = query.trim().to_lowercase();
        [self.shown_name(), &self.login, &self.name]
            .iter()
            .any(|text| text.to_lowercase().contains(&query))
    }
}

/// How long a login still lasts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Life {
    /// The launcher does not tell.
    None,
    Days(i64),
    Ended,
    /// A Steam login without a known date. It counts as one that ends soon.
    Unknown,
}

impl Life {
    /// Steam can renew this login now.
    pub fn renewable(self) -> bool {
        matches!(self, Self::Unknown) || matches!(self, Self::Days(days) if days < RENEWABLE)
    }

    /// The part of a whole life that is left, from 0 to 1.
    pub fn part_left(self) -> f32 {
        match self {
            Self::Days(days) => (days as f32 / LIFE as f32).min(1.0),
            _ => 0.0,
        }
    }
}

impl Launcher {
    pub fn account(&self, id: &str) -> Option<&Account> {
        self.accounts.iter().find(|account| account.id == id)
    }

    pub fn active(&self) -> Option<&Account> {
        self.account(self.signed_in.as_deref()?)
    }

    pub fn is_active(&self, account: &Account) -> bool {
        self.signed_in.as_deref() == Some(account.id.as_str())
    }

    pub fn life(&self, account: &Account, now: Moment) -> Life {
        match (self.kind, account.ends) {
            (Kind::Steam, None) => Life::Unknown,
            (Kind::Steam, Some(end)) => match end.days_since(now) {
                days if days > 0 => Life::Days(days),
                _ => Life::Ended,
            },
            _ => Life::None,
        }
    }

    /// The accounts that fit the search, the one used last first. Accounts that were never used
    /// keep their order.
    pub fn found(&self, query: &str) -> Vec<&Account> {
        let mut found: Vec<_> = self.accounts.iter().filter(|a| a.matches(query)).collect();
        found.sort_by_key(|account| std::cmp::Reverse(account.last_used));
        found
    }

    /// The logins that Renew would renew, and the one that ends first comes first.
    pub fn renewable(&self, now: Moment) -> Vec<&Account> {
        let mut due: Vec<_> = self
            .accounts
            .iter()
            .filter(|a| self.life(a, now).renewable())
            .collect();
        due.sort_by_key(|account| account.ends);
        due
    }

    /// What is selected when the list opens: the last account that is not signed in.
    pub fn first_choice(&self) -> Option<String> {
        self.found("")
            .into_iter()
            .find(|a| !self.is_active(a))
            .map(|a| a.id.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: Moment = Moment(1_800_000_000);

    fn account(id: &str, days: Option<i64>) -> Account {
        Account {
            id: id.into(),
            name: format!("Name {id}"),
            login: format!("login_{id}"),
            label: None,
            picture: None,
            own_picture: None,
            last_used: None,
            ends: days.map(|days| NOW.plus_days(days)),
        }
    }

    fn launcher(kind: Kind, accounts: Vec<Account>) -> Launcher {
        let signed_in = accounts.first().map(|a| a.id.clone());
        Launcher {
            id: "x".into(),
            name: "X".into(),
            kind,
            icon: b"",
            accounts,
            signed_in,
        }
    }

    #[test]
    fn a_steam_login_ends_on_its_last_day() {
        let steam = launcher(Kind::Steam, vec![]);
        let life = |days| steam.life(&account("a", days), NOW);
        assert_eq!(life(Some(1)), Life::Days(1));
        assert_eq!(life(Some(0)), Life::Ended);
        assert_eq!(life(Some(-9)), Life::Ended);
        assert_eq!(life(None), Life::Unknown);
    }

    #[test]
    fn only_steam_logins_have_an_end() {
        for kind in [Kind::Recipe, Kind::Xbox, Kind::Store] {
            assert_eq!(
                launcher(kind, vec![]).life(&account("a", Some(5)), NOW),
                Life::None
            );
        }
    }

    #[test]
    fn renew_takes_the_last_60_days_and_unknown_dates() {
        let days = [Some(60), Some(59), Some(0), Some(12), None];
        let accounts = days
            .iter()
            .enumerate()
            .map(|(i, d)| account(&i.to_string(), *d));
        let steam = launcher(Kind::Steam, accounts.collect());
        let due: Vec<_> = steam.renewable(NOW).iter().map(|a| a.id.clone()).collect();
        assert_eq!(due, ["4", "3", "1"]);
    }

    #[test]
    fn the_search_looks_at_label_name_and_login() {
        let mut one = account("one", None);
        one.label = Some("Garage SALE".into());
        let steam = launcher(Kind::Steam, vec![one, account("two", None)]);
        let found = |query| {
            steam
                .found(query)
                .iter()
                .map(|a| a.id.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(found(" sale "), ["one"]);
        assert_eq!(found("NAME ONE"), ["one"]);
        assert_eq!(found("login_t"), ["two"]);
        assert_eq!(found(""), ["one", "two"]);
        assert!(found("nobody").is_empty());
    }

    #[test]
    fn the_account_used_last_comes_first() {
        let mut accounts = vec![
            account("never", None),
            account("old", None),
            account("new", None),
        ];
        accounts.push(account("never either", None));
        accounts[1].last_used = Some(Moment(5));
        accounts[2].last_used = Some(Moment(9));
        let steam = launcher(Kind::Steam, accounts);
        let order: Vec<_> = steam.found("").iter().map(|a| a.id.clone()).collect();
        assert_eq!(order, ["new", "old", "never", "never either"]);
        assert_eq!(steam.first_choice().as_deref(), Some("new"));
    }

    #[test]
    fn a_label_does_not_hide_the_launchers_own_name() {
        let mut one = account("one", None);
        assert_eq!(one.detail(), "login_one");
        one.label = Some("Mine".into());
        assert_eq!(one.detail(), "Name one · login_one");
        one.name = one.login.clone();
        assert_eq!(one.detail(), "login_one");
    }

    #[test]
    fn a_missing_picture_becomes_the_first_letter() {
        let mut one = account("one", None);
        for (name, letter) in [("grizzly", "G"), ("🐻 bear", "B"), ("دب", "د"), ("★", "?")] {
            one.name = name.into();
            assert_eq!(one.letter(), letter);
        }
    }
}
