//! Reads one value from a LevelDB database, in which Discord keeps its accounts.
//!
//! A recipe names the value as `leveldb:<folder>:<key>:<path in its JSON>`.

use std::fs;
use std::io::Write as _;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::rc::Rc;

use rusty_leveldb::env::Env as _;
use rusty_leveldb::{DB, LdbIterator as _, MemEnv, Options};

use super::select::{json_text, json_value};
use crate::error::{Error, Result};

const PREFIX: &str = "leveldb:";

pub fn is_reference(text: &str) -> bool {
    prefix_and_rest(text).is_some()
}

fn prefix_and_rest(text: &str) -> Option<(&str, &str)> {
    text.trim()
        .split_at_checked(PREFIX.len())
        .filter(|(prefix, _)| prefix.eq_ignore_ascii_case(PREFIX))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reference<'a> {
    pub folder: &'a str,
    pub key: &'a str,
    /// Empty if the recipe wants the whole value.
    pub json_path: &'a str,
}

impl<'a> Reference<'a> {
    pub fn parse(text: &'a str) -> Result<Self> {
        Self::read(text).ok_or_else(|| Error::unexpected("bad leveldb reference format"))
    }

    fn read(text: &'a str) -> Option<Self> {
        let rest = prefix_and_rest(text)?.1.trim();
        // The colon of a drive does not end the folder.
        let drive = if rest.as_bytes().get(1) == Some(&b':') {
            2
        } else {
            0
        };
        let end = drive + rest[drive..].find(':')?;
        let (folder, key) = (rest[..end].trim(), rest[end + 1..].trim());
        let (key, json_path) = match key.rsplit_once(':') {
            Some((key, path)) if is_json_path(path.trim()) => (key.trim(), path.trim()),
            _ => (key, ""),
        };
        (!folder.is_empty() && !key.is_empty()).then_some(Self {
            folder,
            key,
            json_path,
        })
    }
}

/// Whether the text behind the last colon is a path, and not the end of a key such as
/// `https://discord.com`.
pub fn is_json_path(text: &str) -> bool {
    if text.contains(['/', '\\']) {
        return false;
    }
    text.contains(['.', '['])
        || text.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// A copy of a database in memory. Opening the real one would change its files, and a copy on the
/// disk would leave the login tokens there after a crash.
pub struct Database(DB);

impl Database {
    pub fn open(folder: &str) -> Result<Self> {
        let folder = folder.trim();
        // It has to be a path that does not exist on the disk.
        let name = Path::new("raswitcher-leveldb-copy");
        let options = Options {
            create_if_missing: false,
            env: Rc::new(Box::new(copy_into_memory(Path::new(folder), name)?)),
            // Otherwise it would write tables, which nobody reads again.
            write_buffer_size: usize::MAX,
            ..Options::default()
        };
        without_crash("open leveldb", || DB::open(name, options)).map(Self)
    }

    /// The value, or with a path one text in its JSON. Empty if the JSON has no such text.
    pub fn value(&mut self, key: &str, json_path: &str) -> Result<String> {
        let value = without_crash("read leveldb key", || self.get(key.as_bytes()))?
            .ok_or_else(|| Error::unexpected(format!("read leveldb key {key:?}: not found")))?;
        let value = String::from_utf8_lossy(&value);
        if json_path.trim().is_empty() {
            return Ok(value.trim().to_owned());
        }
        let found = json_value(&value, json_path);
        Ok(found.map_or_else(String::new, |found| json_text(&found).trim().to_owned()))
    }

    fn get(&mut self, key: &[u8]) -> rusty_leveldb::Result<Option<Vec<u8>>> {
        let now = self.0.get_snapshot();
        if let Some(value) = self.0.get_at(&now, key)? {
            return Ok(Some(value.to_vec()));
        }
        let mut entries = self.0.new_iter()?;
        let mut keys = Vec::new();
        while let Some((key, _)) = entries.next() {
            keys.push(key);
        }
        let Some(key) = similar_key(&keys, key) else {
            return Ok(None);
        };
        let value = self.0.get_at(&now, key)?;
        Ok(value.map(|value| value.to_vec()))
    }
}

/// The library panics if a file is damaged in some places.
fn without_crash<T>(tried: &str, read: impl FnOnce() -> rusty_leveldb::Result<T>) -> Result<T> {
    match catch_unwind(AssertUnwindSafe(read)) {
        Ok(result) => result.map_err(|error| Error::unexpected(format!("{tried}: {error}"))),
        Err(_) => Err(Error::unexpected(format!("{tried}: damaged"))),
    }
}

fn copy_into_memory(from: &Path, to: &Path) -> Result<MemEnv> {
    let copy = MemEnv::new();
    let failed = || "open leveldb";
    for entry in fs::read_dir(from).map_err(Error::system(failed))? {
        let entry = entry.map_err(Error::system(failed))?;
        // Discord keeps the lock file open, and nobody else may read it.
        if entry.file_name().eq_ignore_ascii_case("LOCK") || !entry.path().is_file() {
            continue;
        }
        let data = fs::read(entry.path()).map_err(Error::system(failed))?;
        copy.open_writable_file(&to.join(entry.file_name()))
            .map_err(std::io::Error::other)
            .and_then(|mut file| file.write_all(&data))
            .map_err(Error::system(failed))?;
    }
    Ok(copy)
}

/// Chromium puts two control characters between the page and the name of a value, and the recipes
/// leave them out. The first key that contains the wanted one as it is wins. If there is none, the
/// shortest one does that contains it without control characters.
pub fn similar_key<'a>(keys: &'a [Vec<u8>], wanted: &[u8]) -> Option<&'a [u8]> {
    let contains = |key: &[u8], part: &[u8]| {
        part.is_empty() || key.windows(part.len()).any(|window| window == part)
    };
    if let Some(key) = keys.iter().find(|key| contains(key, wanted)) {
        return Some(key);
    }
    let wanted = plain_key(wanted);
    let mut wanted_text = String::from_utf8_lossy(&wanted).to_lowercase();
    // Discord has changed the address in front of this name before.
    if wanted_text.contains("multiaccountstore") {
        wanted_text = "multiaccountstore".into();
    }
    keys.iter()
        .filter(|key| {
            let key = plain_key(key);
            let text = String::from_utf8_lossy(&key).to_lowercase();
            contains(&key, &wanted) || !wanted_text.is_empty() && text.contains(&wanted_text)
        })
        .min_by_key(|key| key.len())
        .map(Vec::as_slice)
}

