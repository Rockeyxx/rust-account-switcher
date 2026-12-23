//! The saved accounts, as `accounts.json` holds them: labels, order, last use, counts and the
//! average time of a switch.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::launcher::{Known, Picture, SignedIn};

/// The content of `accounts.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Accounts {
    launchers: BTreeMap<String, Saved>,
}

/// What the app keeps about one launcher.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    /// Confirmed switches. The ones of a removed account stay in here.
    pub switches: u32,
    /// The total time of these switches.
    pub seconds: f64,
    pub accounts: Vec<Account>,
}

/// One saved account of a launcher.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Account {
    /// The launcher's own ID, or the one from the recipe. For Xbox the Xuid, for the Store the ID of
    /// the Microsoft account.
    pub id: String,
    /// Xbox only: the ID of the Microsoft account.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub puid: String,
    /// Random name for its files in `Vault` and `Pictures`.
    pub file: String,
    /// What the launcher calls the account, such as the name for the sign-in.
    pub login: String,
    /// The name that the launcher shows.
    pub name: String,
    /// Set by the user. Empty means the launcher's own name.
    pub label: String,
    /// Whether the user has set a picture. If not, the launcher's own is shown.
    pub picture: bool,
    /// The address of the launcher's picture, read when the login was saved.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub picture_url: String,
    /// The address that the picture in `Pictures` was loaded from.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub picture_from: String,
    /// The position from the import, for an account that was never used here.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order: Option<u32>,
    /// The time of the last switch.
    #[serde(with = "time::serde::rfc3339::option")]
    pub last_used: Option<OffsetDateTime>,
    /// The number of switches.
    pub uses: u32,
    /// The end of the login. Known for Steam only.
    #[serde(
        with = "time::serde::rfc3339::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub ends: Option<OffsetDateTime>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ends_from: Option<EndsFrom>,
    /// Steam only: checksum of its entry in `local.vdf`, to notice that Steam has saved the login
    /// again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entry: Option<u32>,
    /// Steam only: removed here, but Steam has not been closed since.
    #[serde(
        with = "time::serde::rfc3339::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub removed_at: Option<OffsetDateTime>,
}

/// Where the end of a login comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EndsFrom {
    /// Steam has logged it.
    Logged,
    /// The app counts 210 days, because Steam has renewed the login but not logged the new date yet.
    Counted,
}

impl Account {
    /// The name on the screen: the label, or else what the launcher calls the account.
    pub fn shown_name(&self) -> &str {
        [&self.label, &self.name, &self.login]
            .into_iter()
            .find(|name| !name.is_empty())
            .unwrap_or(&self.id)
    }
}

impl Accounts {
    /// The launchers with a saved account or a counted switch.
    pub fn launchers(&self) -> impl Iterator<Item = (&str, &Saved)> {
        self.launchers.iter().map(|(key, saved)| (&**key, saved))
    }

    pub fn of(&self, launcher: &str) -> &[Account] {
        self.launchers
            .get(launcher)
            .map_or(&[], |saved| &saved.accounts)
    }

    pub fn of_mut(&mut self, launcher: &str) -> &mut Vec<Account> {
        &mut self.launchers.entry(launcher.into()).or_default().accounts
    }

    pub fn find(&self, launcher: &str, id: &str) -> Option<&Account> {
        self.of(launcher).iter().find(|account| account.id == id)
    }

    pub(crate) fn find_mut(&mut self, launcher: &str, id: &str) -> Option<&mut Account> {
        let saved = self.launchers.get_mut(launcher)?;
        saved.accounts.iter_mut().find(|account| account.id == id)
    }

    /// Adds an account whose login was just saved, or brings its names up to date. Label and
    /// picture of the user stay. `file` is used only for an account that has no files yet.
    pub fn login_saved(&mut self, launcher: &str, known: &Known, file: &str) -> Account {
        if self.find(launcher, &known.id).is_none() {
            let mut account = Account::from_known(known);
            if account.name.is_empty() && account.login.is_empty() {
                account.name = numbered_name(self.of(launcher));
            }
            self.of_mut(launcher).push(account);
        }
        let account = self
            .find_mut(launcher, &known.id)
            .expect("the account was just added");
        if account.file.is_empty() {
            account.file = file.into();
        }
        account.update(known);
        account.removed_at = None;
        account.clone()
    }

