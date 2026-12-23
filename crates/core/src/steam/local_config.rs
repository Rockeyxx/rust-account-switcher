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
        return Err(Error::unexpected(
            "the settings of the account are read-only",
        ));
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

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "76561197960265730";

    /// Other settings with JSON in JSON, a cut letter, a comment, and another account of a chat.
    const BEFORE: &[u8] = b"\"UserLocalConfigStore\"\r\n{\r\n\t\"friends\"\r\n\t{\r\n\
        \t\t\"PersonaName\"\t\t\"Coy\\\"ote\\\" \\\\ \xe6\xb0\xb4 \xf0\x9f\"\r\n\t}\r\n";
    const OTHERS: &str = "\t\"WebStorage\" // chat\r\n\t{\r\n\
        \t\t\"FriendStoreLocalPrefs_9\"\t\t\"{\\\"ePersonaState\\\":1}\"\r\n\
        \t\t\"Rooms_2\"\t\t\"[{\\\"a\\\":\\\"\\\\\\\"ePersonaState\\\\\\\":1\\\"}]\"\r\n";
    const END: &str = "\t}\r\n}\r\n";

    fn file(others: &str) -> Vec<u8> {
        [BEFORE, others.as_bytes()].concat()
    }

    fn entry(json: &str) -> String {
        let json = json.replace('\\', r"\\").replace('"', "\\\"");
        format!("\t\t\"FriendStoreLocalPrefs_2\"\t\t\"{json}\"\r\n")
    }

    fn after(before: &[u8], status: Status) -> Option<Vec<u8>> {
        let steam = tempfile::tempdir().unwrap();
        let path = steam.path().join("userdata/2/config/localconfig.vdf");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, before).unwrap();
        let can = can_set_status(steam.path(), ID, status);
        assert_eq!(fs::read(&path).unwrap(), before);
        let set = set_status(steam.path(), ID, status);
        assert_eq!(can.is_ok(), set.is_ok());
        let after = fs::read(&path).unwrap();
        assert!(set.is_ok() || after == before);
        set.is_ok().then_some(after)
    }

    #[test]
    fn only_the_number_changes() {
        for json in [
            r#"{"ePersonaState":NUMBER,"strNonFriendsAllowedToMsg":""}"#,
            r#"{ "z":"水母 \\ \"x\"", "ePersonaState" : NUMBER , "a":{"b":[1.50,null]}}"#,
        ] {
            let with =
                |n: &str| file(&(OTHERS.to_owned() + &entry(&json.replace("NUMBER", n)) + END));
            for (status, number) in [
                (Status::Online, "1"),
                (Status::Away, "3"),
                (Status::Invisible, "7"),
            ] {
                for before in ["1", "3", "7", "-1"] {
                    assert_eq!(after(&with(before), status), Some(with(number)));
                }
            }
        }
    }

    #[test]
    fn a_missing_entry_is_added() {
        let new = entry(r#"{"ePersonaState":7,"strNonFriendsAllowedToMsg":""}"#);
        let without = file(&(OTHERS.to_owned() + END));
        let with = file(&(OTHERS.to_owned() + &new + END));
        assert_eq!(after(&without, Status::Invisible), Some(with));

        let with = file(&format!("\t\"WebStorage\"\r\n\t{{\r\n{new}{END}"));
        assert_eq!(after(&file("}\r\n"), Status::Invisible), Some(with));

        for (json, new) in [
            ("{}", r#"{"ePersonaState":7}"#),
            (r#"{"a":1}"#, r#"{"ePersonaState":7,"a":1}"#),
        ] {
            let with = |json| file(&(OTHERS.to_owned() + &entry(json) + END));
            assert_eq!(after(&with(json), Status::Invisible), Some(with(new)));
        }
    }

    #[test]
    fn what_cannot_be_read_stays() {
        let with = |json: &str| file(&(OTHERS.to_owned() + &entry(json) + END));
        let mut cut = with(r#"{"a":"x","ePersonaState":1}"#);
        let at = cut.windows(3).rposition(|w| w == b"x\\\"").unwrap();
        cut[at] = 0xf0;
        for before in [
            Vec::new(),
            vec![0; 100],
            file(""),
            b"\"users\" { }".to_vec(),
            with(""),
            with("7"),
            with("[1]"),
            with(r#"{"ePersonaState":1"#),
            with(r#"{"ePersonaState":"1"}"#),
            // Steam's own text escaped once more, as an old version of TcNo has left it.
            with(r#"{\"ePersonaState\":1}"#),
            cut,
        ] {
            assert_eq!(after(&before, Status::Invisible), None);
        }
        let empty = tempfile::tempdir().unwrap();
        assert!(set_status(empty.path(), ID, Status::Away).is_err());
        assert!(!empty.path().join("userdata").exists());
    }
}
