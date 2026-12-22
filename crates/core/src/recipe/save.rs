//! Copies the login of the signed-in account.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::Installed;
use super::registry_dump::{Dump, Entry, split_pattern, split_place};
use super::select::{JSON_SELECT, JsonSelector, has_action, registry_path};
use crate::error::{Cause, Error, Result};
use crate::fsutil;
use crate::os::Key;
use crate::registry;
use crate::vault::random_name;

/// The registry values of a saved login.
pub const REGISTRY_FILE: &str = "reg.json";

/// Where a part of the login is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place<'a> {
    /// As the recipe writes it, with `REG:`. It can have a pattern.
    Registry(&'a str),
    /// One value in a file that has other settings too.
    Json {
        file: String,
        selector: JsonSelector<'a>,
    },
    /// A file, a folder, or a pattern for several of them.
    Files(String),
}

/// One entry of `LoginFiles`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part<'a> {
    pub place: Place<'a>,
    /// The name in the saved login. The folders in it are separated by `/`.
    pub saved_as: String,
}

impl Part<'_> {
    pub fn saved_in(&self, login: &Path) -> PathBuf {
        let names = self.saved_as.split('/').filter(|name| !name.is_empty());
        names.fold(login.to_owned(), |path, name| path.join(name))
    }
}

impl Installed<'_> {
    /// The parts of the login, always in the same order.
    pub fn parts(&self) -> Result<Vec<Part<'_>>> {
        let parts = self.recipe.login_files.iter();
        parts
            .map(|(live, saved_as)| self.part(live.trim(), saved_as.trim()))
            .collect()
    }

    fn part<'a>(&self, live: &'a str, saved_as: &str) -> Result<Part<'a>> {
        let place = if registry_path(live).is_some() {
            Place::Registry(live)
        } else if has_action(live, JSON_SELECT) {
            let selector =
                JsonSelector::parse(live).map_err(|_| Error::unexpected("bad JSON_SELECT key"))?;
            Place::Json {
                file: self.expand(selector.file),
                selector,
            }
        } else {
            Place::Files(self.expand(live))
        };
        Ok(Part {
            place,
            saved_as: saved_as.replace('\\', "/"),
        })
    }

    /// Copies all parts of the login into the empty folder `login`. A part that does not exist is
    /// left out, unless the recipe requires all of them.
    pub fn copy_login(&self, login: &Path) -> Result<()> {
        let mut dump = Dump::default();
        for part in self.parts()? {
            match &part.place {
                Place::Registry(place) => {
                    if let Some(entry) = self.registry_entry(place)? {
                        dump.0.insert((*place).to_owned(), entry);
                    }
                }
                Place::Json { file, selector } => {
                    self.copy_value(Path::new(file), selector, &part.saved_in(login))?;
                }
                Place::Files(pattern) if fsutil::has_pattern(pattern) => {
                    let login = login.to_string_lossy();
                    let folder = fsutil::saved_pattern_folder(&login, &part.saved_as);
                    copy_all(pattern, Path::new(&folder))?;
                }
                Place::Files(path) => self.copy_named(Path::new(path), &part.saved_in(login))?,
            }
        }
        if dump.0.is_empty() {
            return Ok(());
        }
        let json = serde_json::to_string_pretty(&dump)
            .map_err(|error| Error::unexpected(format!("write {REGISTRY_FILE}: {error}")))?;
        fsutil::write(&login.join(REGISTRY_FILE), json.as_bytes())
    }

    /// Nothing if a part does not exist and the recipe can do without it.
    fn if_there<T>(&self, found: Result<T>) -> Result<Option<T>> {
        match found {
            Err(error)
                if error.cause() == Some(Cause::NotFound) && !self.recipe.all_files_required =>
            {
                Ok(None)
            }
            found => found.map(Some),
        }
    }

    fn registry_entry(&self, place: &str) -> Result<Option<Entry>> {
        let path = registry_path(place).unwrap_or(place);
        let missing = || Error::System {
            tried: format!("read {place}"),
            source: std::io::ErrorKind::NotFound.into(),
        };
        let all_of = |values: Vec<(String, _)>, pattern: &str| -> BTreeMap<_, _> {
            let fits = |name: &str| pattern == "*" || fsutil::name_fits(pattern, name);
            let fitting = values.into_iter().filter(|(name, _)| fits(name));
            fitting
                .map(|(name, value)| (name, Entry::new(&value)))
                .collect()
        };
        let several = registry::key_of_all_values(path).map(|key| (key, "*"));
        let Some((key, pattern)) = several.or_else(|| split_pattern(path)) else {
            let place = registry::parse(path)?;
            let value = self.system.value(&place.key, &place.name)?;
            let entry = value.map(|value| Entry::new(&value));
            return self.if_there(entry.ok_or_else(missing));
        };
        let values = self.system.values(&registry::parse_key(key)?)?;
        let Some(values) = self.if_there(values.ok_or_else(missing))? else {
            return Ok(None);
        };
        let values = all_of(values, pattern);
        if values.is_empty() && pattern != "*" && self.recipe.all_files_required {
            let problem = format!("registry glob {place} matched no values");
            return Err(Error::unexpected(problem));
        }
        Ok(Some(Entry {
            values,
            ..Entry::default()
        }))
    }

    fn copy_value(&self, file: &Path, selector: &JsonSelector, to: &Path) -> Result<()> {
        let Some(json) = self.if_there(fsutil::read(file))? else {
            return Ok(());
        };
        let value = selector.text_in(&String::from_utf8_lossy(&json));
        let json = serde_json::Value::from(value).to_string();
        fsutil::write_at(to, json.as_bytes(), fsutil::changed(file)?)
    }

    fn copy_named(&self, from: &Path, to: &Path) -> Result<()> {
        let Some(changed) = self.if_there(fsutil::changed(from))? else {
            return Ok(());
        };
        if from.is_dir() {
            return fsutil::copy_folder(from, to);
        }
        // Two versions of a launcher can have the same file in the saved login. The one that was
        // used last counts.
        if to.is_file() && fsutil::changed(to).is_ok_and(|other| other > changed) {
            return Ok(());
        }
        fsutil::copy_file(from, to)
    }

    /// A file that the older copy of this login has, that the recipe names in full, and that is gone
    /// now. An empty file does not count, because the journal of a database comes and goes.
    pub fn missing_file(&self, older: &BTreeMap<String, u64>) -> Result<Option<String>> {
        let parts = self.parts()?;
        // Two versions of a launcher can have the same file in the saved login.
        let is_there = |name: &str| {
            let mut same = parts.iter().filter(|part| part.saved_as == name);
            same.any(|part| matches!(&part.place, Place::Files(path) if Path::new(path).exists()))
        };
        let named = parts
            .iter()
            .filter(|part| matches!(&part.place, Place::Files(path) if !fsutil::has_pattern(path)));
        let mut names = named.map(|part| &part.saved_as);
        let was_there = |name: &str| older.get(name).is_some_and(|&size| size > 0);
        Ok(names
            .find(|name| was_there(name) && !is_there(name))
            .cloned())
    }

    /// Fails if a saved login with these files lacks a part that every login has.
    pub fn check_files(&self, files: &BTreeMap<String, u64>) -> Result<()> {
        let parts = self.parts()?;
        let lacks = |what: &str| Err(Error::unexpected(format!("the saved login has no {what}")));
        for part in parts.iter().filter(|_| self.recipe.all_files_required) {
            let name = match &part.place {
                Place::Registry(_) => REGISTRY_FILE,
                // A pattern can find nothing.
                Place::Files(path) if fsutil::has_pattern(path) => continue,
                Place::Files(_) | Place::Json { .. } => part.saved_as.trim_end_matches('/'),
            };
            let is_in = |file: &String| {
                let below = file.strip_prefix(name);
                below.is_some_and(|below| below.is_empty() || below.starts_with('/'))
            };
            if !files.keys().any(is_in) {
                return lacks(name);
            }
        }
        for live in &self.recipe.required_login_files {
            let saved = self.saved_place(live, ".").unwrap_or_default();
            let size = files.get(&saved.replace('\\', "/"));
            if size.is_none_or(|&size| size == 0) {
                return lacks(live);
            }
        }
        Ok(())
    }

    /// Whether somebody is signed in. The app's own ID file does not count, because it stays when a
    /// launcher signs out.
    pub fn has_login(&self) -> Result<bool> {
        let mut has_part = false;
        for part in self.parts()? {
            let is_own = |path: &str| self.makes_own_id() && self.names_account(Path::new(path));
            if matches!(&part.place, Place::Files(path) if is_own(path)) {
                continue;
            }
            if self.is_there(&part.place)? {
                has_part = true;
            } else if self.recipe.all_files_required {
                return Ok(false);
            }
        }
        let required = &self.recipe.required_login_files;
        match check_required(required, |raw| self.expand(raw)) {
            // This says nothing about the login.
            Err(error) if error.cause().is_some() => Err(error),
            found => Ok(has_part && found.is_ok()),
        }
    }

    fn is_there(&self, place: &Place) -> Result<bool> {
        Ok(match place {
            Place::Registry(place) => {
                let values = self.registry_values(place)?;
                values.iter().any(|(_, value)| !value.is_empty)
            }
            Place::Json { file, selector } => match fsutil::read(Path::new(file)) {
                Err(error) if error.cause() == Some(Cause::NotFound) => false,
                json => {
                    let json = json?;
                    !selector.text_in(&String::from_utf8_lossy(&json)).is_empty()
                }
            },
            Place::Files(path) => {
                let mut is_filled = false;
                for found in fsutil::find(path)? {
                    is_filled |= !found.is_dir() || !names_in(&found)?.is_empty();
                }
                is_filled
            }
        })
    }

    /// The values that a place in the registry names now, with their full names.
    pub fn registry_values(&self, place: &str) -> Result<Vec<(String, Entry)>> {
        let path = registry_path(place).unwrap_or(place);
        let several = registry::key_of_all_values(path).map(|key| (key, "*"));
        let Some((key, pattern)) = several.or_else(|| split_pattern(path)) else {
            let place = registry::parse(path)?;
            let value = self.system.value(&place.key, &place.name)?;
            let named = value.map(|value| (full_name(&place.key, &place.name), Entry::new(&value)));
            return Ok(named.into_iter().collect());
        };
        let key = registry::parse_key(key)?;
        let values = self.system.values(&key)?.unwrap_or_default().into_iter();
        Ok(values
            .filter(|(name, _)| pattern == "*" || fsutil::name_fits(pattern, name))
            .map(|(name, value)| (full_name(&key, &name), Entry::new(&value)))
            .collect())
    }

    /// The files of the login that is there now. The app's own files are left out.
    pub fn live_files(&self) -> Result<Vec<PathBuf>> {
        let mut files = Vec::new();
        for part in self.parts()? {
            let found = match &part.place {
                Place::Registry(_) => continue,
                Place::Json { file, .. } => vec![PathBuf::from(file)],
                Place::Files(path) => fsutil::find(path)?,
            };
            for path in found {
                add_files(path, &mut files)?;
            }
        }
        files.retain(|file| !(self.makes_own_id() && self.names_account(file)));
        files.sort();
        files.dedup();
        Ok(files)
    }

    /// Fails if the saved login lacks a file that every login has.
    pub fn check_saved(&self, login: &Path) -> Result<()> {
        check_required(&self.recipe.required_login_files, |live| {
            let place = self.saved_place(live, &login.to_string_lossy());
            place.unwrap_or_default()
        })
    }

    /// The ID of an account that the app itself has given one. Without an ID, it makes a new one.
    pub fn give_id(&self, id: Option<&str>) -> Result<String> {
        let file = self.expand(&self.recipe.unique_id_file);
        let file = Path::new(&file);
        let id = match id {
            Some(id) => id.to_owned(),
            // 16 hexadecimal digits, as in TcNo.
            None => random_name()?,
        };
        fsutil::write(file, id.as_bytes()).map_err(Error::or_needs_administrator)?;
        Ok(id)
    }
}