    /// Until now the account was signed in, also if the app has never switched to it.
    pub fn was_signed_in(&mut self, launcher: &str, id: &str, now: OffsetDateTime) {
        if let Some(account) = self.find_mut(launcher, id) {
            account.last_used.get_or_insert(now);
        }
    }

    pub fn set_label(&mut self, launcher: &str, id: &str, label: &str) {
        if let Some(account) = self.find_mut(launcher, id) {
            account.label = label.trim().into();
        }
    }

    /// Whether the user has chosen a picture. The picture itself is a file.
    pub fn set_picture(&mut self, launcher: &str, id: &str, chosen: bool) {
        if let Some(account) = self.find_mut(launcher, id) {
            account.picture = chosen;
        }
    }

    pub fn remove(&mut self, launcher: &str, id: &str) -> Option<Account> {
        let accounts = &mut self.launchers.get_mut(launcher)?.accounts;
        let at = accounts.iter().position(|account| account.id == id)?;
        Some(accounts.remove(at))
    }

    /// Notes that the user has switched to this account. `counted` is how long the switch took. It
    /// is missing if the switch was not confirmed or the stats are turned off.
    pub fn switched(
        &mut self,
        launcher: &str,
        id: &str,
        now: OffsetDateTime,
        counted: Option<Duration>,
    ) {
        if let Some(account) = self.find_mut(launcher, id) {
            account.last_used = Some(now);
            account.uses += u32::from(counted.is_some());
        }
        if let Some(time) = counted {
            let saved = self.launchers.entry(launcher.into()).or_default();
            saved.switches += 1;
            saved.seconds += time.as_secs_f64();
        }
    }

    /// Sets all numbers to 0. When an account was last used stays, because the order needs it.
    pub fn clear_stats(&mut self) {
        for saved in self.launchers.values_mut() {
            saved.switches = 0;
            saved.seconds = 0.0;
            for account in &mut saved.accounts {
                account.uses = 0;
            }
        }
    }
}

impl Saved {
    /// How long a switch takes, or nothing before the first one.
    pub fn average(&self) -> Option<Duration> {
        let average = self.seconds / f64::from(self.switches);
        Duration::try_from_secs_f64(average).ok()
    }
}

impl Account {
    /// An account that is not saved yet, so it has no files.
    pub fn from_known(known: &Known) -> Self {
        let mut account = Self {
            id: known.id.clone(),
            ..Self::default()
        };
        account.update(known);
        account
    }

    /// An empty text only means that the launcher does not say it at the moment.
    pub(crate) fn update(&mut self, known: &Known) {
        let url = match &known.picture {
            Some(Picture::Url(url)) => url,
            _ => "",
        };
        for (old, new) in [
            (&mut self.puid, &*known.puid),
            (&mut self.login, &*known.login),
            (&mut self.name, &*known.name),
            (&mut self.picture_url, url),
        ] {
            if !new.is_empty() {
                *old = new.into();
            }
        }
    }
}

/// "Account 1" and so on, for a launcher that names nobody.
fn numbered_name(accounts: &[Account]) -> String {
    (1..)
        .map(|number| format!("Account {number}"))
        .find(|name| accounts.iter().all(|account| account.name != *name))
        .expect("there is always another number")
}

/// A row of the account list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub account: Account,
    pub signed_in: bool,
    /// Whether the account is in `accounts.json`. The signed-in one is listed before that.
    pub saved: bool,
}