/// Without control characters, and with `/` for each `\`.
pub fn plain_key(key: &[u8]) -> Vec<u8> {
    key.iter()
        .filter(|byte| !byte.is_ascii_control())
        .map(|&byte| if byte == b'\\' { b'/' } else { byte })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    use super::*;

    fn discord(name: &str) -> PathBuf {
        ["tests", "files", "discord", name].iter().collect()
    }

    fn contents(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
        let files = fs::read_dir(folder).unwrap();
        let files = files.map(|file| file.unwrap().path());
        files
            .map(|path| (path.clone(), fs::read(path).unwrap()))
            .collect()
    }

    #[test]
    fn the_real_database_stays_as_it_is() {
        let folder = discord("large");
        let before = contents(&folder);
        let mut database = Database::open(folder.to_str().unwrap()).unwrap();
        let name = database.value("MultiAccountStore", "_state.users.0.username");
        assert_eq!(name.unwrap(), "grizzly");
        drop(database);
        assert_eq!(contents(&folder), before);
    }

    /// The numbers 385 to 654 are in a log that LevelDB was just writing into a table. The original
    /// reads them. TcNo's library leaves them out, because the list of tables is already newer.
    #[test]
    fn values_that_are_being_tidied_up_are_found() {
        let folder = discord("large");
        let mut database = Database::open(folder.to_str().unwrap()).unwrap();
        for number in 0..900 {
            let key = format!("_https://canary.discord.com\0\u{1}SelectedChannelStore{number}");
            assert_eq!(database.value(&key, "n").unwrap(), number.to_string());
        }
    }

    #[test]
    fn a_damaged_database_is_an_error_and_no_crash() {
        let copy = tempfile::tempdir().unwrap();
        for (path, data) in contents(&discord("leveldb")) {
            let end = if path.extension().is_some() {
                10
            } else {
                data.len()
            };
            let name = path.file_name().unwrap();
            fs::write(copy.path().join(name), &data[..end.min(data.len())]).unwrap();
        }
        let value = Database::open(copy.path().to_str().unwrap())
            .and_then(|mut database| database.value("MultiAccountStore", ""));
        assert!(value.is_err());
    }
}