/// The same for each way to write the name of a registry value.
fn full_name(key: &Key, name: &str) -> String {
    format!("{:?}\\{}:{name}", key.hive, key.path.trim_matches('\\')).to_lowercase()
}

/// The values that a saved login puts into the registry, by their full names.
pub fn saved_values(dump: &Dump) -> Result<Vec<(String, Entry)>> {
    let mut found = Vec::new();
    for (place, entry) in &dump.0 {
        let path = registry_path(place).unwrap_or(place);
        if entry.values.is_empty() {
            let place = registry::parse(path)?;
            found.push((full_name(&place.key, &place.name), entry.clone()));
        } else if let Some((key, _)) = split_place(path) {
            let key = registry::parse_key(key)?;
            let values = entry.values.iter();
            found.extend(values.map(|(name, entry)| (full_name(&key, name), entry.clone())));
        }
    }
    Ok(found)
}

/// Adds this file, or all files in this folder.
fn add_files(path: PathBuf, files: &mut Vec<PathBuf>) -> Result<()> {
    if fsutil::is_unfinished(path.file_name().unwrap_or_default()) {
        return Ok(());
    }
    let looked = || format!("look at {}", path.display());
    match path.symlink_metadata() {
        Err(error) if Cause::of(&error) == Cause::NotFound => Ok(()),
        Err(error) => Err(Error::system(looked)(error)),
        Ok(kind) if kind.is_dir() => {
            let names = fsutil::names_in(&path).map_err(Error::system(looked))?;
            let mut names = names.iter();
            names.try_for_each(|name| add_files(path.join(name), files))
        }
        Ok(_) => {
            files.push(path);
            Ok(())
        }
    }
}

