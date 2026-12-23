//! TcNo's own list of Steam accounts. It still has the ones that Steam has lost.

use std::collections::BTreeSet;
use std::path::Path;

use serde::{Deserialize, Deserializer};

use super::index::launcher_folder;
use crate::error::{Cause, Error, Result};
use crate::fsutil;
use crate::launcher::Known;
use crate::paths::join;
use crate::steam::login_users::is_steam_id;

const VERSION: u32 = 1;
/// TcNo itself takes no larger list.
const LARGEST_FILE: usize = 512 << 10;
const MOST_ACCOUNTS: usize = 512;

#[derive(Default, Deserialize)]
#[serde(default)]
struct List {
    version: u32,
    #[serde(deserialize_with = "or_default")]
    entries: Vec<Entry>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Entry {
    #[serde(rename = "steamId64", deserialize_with = "or_default")]
    id: String,
    #[serde(deserialize_with = "or_default")]
    account_name: String,
    #[serde(deserialize_with = "or_default")]
    persona_name: String,
}

/// Go takes `null` for an empty value.
fn or_default<'de, D: Deserializer<'de>, T: Default + Deserialize<'de>>(
    json: D,
) -> Result<T, D::Error> {
    Option::deserialize(json).map(Option::unwrap_or_default)
}

/// The accounts in TcNo's list. Empty if there is no list.
pub fn read(data_folder: &str) -> Result<Vec<Known>> {
    let file = join(&launcher_folder(data_folder, "Steam"), "accounts.json");
    let invalid = || Error::unexpected("TcNo's list of Steam accounts is not valid");
    let text = match fsutil::read(Path::new(&file)) {
        Err(error) if error.cause() == Some(Cause::NotFound) => return Ok(Vec::new()),
        text => text?,
    };
    if text.len() > LARGEST_FILE {
        return Err(invalid());
    }
    let list: List = serde_json::from_slice(&text).map_err(|_| invalid())?;
    if list.version != VERSION || list.entries.len() > MOST_ACCOUNTS {
        return Err(invalid());
    }
    let mut seen = BTreeSet::new();
    let accounts = list.entries.into_iter().map(|entry| Known {
        id: entry.id.trim().to_owned(),
        login: entry.account_name.trim().to_owned(),
        name: entry.persona_name.trim().to_owned(),
        ..Known::default()
    });
    Ok(accounts
        .filter(|known| is_steam_id(&known.id) && seen.insert(known.id.clone()))
        .collect())
}