/// The account list: the signed-in account, then the ones used last, then the never used ones in
/// the order of the import.
pub fn list(saved: &[Account], signed_in: &SignedIn) -> Vec<Row> {
    let current = match signed_in {
        SignedIn::Account(known) => Some(known.clone()),
        SignedIn::New => Some(Known {
            name: numbered_name(saved),
            ..Known::default()
        }),
        SignedIn::Nobody | SignedIn::Unreadable => None,
    };
    let is_current = |id: &str| current.as_ref().is_some_and(|known| known.id == id);
    let mut rows: Vec<Row> = saved
        .iter()
        .filter(|account| account.removed_at.is_none() || is_current(&account.id))
        .map(|account| Row {
            account: account.clone(),
            signed_in: is_current(&account.id),
            saved: true,
        })
        .collect();
    if let Some(known) = &current {
        match rows.iter_mut().find(|row| row.signed_in) {
            Some(row) => row.account.update(known),
            None => rows.push(Row {
                account: Account::from_known(known),
                signed_in: true,
                saved: false,
            }),
        }
    }

    let mut first: Vec<&Row> = rows
        .iter()
        .filter(|r| r.signed_in || r.account.last_used.is_some() || r.account.order.is_some())
        .collect();
    first.sort_by_key(|row| {
        let used = row.account.last_used;
        let never = used.is_none();
        (
            !row.signed_in,
            never,
            std::cmp::Reverse(used),
            row.account.order,
        )
    });
    let first: Vec<&str> = first.iter().map(|row| &*row.account.id).collect();
    let ids = rows.iter().map(|row| &*row.account.id).collect();
    let order: Vec<String> = ordered_ids(&ids, &first)
        .into_iter()
        .map(Into::into)
        .collect();
    rows.sort_by_key(|row| order.iter().position(|id| *id == row.account.id));
    rows
}

