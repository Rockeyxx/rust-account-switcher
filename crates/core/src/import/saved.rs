//! A login that TcNo has saved: whose it is, and whether a switch could use it.
//!
//! The C# version saved some launchers in another layout and under IDs that it had made up. The files
//! say whose login it is, so the ID is read from them and not from TcNo's list.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::SystemTime;

use super::riot;
use crate::error::{Cause, Error, Result};
use crate::fsutil;
use crate::os::Key;
use crate::paths;
use crate::recipe::Installed;
use crate::recipe::leveldb;
use crate::recipe::registry_dump::{Dump, Entry, split_pattern, split_place};
use crate::recipe::restore::read_dump;
use crate::recipe::save::{Place, REGISTRY_FILE};
use crate::recipe::select::{JSON_SELECT, JsonSelector, has_action, is_yaml_select, registry_path};
use crate::recipe::unique_id::{id_from_value, rockstar_email};
use crate::recipe::variables::Variables;
use crate::registry;

/// The files of a saved login by their names with `/` between them, with size and time.
pub type Files = BTreeMap<String, (u64, SystemTime)>;

/// The files in this folder. Fails at a link, because it can lead out of the folder.
pub fn files_in(folder: &Path) -> Result<Files> {
    let mut files = Files::new();
    add_files(folder, "", &mut files)?;
    if files.contains_key("") {
        return Err(Error::unexpected("the saved login is not a folder"));
    }
    Ok(files)
}

fn add_files(path: &Path, name: &str, files: &mut Files) -> Result<()> {
    let looked = || format!("look at {}", path.display());
    let found = fs::symlink_metadata(path).map_err(Error::system(looked))?;
    if found.is_symlink() {
        return Err(Error::unexpected("there is a link among the saved files"));
    }
    if !found.is_dir() {
        let changed = found.modified().map_err(Error::system(looked))?;
        files.insert(name.to_owned(), (found.len(), changed));
        return Ok(());
    }
    for below in fsutil::names_in(path).map_err(Error::system(looked))? {
        let text = below
            .to_str()
            .ok_or_else(|| Error::unexpected("a saved file has an impossible name"))?;
        let name = [name, text].join("/");
        add_files(&path.join(text), name.trim_start_matches('/'), files)?;
    }
    Ok(())
}

/// A saved login in the folder of TcNo, or a copy of it.
pub struct SavedLogin<'a> {
    pub installed: Installed<'a>,
    pub folder: &'a Path,
    /// The ID in TcNo's list.
    pub listed_id: &'a str,
}

