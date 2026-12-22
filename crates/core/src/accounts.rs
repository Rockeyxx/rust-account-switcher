//! The saved accounts, as `accounts.json` holds them.

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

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
}
