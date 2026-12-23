//! Turns accounts into rows for the window.
//!
//! The types here are what the window needs to know about a launcher and its accounts. The code
//! that will read them from `core` has to fill only these.

use raswitcher_core::{dates::days_left, launcher::Step};
use time::Date;
use time::OffsetDateTime;

use crate::{
    pictures::Picture,
    update::Version,
    worker::{Job, Task},
};

/// The longest life of a Steam login, in days.
pub const LIFE: u32 = 211;
/// Steam renews a login only when fewer days than this are left.
pub const RENEWABLE: u32 = 60;

/// The four kinds of launchers that the design tells apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Steam,
    Recipe,
    Xbox,
    Store,
}

impl Kind {
    /// These two show whether they accepted a login. For the others the app says what it has set.
    pub fn shows_sign_in(self) -> bool {
        matches!(self, Self::Steam | Self::Xbox)
    }

    /// The app copies the logins of these launchers. Steam and Windows keep the others themselves.
    pub fn copies_logins(self) -> bool {
        self == Self::Recipe
    }

    /// Windows holds the logins of these two, and they have no page for a new sign-in.
    pub fn uses_windows_accounts(self) -> bool {
        matches!(self, Self::Xbox | Self::Store)
    }
}

/// What the user can set. The fields of `settings.json` have the same names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub warn: bool,
    /// Accounts with at most this many days left get a warning.
    pub warn_days: u32,
    pub renew: Renewal,
    pub on_close: OnClose,
    pub start_with_windows: bool,
    pub stats: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Renewal {
    Off,
    Away,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnClose {
    Icon,
    Quit,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            warn: false,
            warn_days: 20,
            renew: Renewal::Off,
            on_close: OnClose::Icon,
            start_with_windows: false,
            stats: true,
        }
    }
}

/// Everything that the window shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    pub launchers: Vec<Launcher>,
    /// All launchers the app knows, whether shown, hidden or not found yet.
    pub all_launchers: Vec<LauncherEntry>,
    /// Nothing as long as no setting has an effect.
    pub settings: Option<Settings>,
    /// A newer version that can be installed.
    pub update: Option<Version>,
    /// Whether the app can renew logins.
    pub renews: bool,
    /// The day the current usage counts began.
    pub stats_since: Option<Date>,
}

/// One row on the Add launcher page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LauncherEntry {
    pub id: String,
    pub name: String,
    /// The logo as SVG.
    pub icon: &'static [u8],
    pub found: bool,
    pub shown: bool,
}

