//! `switch.json`, the note of the running job. It is on the disk before the first change, so that
//! the next start of the app can put the previous account back.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::accounts::Account;
use crate::error::{Cause, Error, Problem, Result};
use crate::fsutil;
use crate::launcher::Offline;

const VERSION: u32 = 1;

/// The state of a launcher before the first change, under names that the launcher chooses. Nothing
/// stands for a value that did not exist.
pub type Before = BTreeMap<String, Option<String>>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub kind: Kind,
    /// The key of the launcher.
    pub launcher: String,
    /// The account that was signed in before the job, or nobody.
    pub previous: Option<Account>,
    /// Steam only: whether that account was in offline mode. An older note does not say it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offline: Option<Offline>,
    /// The account whose login the job writes. Nothing means an empty login.
    pub target: Option<Account>,
    /// When the note was written, right before the first change. A login file that the launcher has
    /// written later means that somebody has used it.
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
    /// Steam only: opens accounts to renew their logins.
    Renew,
}

#[derive(Serialize)]
struct Written<'a> {
    version: u32,
    #[serde(flatten)]
    note: &'a Note,
}

#[derive(Deserialize)]
struct Version {
    version: u32,
}

pub struct Journal {
    path: PathBuf,
}

impl Journal {
    pub fn new(folder: &Path) -> Self {
        Self {
            path: folder.join("switch.json"),
        }
    }

    /// The note of a job that was interrupted, if there is one. Fails with `Unexpected` if there is
    /// one that cannot be read.
    pub fn read(&self) -> Result<Option<Note>> {
        let bytes = match fsutil::read(&self.path) {
            Err(error) if error.cause() == Some(Cause::NotFound) => return Ok(None),
            bytes => bytes?,
        };
        let note = match serde_json::from_slice(&bytes) {
            Ok(Version { version }) if version > VERSION => {
                return Err(Problem::DataFromNewerVersion.into());
            }
            Ok(Version { version: VERSION }) => serde_json::from_slice(&bytes).ok(),
            _ => None,
        };
        let damaged = || Error::unexpected("the note of the last job is damaged");
        note.ok_or_else(damaged).map(Some)
    }

    /// The note is on the disk when this returns.
    pub fn write(&self, note: &Note) -> Result<()> {
        let written = Written {
            version: VERSION,
            note,
        };
        let bytes = serde_json::to_vec_pretty(&written)
            .map_err(|_| Error::unexpected("the note cannot be written as JSON"))?;
        fsutil::write(&self.path, &bytes)
    }

    pub fn delete(&self) -> Result<()> {
        fsutil::remove(&self.path)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use time::macros::datetime;

    #[test]
    fn a_note_comes_back_as_it_was() {
        let folder = tempfile::tempdir().unwrap();
        let journal = Journal::new(folder.path());
        assert_eq!(journal.read().unwrap(), None);
        let note = Note {
            kind: Kind::SignIn,
            launcher: "Steam".into(),
            previous: Some(Account {
                id: "1".into(),
                file: "a1".into(),
                label: "Main".into(),
                ..Account::default()
            }),
            offline: Some(Offline {
                wanted: true,
                without_question: false,
            }),
            target: None,
            started: datetime!(2026-12-22 06:00:01.123456789 UTC),
            opened: true,
            before: [("AutoLoginUser".into(), None)].into(),
        };
        journal.write(&note).unwrap();
        assert_eq!(journal.read().unwrap(), Some(note));
        // Without its version nobody knows what it means.
        let path = folder.path().join("switch.json");
        let text = fs::read_to_string(&path).unwrap();
        fs::write(&path, text.replace("\"version\": 1", "\"version\": 0")).unwrap();
        assert!(matches!(journal.read(), Err(Error::Unexpected(_))));
        journal.delete().unwrap();
        journal.delete().unwrap();
        assert_eq!(journal.read().unwrap(), None);
    }

    #[test]
    fn a_damaged_note_is_not_taken_for_no_note() {
        let folder = tempfile::tempdir().unwrap();
        let journal = Journal::new(folder.path());
        let path = folder.path().join("switch.json");
        for damaged in ["", "{", "{}", r#"{"version": 1, "kind": "switch"}"#] {
            fs::write(&path, damaged).unwrap();
            assert!(
                matches!(journal.read(), Err(Error::Unexpected(_))),
                "{damaged:?}"
            );
        }
        fs::write(&path, r#"{"version": 2}"#).unwrap();
        assert!(matches!(
            journal.read(),
            Err(Error::Problem(Problem::DataFromNewerVersion))
        ));
    }
}