/// Copies everything that fits a pattern.
fn copy_all(pattern: &str, to: &Path) -> Result<()> {
    fsutil::create_folder(to)?;
    for from in fsutil::find(pattern)? {
        let name = from.file_name().unwrap_or_default();
        if !fsutil::is_unfinished(name) {
            fsutil::copy_folder(&from, &to.join(name))?;
        }
    }
    Ok(())
}

/// Fails if one of these files is missing or empty. A launcher whose account has signed out keeps
/// its settings, and they must not replace a saved login.
pub fn check_required(patterns: &[String], resolve: impl Fn(&str) -> String) -> Result<()> {
    for raw in patterns {
        let path = resolve(raw);
        let path = path.trim();
        if raw.trim().is_empty() || path.is_empty() {
            return Err(Error::unexpected(
                "required login file has an empty or unmapped path",
            ));
        }
        let found = fsutil::find(path)?;
        let mut files = found.iter().filter_map(|path| path.metadata().ok());
        if !files.any(|file| file.is_file() && file.len() > 0) {
            return Err(Error::unexpected(format!(
                "required login file {path:?} is missing or empty; sign in to the launcher and save the account again"
            )));
        }
    }
    Ok(())
}

/// A folder that cannot be read is an error. It must not look like an empty one.
fn names_in(folder: &Path) -> Result<Vec<OsString>> {
    fsutil::names_in(folder).map_err(Error::system(|| format!("look into {}", folder.display())))
}
