//! The saved logins in Steam's `local.vdf`. The app never opens a login. It only looks whether one
//! is there and whether Steam has changed it.

use std::path::{Path, PathBuf};

use super::vdf::{Document, Entry};
use crate::error::{Cause, Result};
use crate::fsutil;

const SECTION: [&str; 5] = [
    "MachineUserConfigStore",
    "Software",
    "Valve",
    "Steam",
    "ConnectCache",
];

/// The section of `local.vdf` with one entry for each saved login.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectCache {
    path: PathBuf,
    document: Document,
}

impl ConnectCache {
    /// Nothing if the file or its section is missing or damaged. Then the app cannot say anything
    /// about the logins.
    pub fn read(path: &Path) -> Result<Option<Self>> {
        let bytes = match fsutil::read(path) {
            Err(error) if error.cause() == Some(Cause::NotFound) => return Ok(None),
            bytes => bytes?,
        };
        let cache = Document::parse(bytes).ok().map(|document| Self {
            path: path.into(),
            document,
        });
        Ok(cache.filter(|cache| cache.section().is_some()))
    }

    fn section(&self) -> Option<&Entry> {
        let mut section = self.document.root()?;
        let (first, below) = SECTION.split_first()?;
        if !section.key.eq_ignore_ascii_case(first) {
            return None;
        }
        for name in below {
            let mut entries = section.entries().iter();
            section = entries.find(|entry| entry.key.eq_ignore_ascii_case(name))?;
        }
        section.text().is_none().then_some(section)
    }

    fn entries_of(&self, login: &str) -> impl Iterator<Item = &Entry> {
        let name = entry_name(login);
        let entries = self.section().map_or(&[][..], Entry::entries).iter();
        entries.filter(move |entry| {
            let key = entry.key.trim_start_matches('0');
            key.eq_ignore_ascii_case(name.trim_start_matches('0'))
        })
    }

    /// The checksum of the saved login of this account, or nothing if there is none.
    pub fn checksum(&self, login: &str) -> Option<u32> {
        let last = self.entries_of(login).filter_map(Entry::text).last();
        let last = last.filter(|text| !text.is_empty())?;
        Some(crc32fast::hash(last.as_bytes()))
    }

    /// Deletes the saved logins of these accounts. Steam has to be closed, or it writes them again.
    pub fn remove<'a>(self, logins: impl IntoIterator<Item = &'a str>) -> Result<()> {
        let entries = logins.into_iter().flat_map(|login| self.entries_of(login));
        let changes: Vec<_> = entries.map(|entry| self.document.remove(entry)).collect();
        if changes.is_empty() {
            return Ok(());
        }
        fsutil::write(&self.path, self.document.with(changes)?.bytes())
    }
}

/// The checksum of the name in small letters, and a `1`.
fn entry_name(login: &str) -> String {
    format!("{:08x}1", crc32fast::hash(login.to_lowercase().as_bytes()))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// The checksum of `123456789` is the known test value of CRC-32.
    #[test]
    fn the_name_of_an_entry_is_a_checksum() {
        assert_eq!(entry_name("123456789"), "cbf439261");
        assert_eq!(entry_name("Grizzly"), entry_name("grizzly"));
    }

    fn file(text: &str) -> (tempfile::TempDir, PathBuf) {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("local.vdf");
        fs::write(&path, text).unwrap();
        (folder, path)
    }

    fn with_entries(entries: &str) -> String {
        format!(
            "\"MachineUserConfigStore\"\n{{\n\t\"Software\"\n\t{{\n\t\t\"Valve\"\n\t\t{{\n\t\t\t\
             \"Steam\"\n\t\t\t{{\n\t\t\t\t\"ConnectCache\"\n\t\t\t\t{{\n{entries}\t\t\t\t}}\n\
             \t\t\t\t\"Other\"\t\t\"1\"\n\t\t\t}}\n\t\t}}\n\t}}\n}}\n"
        )
    }

    fn entry(name: &str, content: &str) -> String {
        format!("\t\t\t\t\t\"{name}\"\t\t\"{content}\"\n")
    }

    #[test]
    fn a_login_is_found_by_the_name_of_its_account() {
        let (grizzly, coyote) = (entry_name("grizzly"), entry_name("coyote"));
        let text = with_entries(&(entry(&grizzly.to_uppercase(), "00ff") + &entry(&coyote, "")));
        let (_folder, path) = file(&text);
        let cache = ConnectCache::read(&path).unwrap().unwrap();
        assert_eq!(cache.checksum("GRIZZLY"), Some(crc32fast::hash(b"00ff")));
        assert_eq!(cache.checksum("coyote"), None);
        assert_eq!(cache.checksum("jellyfish"), None);
    }

    #[test]
    fn a_name_without_its_zeros_counts_too() {
        let login = (0..).map(|n| format!("user{n}"));
        let login = { login }.find(|l| entry_name(l).starts_with('0')).unwrap();
        let name = entry_name(&login);
        for name in [&*name, name.trim_start_matches('0')] {
            let (_folder, path) = file(&with_entries(&entry(name, "00ff")));
            let cache = ConnectCache::read(&path).unwrap().unwrap();
            assert!(cache.checksum(&login).is_some(), "{name}");
        }
    }

    #[test]
    fn only_the_removed_login_goes() {
        let (grizzly, coyote) = (entry_name("grizzly"), entry_name("coyote"));
        let stays = entry(&coyote, "aa") + &entry("odd", "");
        let (_folder, path) = file(&with_entries(&(entry(&grizzly, "00ff") + &stays)));
        let cache = ConnectCache::read(&path).unwrap().unwrap();
        cache.remove(["jellyfish", "grizzly"]).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), with_entries(&stays));
    }

    #[test]
    fn several_logins_go_at_once() {
        let names = ["grizzly", "coyote", "jellyfish"];
        let entries = names.map(|name| entry(&entry_name(name), "00ff"));
        let (_folder, path) = file(&with_entries(&entries.concat()));
        let cache = ConnectCache::read(&path).unwrap().unwrap();
        cache.remove(["grizzly", "jellyfish"]).unwrap();
        let left = fs::read_to_string(&path).unwrap();
        assert_eq!(left, with_entries(&entries[1]));
    }

    #[test]
    fn the_last_of_two_entries_counts() {
        let name = entry_name("grizzly");
        let (_folder, path) = file(&with_entries(&(entry(&name, "00ff") + &entry(&name, ""))));
        let cache = ConnectCache::read(&path).unwrap().unwrap();
        assert_eq!(cache.checksum("grizzly"), None);
        cache.remove(["grizzly"]).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), with_entries(""));
    }

    #[test]
    fn without_the_section_nothing_is_known() {
        let whole = with_entries(&entry(&entry_name("grizzly"), "00ff"));
        for text in [
            "",
            "\0\0\0\0",
            &whole[..whole.len() / 2],
            &whole.replace("ConnectCache", "SomethingElse"),
            &whole.replace("MachineUserConfigStore", "SomethingElse"),
        ] {
            let (_folder, path) = file(text);
            assert_eq!(ConnectCache::read(&path).unwrap(), None, "{text}");
        }
        let (folder, _) = file("");
        let missing = folder.path().join("none.vdf");
        assert_eq!(ConnectCache::read(&missing).unwrap(), None);
    }
}
