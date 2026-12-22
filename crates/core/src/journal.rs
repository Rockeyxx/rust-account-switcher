//! `switch.json`, the note of the running job. It is on the disk before the first change, so that
//! the next start of the app can put the previous account back.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::accounts::Account;

/// The state of a launcher before the first change, under names that the launcher chooses. Nothing
/// stands for a value that did not exist.
pub type Before = BTreeMap<String, Option<String>>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub version: u32,
    pub kind: Kind,
    /// The key of the launcher.
    pub launcher: String,
    /// The account that was signed in before the job, or nobody.
    pub previous: Option<Account>,
    /// The account whose login the job writes. Nothing means an empty login.
    pub target: Option<Account>,
    #[serde(with = "time::serde::rfc3339")]
    pub started: OffsetDateTime,
    /// Whether the job has opened the launcher again.
    pub opened: bool,
    pub before: Before,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Switch,
    /// A new account.
    Add,
    /// A new sign-in to a saved account.
    SignIn,
}