/// The IDs that `first` names, in its order, then the others by their name.
pub fn ordered_ids<'a>(ids: &BTreeSet<&'a str>, first: &[&'a str]) -> Vec<&'a str> {
    let first = first.iter().copied().filter(|id| ids.contains(id));
    let mut ordered: Vec<_> = first.collect();
    let named: BTreeSet<_> = ordered.iter().copied().collect();
    ordered.extend(ids.difference(&named));
    ordered
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::datetime;

    #[test]
    fn the_file_keeps_times_in_utc_and_leaves_out_what_is_unknown() {
        let account = Account {
            id: "1".into(),
            file: "a1b2".into(),
            login: "coyote".into(),
            last_used: Some(datetime!(2026-12-22 06:00 UTC)),
            uses: 3,
            ends: Some(datetime!(2027-02-28 15:00:03 UTC)),
            ends_from: Some(EndsFrom::Logged),
            ..Account::default()
        };
        let json = serde_json::to_value(&account).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "id": "1", "file": "a1b2", "login": "coyote", "name": "", "label": "",
                "picture": false, "last_used": "2026-12-22T06:00:00Z", "uses": 3,
                "ends": "2027-02-28T15:00:03Z", "ends_from": "logged",
            })
        );
        assert_eq!(serde_json::from_value::<Account>(json).unwrap(), account);
    }

    #[test]
    fn a_missing_field_is_empty() {
        let account: Account = serde_json::from_str(r#"{"id": "1"}"#).unwrap();
        assert_eq!(account.id, "1");
        assert_eq!(account.last_used, None);
    }

    #[test]
    fn the_label_comes_first() {
        let mut account = Account {
            id: "1".into(),
            ..Account::default()
        };
        assert_eq!(account.shown_name(), "1");
        account.login = "coyote".into();
        assert_eq!(account.shown_name(), "coyote");
        account.name = "Coyote".into();
        assert_eq!(account.shown_name(), "Coyote");
        account.label = "Main".into();
        assert_eq!(account.shown_name(), "Main");
    }

    const RIOT: &str = "Riot Games";
    const NOW: OffsetDateTime = datetime!(2026-12-22 06:00 UTC);

    fn known(id: &str, name: &str) -> Known {
        Known {
            id: id.into(),
            name: name.into(),
            ..Known::default()
        }
    }

    #[test]
    fn a_login_that_is_saved_again_keeps_what_the_user_has_set() {
        let mut accounts = Accounts::default();
        accounts.login_saved(RIOT, &known("1", "Coyote"), "a1");
        accounts.set_label(RIOT, "1", " Main ");
        accounts.set_picture(RIOT, "1", true);
        let again = Known {
            picture: Some(Picture::Url("https://example.com/1.png".into())),
            ..known("1", "Coyote2")
        };
        let account = accounts.login_saved(RIOT, &again, "b2");
        assert_eq!(accounts.of(RIOT), std::slice::from_ref(&account));
        assert_eq!(account.file, "a1");
        assert_eq!((&*account.name, &*account.label), ("Coyote2", "Main"));
        assert!(account.picture);
        assert_eq!(account.picture_url, "https://example.com/1.png");

        // A launcher that does not name the account right now takes nothing away.
        let account = accounts.login_saved(RIOT, &known("1", ""), "c3");
        assert_eq!(account.name, "Coyote2");
        assert_eq!(account.picture_url, "https://example.com/1.png");
    }

    #[test]
    fn accounts_without_a_name_get_a_number() {
        let mut accounts = Accounts::default();
        for id in ["1", "2", "3"] {
            accounts.login_saved(RIOT, &known(id, ""), id);
        }
        accounts.remove(RIOT, "2").unwrap();
        assert_eq!(
            accounts.login_saved(RIOT, &known("4", ""), "4").name,
            "Account 2"
        );
        assert_eq!(
            accounts.login_saved(RIOT, &known("4", ""), "4").name,
            "Account 2"
        );
        assert_eq!(
            accounts.login_saved(RIOT, &known("5", "Coyote"), "5").name,
            "Coyote"
        );
    }

    #[test]
    fn the_list_begins_with_the_signed_in_account_and_the_ones_used_last() {
        let account = |id: &str, used: Option<i64>, order| Account {
            id: id.into(),
            last_used: used.map(|days| NOW - time::Duration::days(days)),
            order,
            ..Account::default()
        };
        let saved = [
            account("never-b", None, None),
            account("never-a", None, None),
            account("import-2", None, Some(2)),
            account("old", Some(30), None),
            account("import-1", None, Some(1)),
            account("current", Some(90), None),
            account("new", Some(1), Some(9)),
        ];
        let order = |signed_in| -> Vec<String> {
            let rows = list(&saved, &signed_in);
            assert!(rows.iter().all(|r| r.saved));
            rows.into_iter().map(|r| r.account.id).collect()
        };
        let rest = ["import-1", "import-2", "never-a", "never-b"];
        assert_eq!(
            order(SignedIn::Account(known("current", ""))),
            [&["current", "new", "old"][..], &rest].concat()
        );
        for nobody in [SignedIn::Nobody, SignedIn::Unreadable] {
            assert_eq!(
                order(nobody),
                [&["new", "old", "current"][..], &rest].concat()
            );
        }
    }

    #[test]
    fn the_signed_in_account_is_listed_before_it_is_saved() {
        let saved = [Account {
            id: "1".into(),
            name: "Account 1".into(),
            ..Account::default()
        }];
        let first = |signed_in| {
            let row = list(&saved, &signed_in).remove(0);
            (row.account.name, row.signed_in, row.saved)
        };
        assert_eq!(
            first(SignedIn::Account(known("2", "Coyote"))),
            ("Coyote".into(), true, false)
        );
        assert_eq!(first(SignedIn::New), ("Account 2".into(), true, false));
        assert_eq!(first(SignedIn::Nobody), ("Account 1".into(), false, true));
    }

    #[test]
    fn a_removed_account_is_listed_only_while_it_is_signed_in() {
        let saved = [Account {
            id: "1".into(),
            removed_at: Some(NOW),
            ..Account::default()
        }];
        assert_eq!(list(&saved, &SignedIn::Nobody), []);
        assert_eq!(list(&saved, &SignedIn::Account(known("1", ""))).len(), 1);
    }
}