/// The embedded SVG icon for a launcher key from `raswitcher_core::launcher::KEYS`.
pub fn launcher_icon(key: &str) -> &'static [u8] {
    macro_rules! logo {
        ($name:literal) => {
            include_bytes!(concat!("../assets/launchers/", $name, ".svg")).as_slice()
        };
    }
    match key {
        "Albion Online" => logo!("albion-online"),
        "Arena Breakout: Infinite" => logo!("arena-breakout-infinite"),
        "BattleNet" => logo!("battlenet"),
        "Delta Force" => logo!("delta-force"),
        "Discord" => logo!("discord"),
        "Discord Canary" => logo!("discord-canary"),
        "Discord PTB" => logo!("discord-ptb"),
        "EA Desktop" => logo!("ea-app"),
        "Epic Games" | "Epic Games (Legacy)" => logo!("epic-games"),
        "Escape from Tarkov" => logo!("escape-from-tarkov"),
        "GOG Galaxy" => logo!("gog-galaxy"),
        "GeForce Now" => logo!("geforce-now"),
        "Jagex" => logo!("jagex"),
        "Magic Arena" => logo!("magic-arena"),
        "Meta Horizon Link" => logo!("meta-horizon-link"),
        "OBS Studio" => logo!("obs-studio"),
        "Oculus" => logo!("oculus"),
        "Origin" => logo!("origin"),
        "PS Remote Play" => logo!("ps-remote-play"),
        "Riot Games" => logo!("riot-games"),
        "Roblox" => logo!("roblox"),
        "Rockstar" => logo!("rockstar"),
        "Spotify (Windows Store)" => logo!("spotify"),
        "Steam" => logo!("steam"),
        "Telegram Desktop" => logo!("telegram-desktop"),
        "Ubisoft" => logo!("ubisoft-connect"),
        "WhatsApp (Microsoft Store)" => logo!("whatsapp"),
        "Xbox" => logo!("xbox"),
        "Microsoft Store" => logo!("microsoft-store"),
        _ => b"",
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Launcher {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// The logo as SVG.
    pub icon: &'static [u8],
    pub accounts: Vec<Account>,
    /// The ID of the account that is signed in now.
    pub signed_in: Option<String>,
    /// Confirmed switches, including switches of accounts since removed.
    pub switches: u64,
    /// Total time spent switching, in seconds.
    pub switch_seconds: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Account {
    pub id: String,
    /// What the launcher calls the account.
    pub name: String,
    pub login: String,
    /// Set by the user, like `own_picture`. Without them, the launcher's own ones are shown.
    pub label: Option<String>,
    pub picture: Option<Picture>,
    pub own_picture: Option<Picture>,
    pub last_used: Option<OffsetDateTime>,
    /// When the login ends. Only Steam logins have a known end.
    pub ends: Option<OffsetDateTime>,
    /// Confirmed switches to this account.
    pub uses: u64,
}

impl Content {
    pub fn launcher(&self, id: &str) -> Option<&Launcher> {
        self.launchers.iter().find(|launcher| launcher.id == id)
    }

    /// True when more than one found launcher is shown on the left.
    pub fn can_hide_launcher(&self) -> bool {
        self.all_launchers
            .iter()
            .filter(|entry| entry.found && entry.shown)
            .count()
            > 1
    }

    /// When an account was last used stays, because the order needs it.
    pub fn clear_stats(&mut self, today: Date) {
        for launcher in &mut self.launchers {
            launcher.clear_stats();
        }
        self.stats_since = Some(today);
    }

    /// The accounts for the menu of the icon, the one used last first. The signed-in ones are left
    /// out, and so are ended logins, because they need a sign-in.
    pub fn last_used(&self, now: OffsetDateTime) -> Vec<(&Launcher, &Account)> {
        const MOST: usize = 5;
        let mut accounts: Vec<_> = self
            .launchers
            .iter()
            .flat_map(|launcher| launcher.accounts.iter().map(move |a| (launcher, a)))
            .filter(|(launcher, account)| {
                !launcher.is_active(account) && launcher.life(account, now) != Life::Ended
            })
            .collect();
        accounts.sort_by_key(|(_, account)| std::cmp::Reverse(account.last_used));
        accounts.truncate(MOST);
        accounts
    }

    /// Launcher totals sorted by count, with a stable original order for ties.
    pub fn stats_launchers(&self) -> Vec<LauncherStats<'_>> {
        let mut rows: Vec<_> = self.launchers.iter().map(LauncherStats::from).collect();
        rows.sort_by_key(|row| std::cmp::Reverse(row.switches));
        rows
    }

    /// The five accounts with the most confirmed switches, with stable launcher/account order.
    pub fn most_used_accounts(&self) -> Vec<AccountStats<'_>> {
        let mut rows: Vec<_> = self
            .launchers
            .iter()
            .flat_map(|launcher| {
                launcher
                    .accounts
                    .iter()
                    .filter(|account| account.uses > 0)
                    .map(move |account| AccountStats { launcher, account })
            })
            .collect();
        rows.sort_by_key(|row| std::cmp::Reverse(row.account.uses));
        rows.truncate(5);
        rows
    }

    pub fn total_switches(&self) -> u64 {
        self.launchers
            .iter()
            .map(|launcher| launcher.switches)
            .sum()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct LauncherStats<'a> {
    pub launcher: &'a Launcher,
    pub switches: u64,
    pub average: f64,
}

impl<'a> From<&'a Launcher> for LauncherStats<'a> {
    fn from(launcher: &'a Launcher) -> Self {
        Self {
            launcher,
            switches: launcher.switches,
            average: if launcher.switches == 0 {
                0.0
            } else {
                launcher.switch_seconds / launcher.switches as f64
            },
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct AccountStats<'a> {
    pub launcher: &'a Launcher,
    pub account: &'a Account,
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
    /// Full days, so 0 is the last one.
    Days(u32),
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
    pub fn clear_stats(&mut self) {
        self.switches = 0;
        self.switch_seconds = 0.0;
        for account in &mut self.accounts {
            account.uses = 0;
        }
    }

    pub fn account(&self, id: &str) -> Option<&Account> {
        self.accounts.iter().find(|account| account.id == id)
    }

    pub fn active(&self) -> Option<&Account> {
        self.account(self.signed_in.as_deref()?)
    }

    pub fn is_active(&self, account: &Account) -> bool {
        self.signed_in.as_deref() == Some(account.id.as_str())
    }

    pub fn life(&self, account: &Account, now: OffsetDateTime) -> Life {
        match (self.kind, account.ends) {
            (Kind::Steam, None) => Life::Unknown,
            (Kind::Steam, Some(end)) => days_left(end, now).map_or(Life::Ended, Life::Days),
            _ => Life::None,
        }
    }

    /// The days left on every login that has not ended, the shortest first.
    pub fn ending(&self, now: OffsetDateTime) -> Vec<(&Account, u32)> {
        let days = |account| match self.life(account, now) {
            Life::Days(days) => Some((account, days)),
            _ => None,
        };
        let mut ending: Vec<_> = self.accounts.iter().filter_map(days).collect();
        ending.sort_by_key(|(_, days)| *days);
        ending
    }

    /// The accounts that fit the search, the one used last first. Accounts that were never used
    /// keep their order.
    pub fn found(&self, query: &str) -> Vec<&Account> {
        let mut found: Vec<_> = self.accounts.iter().filter(|a| a.matches(query)).collect();
        found.sort_by_key(|account| std::cmp::Reverse(account.last_used));
        found
    }

    /// The logins that Renew would renew, and the one that ends first comes first.
    pub fn renewable(&self, now: OffsetDateTime) -> Vec<&Account> {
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

    /// The steps of a job that the display counts. The others happen inside of these.
    pub fn steps(&self, task: &Task) -> &'static [Step] {
        use Step::{
            Closing, Confirming, FinishingSignIn, GoingBack, Saving, Starting, WaitingForSignIn,
            WaitingForSignOut, Writing,
        };
        match task {
            Task::Switch(_, _) if self.kind.copies_logins() && self.active().is_some() => {
                &[Closing, Saving, Writing, Starting, Confirming]
            }
            Task::Switch(_, _) => &[Closing, Writing, Starting, Confirming],
            Task::SignIn(_) | Task::Add if self.kind == Kind::Xbox => &[
                Closing,
                Writing,
                Starting,
                WaitingForSignIn,
                FinishingSignIn,
            ],
            Task::SignIn(_) | Task::Add if self.kind == Kind::Store => &[
                Starting,
                WaitingForSignOut,
                WaitingForSignIn,
                FinishingSignIn,
            ],
            Task::SignIn(_) => &[Closing, Starting, WaitingForSignIn],
            Task::Add if self.kind.copies_logins() => {
                &[Closing, Starting, WaitingForSignIn, Saving]
            }
            Task::Add => &[Closing, Starting, WaitingForSignIn],
            // The first two for each account, and the last one at the end.
            Task::Renew(_) => &[Starting, Confirming, GoingBack],
            Task::Open(_) => &[Starting],
            Task::PutBack(_) => &[GoingBack],
            // An update has steps of its own.
            Task::Remove(_) | Task::LeaveIt | Task::Update(_) | Task::Import(_) => &[],
        }
    }
}

/// How far a job is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stage {
    /// Counted from 1.
    pub at: usize,
    pub of: usize,
}

impl Stage {
    /// Nothing for a step that does not count.
    pub fn of(launcher: &Launcher, job: &Job, step: Step, account: Option<&str>) -> Option<Self> {
        let steps = launcher.steps(&job.task);
        let at = steps.iter().position(|s| *s == step)? + 1;
        Some(match &job.task {
            Task::Renew(accounts) => {
                let done = accounts.iter().position(|a| Some(a.as_str()) == account);
                let of = 2 * accounts.len() + 1;
                let at = match step {
                    Step::GoingBack => of,
                    _ => 2 * done.unwrap_or(0) + at,
                };
                Self { at, of }
            }
            // The new account still has to be saved when the last step is done.
            Task::Add => Self {
                at,
                of: steps.len() + 1,
            },
            _ => Self {
                at,
                of: steps.len(),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::{Duration, macros::datetime};

    const NOW: OffsetDateTime = datetime!(2026-12-22 06:00 UTC);

    fn account(id: &str, days: Option<i64>) -> Account {
        Account {
            id: id.into(),
            name: format!("Name {id}"),
            login: format!("login_{id}"),
            label: None,
            picture: None,
            own_picture: None,
            last_used: None,
            ends: days.map(|days| NOW + Duration::days(days)),
            uses: 0,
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
            switches: 0,
            switch_seconds: 0.0,
        }
    }

    #[test]
    fn stats_use_launcher_counters_and_keep_only_five_accounts() {
        let mut first = launcher(
            Kind::Steam,
            (0..6).map(|i| account(&i.to_string(), None)).collect(),
        );
        first.switches = 100;
        first.switch_seconds = 450.0;
        for (account, uses) in first.accounts.iter_mut().zip([1, 8, 6, 4, 2, 12]) {
            account.uses = uses;
        }
        let mut second = launcher(Kind::Recipe, vec![account("other", None)]);
        second.switches = 3;
        second.accounts[0].uses = 11;
        let mut empty = launcher(Kind::Xbox, vec![account("unused", None)]);
        empty.id = "xbox".into();
        let content = Content {
            launchers: vec![empty, second, first],
            ..Content::default()
        };
        let totals = content.stats_launchers();
        assert_eq!(
            totals.iter().map(|row| row.switches).collect::<Vec<_>>(),
            [100, 3, 0]
        );
        assert_eq!(totals[0].average, 4.5);
        assert_eq!(totals[2].average, 0.0);
        assert_eq!(content.total_switches(), 103);
        let top = content.most_used_accounts();
        assert_eq!(
            top.iter().map(|row| row.account.uses).collect::<Vec<_>>(),
            [12, 11, 8, 6, 4]
        );
        assert!(top[1].launcher.is_active(top[1].account));
        assert!(!top[0].launcher.is_active(top[0].account));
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
        accounts[1].last_used = Some(NOW - Duration::days(5));
        accounts[2].last_used = Some(NOW);
        let steam = launcher(Kind::Steam, accounts);
        let order: Vec<_> = steam.found("").iter().map(|a| a.id.clone()).collect();
        assert_eq!(order, ["new", "old", "never", "never either"]);
        assert_eq!(steam.first_choice().as_deref(), Some("new"));
    }

    #[test]
    fn the_steps_of_a_job_are_counted() {
        let job = |task| Job {
            launcher: "x".into(),
            task,
            answers: Default::default(),
        };
        let accounts = vec![account("a", None), account("b", None)];
        let steam = launcher(Kind::Steam, accounts.clone());
        let recipe = launcher(Kind::Recipe, accounts);
        let place = |l: &Launcher, task, step, account| {
            Stage::of(l, &job(task), step, account).map(|p| (p.at, p.of))
        };

        let switch = || Task::Switch("b".into(), None);
        assert_eq!(place(&steam, switch(), Step::Writing, None), Some((2, 4)));
        assert_eq!(place(&recipe, switch(), Step::Writing, None), Some((3, 5)));
        assert_eq!(place(&steam, switch(), Step::WaitingForUpdate, None), None);
        assert_eq!(
            place(&steam, Task::Add, Step::WaitingForSignIn, None),
            Some((3, 4))
        );

        let renew = || Task::Renew(vec!["a".into(), "b".into()]);
        let at = |step, account| place(&steam, renew(), step, Some(account));
        assert_eq!(at(Step::Starting, "a"), Some((1, 5)));
        assert_eq!(at(Step::Confirming, "b"), Some((4, 5)));
        assert_eq!(at(Step::GoingBack, "b"), Some((5, 5)));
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

    #[test]
    fn every_launcher_key_has_an_icon() {
        for key in raswitcher_core::launcher::KEYS {
            assert!(!launcher_icon(key).is_empty(), "{key}");
        }
    }
}