impl SavedLogin<'_> {
    /// The ID that the launcher will name after a switch to this login. Fails if the login cannot be
    /// used.
    pub fn check(&self) -> Result<String> {
        let files = files_in(self.folder)?;
        if self.installed.has_session() {
            let session = self.installed.session()?;
            return Ok(session.open(self.folder, self.listed_id)?.id);
        }
        let id = match self.id()? {
            id if id.is_empty() => return Err(Error::unexpected("the saved login has no ID")),
            id => id,
        };
        let mut sizes: BTreeMap<_, _> = files
            .iter()
            .map(|(name, (size, _))| (name.clone(), *size))
            .collect();
        if let Some(id_file) = self.own_id_file() {
            sizes.remove(&id_file);
            if !self.has_part(&sizes)? {
                return Err(Error::unexpected("only the ID file was saved"));
            }
            sizes.insert(id_file, id.len() as u64);
        }
        self.installed.check_files(&sizes)?;
        self.installed.check_saved(self.folder)?;
        Ok(id)
    }

    /// Copies the login into the empty folder `into`, in the layout that a switch wants. TcNo can run
    /// at the same time, so the copy counts only if nothing has changed meanwhile.
    pub fn copy(&self, into: &Path) -> Result<()> {
        let before = files_in(self.folder)?;
        let id_file = &self.installed.recipe.unique_id_file;
        if is_yaml_select(id_file) && riot::is_old(self.folder) {
            riot::convert(self.folder, "", &BTreeMap::new(), id_file, into)?;
        } else {
            fsutil::copy_folder(self.folder, into)?;
        }
        if files_in(self.folder)? != before {
            return Err(Error::unexpected("TcNo has changed the login meanwhile"));
        }
        self.convert_registry(into)?;
        if let Some(id_file) = self.own_id_file().map(|name| into.join(name))
            && !id_file.exists()
        {
            fsutil::write(&id_file, self.listed_id.as_bytes())?;
        }
        Ok(())
    }

    /// The app's own ID file in a saved login, if the launcher has no ID that can be read.
    fn own_id_file(&self) -> Option<String> {
        let installed = &self.installed;
        let live = installed.makes_own_id().then(|| installed.id_file())??;
        let saved = installed.reader(None).saved_place(&live, ".")?;
        let saved = saved.replace('\\', "/");
        Some(saved.trim_start_matches("./").to_owned())
    }

    /// Whether one of these files belongs to the login. Other ones do not make a login.
    fn has_part(&self, files: &BTreeMap<String, u64>) -> Result<bool> {
        let dump = read_dump(self.folder)?;
        for part in self.installed.parts()? {
            let has_it = match &part.place {
                Place::Registry(place) => entry_of(&dump, place)?.is_some(),
                _ => {
                    let folder = format!("{}/", part.saved_as.trim_end_matches('/'));
                    files.iter().any(|(name, &size)| {
                        size > 0 && (*name == part.saved_as || name.starts_with(&folder))
                    })
                }
            };
            if has_it {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn id(&self) -> Result<String> {
        let installed = &self.installed;
        let recipe = installed.recipe;
        let place = recipe.unique_id_file.trim();
        let login = self.folder.to_string_lossy();
        if let Some(id_file) = self.own_id_file() {
            return match fsutil::read(&self.folder.join(id_file)) {
                Ok(id) => Ok(String::from_utf8_lossy(&id).trim().to_owned()),
                Err(error) if error.cause() == Some(Cause::NotFound) => {
                    Ok(self.listed_id.to_owned())
                }
                Err(error) => Err(error),
            };
        }
        if let Some(place) = installed.id_value() {
            let entry = entry_of(&read_dump(self.folder)?, place)?;
            return entry.map_or(Ok(String::new()), |entry| id_from(&entry));
        }
        if is_yaml_select(place) {
            return riot::id(self.folder, place);
        }
        let reader = installed.reader(Some(&login));
        let method = recipe.unique_id_method.trim();
        if has_action(place, JSON_SELECT) || has_action(method, JSON_SELECT) {
            return self.json_id(place, method);
        }
        if leveldb::is_reference(place) {
            return reader.value(place, &Variables::new());
        }
        let live = installed.id_file().unwrap_or_default();
        let saved = reader
            .saved_place(&live, &login)
            .ok_or_else(|| Error::unexpected("the saved login has no file with the ID"))?;
        if method.eq_ignore_ascii_case("BUILTIN") {
            return rockstar_id(&saved);
        }
        let text = fsutil::read(Path::new(&saved))?;
        let pattern = paths::recipe_regex(&recipe.unique_id_regex)
            .map_err(|error| Error::unexpected(format!("unique id regex: {error}")))?
            .ok_or_else(|| Error::unexpected("the recipe does not say how to read the ID"))?;
        let text = String::from_utf8_lossy(&text);
        let found = pattern.captures(&text);
        let found = found.and_then(|found| found.get(1).or(found.get(0)));
        Ok(found.map_or("", |id| id.as_str()).trim().to_owned())
    }

    /// The recipe can save the whole file, or only this one value.
    fn json_id(&self, place: &str, method: &str) -> Result<String> {
        let selector = match has_action(place, JSON_SELECT) {
            true => place.to_owned(),
            false => format!("{method}::{place}"),
        };
        let wanted = JsonSelector::parse(&selector)?;
        let id_file = self.installed.id_file();
        for part in self.installed.parts()? {
            if let Place::Json { file, selector } = &part.place
                && Some(file) == id_file.as_ref()
                && selector.path == wanted.path
            {
                let value = fsutil::read(&part.saved_in(self.folder))?;
                return serde_json::from_slice(&value)
                    .map_err(|error| Error::unexpected(format!("the saved ID: {error}")));
            }
        }
        let login = self.folder.to_string_lossy();
        let reader = self.installed.reader(Some(&login));
        reader.value(&selector, &Variables::new())
    }

    /// The C# version named each registry value, where today's recipe has a pattern for them.
    fn convert_registry(&self, login: &Path) -> Result<()> {
        let dump = read_dump(login)?;
        let mut new = dump.clone();
        for part in self.installed.parts()? {
            if let Place::Registry(place) = part.place
                && dump.get(place).is_none()
                && let Some(entry) = entry_of(&dump, place)?
            {
                new.0.insert(place.to_owned(), entry);
            }
        }
        if new == dump {
            return Ok(());
        }
        let json = serde_json::to_string_pretty(&new)
            .map_err(|error| Error::unexpected(format!("write {REGISTRY_FILE}: {error}")))?;
        fsutil::write(&login.join(REGISTRY_FILE), json.as_bytes())
    }
}

/// The saved values that a place of the recipe names. Nothing if there are none.
fn entry_of(dump: &Dump, place: &str) -> Result<Option<Entry>> {
    if let Some(entry) = dump.get(place) {
        let has_value = !entry.text.is_empty() || !entry.values.is_empty();
        return Ok(has_value.then(|| entry.clone()));
    }
    let Some((key, pattern)) = split_pattern(registry_path(place).unwrap_or(place)) else {
        return Ok(None);
    };
    let key = registry::parse_key(key)?;
    let mut values = BTreeMap::new();
    for (saved, entry) in &dump.0 {
        let saved = split_place(registry_path(saved).unwrap_or(saved));
        if let Some((saved_key, name)) = saved
            && fsutil::name_fits(pattern, name)
            && !entry.text.is_empty()
            && is_same_key(&registry::parse_key(saved_key)?, &key)
        {
            values.insert(name.to_owned(), entry.clone());
        }
    }
    let entry = Entry {
        values,
        ..Entry::default()
    };
    Ok((!entry.values.is_empty()).then_some(entry))
}

fn is_same_key(one: &Key, other: &Key) -> bool {
    one.hive == other.hive && one.path.eq_ignore_ascii_case(&other.path)
}

/// The ID that a switch would read from this registry value.
fn id_from(entry: &Entry) -> Result<String> {
    let entry = entry.values.values().next().unwrap_or(entry);
    let value = registry::from_text(entry.kind, &entry.text)?;
    Ok(value.as_ref().map(id_from_value).unwrap_or_default())
}

/// The mail address in the newest file that has one.
fn rockstar_id(pattern: &str) -> Result<String> {
    let mut files = fsutil::find(pattern)?;
    files.sort_by_key(|file| Reverse(fsutil::changed(file).ok()));
    for file in files {
        let text = fsutil::read(&file)?;
        if let Some(mail) = rockstar_email(&String::from_utf8_lossy(&text)) {
            return Ok(mail.to_owned());
        }
    }
    Ok(String::new())
}
