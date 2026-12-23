//! The status that friends see of an account. Steam keeps it for its next start in
//! `localconfig.vdf`, as a number in a text of JSON.
//!
//! Only this number is changed, or its entry is added. Everything else in the file stays as Steam
//! has written it.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value};

use super::end_dates::{Number, number_of};
use super::login_users::same;
use super::vdf::{Change, Document, Entry};
use crate::error::{Error, Result};
use crate::fsutil;
use crate::launcher::Status;

const STATUS: &str = "ePersonaState";

/// Saves the status for the next start. Steam has to be closed.
///
/// Fails if Steam has no settings of this account on this PC, or if they are damaged.
pub fn set_status(folder: &Path, id: &str, status: Status) -> Result<()> {
    match change(folder, id, status)? {
        Some((path, document)) => fsutil::write(&path, document.bytes()),
        None => Ok(()),
    }
}

/// Fails if `set_status` would fail. Changes nothing.
pub fn can_set_status(folder: &Path, id: &str, status: Status) -> Result<()> {
    change(folder, id, status).map(|_| ())
}

/// The file with this status. Nothing if friends see it already.
fn change(folder: &Path, id: &str, status: Status) -> Result<Option<(PathBuf, Document)>> {
    let number = number_of(id).ok_or_else(|| Error::unexpected("not a SteamID64"))?;
    let path = folder.join("userdata").join(number.to_string());
    let path = path.join("config").join("localconfig.vdf");
    let before = Document::parse(fsutil::read(&path)?)?;
    let after = with_status(&before, number, status)?;
    if after == before {
        return Ok(None);
    }
    if fs::metadata(&path).is_ok_and(|file| file.permissions().readonly()) {
        return Err(Error::unexpected("the settings of the account are read-only"));
    }
    Ok(Some((path, after)))
}

fn with_status(document: &Document, account: Number, status: Status) -> Result<Document> {
    let root = document.root();
    let root = root.filter(|root| same(&root.key, "UserLocalConfigStore") && root.text().is_none());
    let root = root.ok_or_else(|| Error::unexpected("the settings of the account are damaged"))?;
    let status = match status {
        Status::Online => 1,
        Status::Away => 3,
        Status::Invisible => 7,
    };
    let key = format!("FriendStoreLocalPrefs_{account}");
    let mut places = Places::default();
    places.find(root, &key);

    let mut changes = Vec::new();
    for entry in places.numbers {
        changes.push(entry.set(&status.to_string()));
    }
    for entry in &places.settings {
        // Bytes that are no text would be lost.
        let text = entry.text().filter(|_| document.is_exact(entry));
        let text = text.and_then(|text| with_number(text, status));
        let damaged = || Error::unexpected("the settings for friends are damaged");
        changes.push(entry.set(&text.ok_or_else(damaged)?));
    }
    if places.settings.is_empty() {
        // As Steam writes it for an account that has never chosen a status.
        let text = format!(r#"{{"{STATUS}":{status},"strNonFriendsAllowedToMsg":""}}"#);
        changes.push(add(document, root, &key, &text));
    }
    document.with(changes)
}

/// Everything that names the status of an account.
#[derive(Default)]
struct Places<'a> {
    /// Its settings for friends, as JSON.
    settings: Vec<&'a Entry>,
    /// Steam has sometimes written the number alone.
    numbers: Vec<&'a Entry>,
}

impl<'a> Places<'a> {
    fn find(&mut self, section: &'a Entry, key: &str) {
        for entry in section.entries() {
            if entry.text().is_none() {
                self.find(entry, key);
            } else if same(entry.key.trim(), key) {
                self.settings.push(entry);
            } else if same(entry.key.trim(), STATUS) {
                self.numbers.push(entry);
            }
        }
    }
}

fn add(document: &Document, root: &Entry, key: &str, text: &str) -> Change {
    const PARENT: &str = "WebStorage";
    let mut sections = root.entries().iter().filter(|entry| entry.text().is_none());
    match sections.find(|section| same(section.key.trim(), PARENT)) {
        Some(section) => document.add_text(section, key, text),
        None => document.add_section(root, PARENT, &[(key, text)]),
    }
}

/// The JSON with this status. Its other fields keep their order and their letters. Nothing if it is
/// no object, or if it names the status twice and Steam would read the other one.
fn with_number(json: &str, status: u8) -> Option<String> {
    static NUMBER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(r#"("{STATUS}"\s*:\s*)-?\d+"#)).expect("this is a whole pattern")
    });
    let object = |json: &str| serde_json::from_str::<Map<String, Value>>(json).ok();
    let mut wanted = object(json)?;
    let new = if wanted.is_empty() {
        format!(r#"{{"{STATUS}":{status}}}"#)
    } else if wanted.contains_key(STATUS) {
        let new = NUMBER.replace_all(json, format!("${{1}}{status}"));
        new.into_owned()
    } else {
        json.replacen('{', &format!(r#"{{"{STATUS}":{status},"#), 1)
    };
    wanted.insert(STATUS.into(), status.into());
    (object(&new)? == wanted).then_some(new)
}
