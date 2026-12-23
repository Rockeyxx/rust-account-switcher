//! Finds the ID of the account that is signed in to a launcher.

use std::cmp::Reverse;
use std::io;
use std::path::{Path, PathBuf};

use sha1::{Digest as _, Sha1};

use super::registry_dump::split_pattern;
use super::select::{
    JSON_SELECT, JsonSelector, Part, YamlSelector, has_action, is_yaml_select, registry_path,
};
use super::session_paths::is_same;
use super::{Installed, leveldb, save};
use crate::error::{Error, Result};
use crate::os::{Registry, Value};
use crate::{fsutil, paths, registry};

/// The method of launchers whose accounts have no ID that the app can read.
const OWN_ID: &str = "CREATE_ID_FILE";

/// A file that Windows has encrypted for this user is never larger.
const LARGEST_PROTECTED_FILE: usize = 4 << 20;

impl Installed<'_> {
    /// Whether the app itself makes the ID and keeps it in a file next to the login.
    pub fn makes_own_id(&self) -> bool {
        self.method().eq_ignore_ascii_case(OWN_ID)
    }

    fn method(&self) -> &str {
        self.recipe.unique_id_method.trim()
    }

    /// The ID of the signed-in account. Fails if a file is missing that every login has.
    pub fn unique_id(&self) -> Result<String> {
        save::check_required(&self.recipe.required_login_files, |raw| self.expand(raw))?;
        let place = self.recipe.unique_id_file.trim();
        let method = self.method().to_uppercase();
        match method.as_str() {
            "DPAPI_JSON_SELECT" => self.protected_id(place),
            "REGKEY" => registry_id(self.system, place),
            OWN_ID => self.text_of(place).map(|text| text.trim().to_owned()),
            "BUILTIN" => self.built_in_id(place),
            "LEVELDB" => self.leveldb_id(place),
            "YAML_SELECT" => self.yaml_id(place),
            "STEAM" => Err(Error::unexpected("STEAM unique id: use Steam service")),
            _ if method.starts_with(JSON_SELECT) || has_action(place, JSON_SELECT) => {
                self.json_id(place)
            }
            _ => self.id_in_text(place),
        }
    }

    /// Whether the ID stands in one of several files, and the newest one counts.
    pub fn has_id_in_several_files(&self) -> bool {
        self.id_file()
            .is_some_and(|file| fsutil::has_pattern(&file))
    }

    /// The folder of the database that has the ID.
    pub fn id_folder(&self) -> Option<PathBuf> {
        let place = self.recipe.unique_id_file.trim();
        let reference = leveldb::is_reference(place).then(|| leveldb::Reference::parse(place));
        let folder = self.expand(reference?.ok()?.folder);
        (!folder.is_empty()).then(|| folder.into())
    }

    /// The registry value that has the ID, or a pattern for it.
    pub fn id_value(&self) -> Option<&str> {
        let place = self.recipe.unique_id_file.trim();
        let is_registry = self.method().eq_ignore_ascii_case("REGKEY");
        is_registry.then(|| registry_path(place).unwrap_or(place))
    }

    /// Whether the ID of the account comes from this file.
    pub fn names_account(&self, file: &Path) -> bool {
        let Some(id_file) = self.id_file() else {
            return false;
        };
        let (folder, name) = paths::split(&id_file);
        let is_in_folder = file
            .parent()
            .is_some_and(|parent| is_same(&parent.to_string_lossy(), &folder));
        let found = file.file_name().unwrap_or_default().to_string_lossy();
        is_in_folder && (fsutil::name_fits(name, &found) || name.eq_ignore_ascii_case(&found))
    }

    /// The file that has the ID, or a pattern for several. Nothing if the ID is somewhere else.
    pub fn id_file(&self) -> Option<String> {
        let place = self.recipe.unique_id_file.trim();
        let file = if is_yaml_select(place) {
            YamlSelector::parse(place).ok()?.file
        } else if has_action(place, JSON_SELECT) {
            JsonSelector::parse(place).ok()?.file
        } else if self.method().eq_ignore_ascii_case("REGKEY") || leveldb::is_reference(place) {
            return None;
        } else {
            // `<file>::<path>` if the method has the name of the action.
            place.split("::").next()?
        };
        Some(self.expand(file)).filter(|file| !file.is_empty())
    }

    fn text_of(&self, place: &str) -> Result<String> {
        let data = fsutil::read(Path::new(&self.expand(place)))?;
        Ok(String::from_utf8_lossy(&data).into_owned())
    }

    fn id_in_text(&self, place: &str) -> Result<String> {
        let text = self.text_of(place)?;
        let pattern = paths::recipe_regex(&self.recipe.unique_id_regex)
            .map_err(|error| Error::unexpected(format!("unique id regex compile: {error}")))?;
        let Some(pattern) = pattern else {
            return Ok(text.trim().to_owned());
        };
        let found = pattern
            .captures(&text)
            .ok_or_else(|| Error::unexpected("unique id regex: no match"))?;
        let group = if found.len() > 1 { 1 } else { 0 };
        let id = found.get(group).map_or("", |id| id.as_str());
        Ok(id.trim().to_owned())
    }

    fn json_id(&self, place: &str) -> Result<String> {
        let mut key = place.to_owned();
        if !has_action(place, JSON_SELECT) {
            key = format!("{}::{place}", self.method());
        }
        let selector = JsonSelector::parse(&key)
            .map_err(|_| Error::unexpected("bad JSON_SELECT UniqueIdFile"))?;
        Ok(selector.text_in(&self.text_of(selector.file)?))
    }

    fn yaml_id(&self, place: &str) -> Result<String> {
        if !is_yaml_select(place) {
            return Err(Error::unexpected(
                "YAML_SELECT unique id requires a YAML_SELECT:: reference",
            ));
        }
        let selector = YamlSelector::parse(place)?;
        let id = selector.select(&self.expand(selector.file));
        match id.map_err(while_reading)?.as_str() {
            "" => Err(Error::unexpected("read unique id: value is empty")),
            id => Ok(id.to_owned()),
        }
    }

    fn leveldb_id(&self, place: &str) -> Result<String> {
        if place.is_empty() {
            return Err(Error::unexpected("empty UniqueIdFile"));
        }
        if !leveldb::is_reference(place) {
            return Err(Error::unexpected(
                "LEVELDB unique id requires leveldb: reference",
            ));
        }
        let reference = leveldb::Reference::parse(place)?;
        leveldb::Database::open(&self.expand(reference.folder))?
            .value(reference.key, reference.json_path)
    }

    fn protected_id(&self, place: &str) -> Result<String> {
        let mut key = place.to_owned();
        if !has_action(place, JSON_SELECT) {
            key = format!("{JSON_SELECT}::{place}");
        }
        let selector = JsonSelector::parse(&key)?;
        if selector.part != Part::Whole {
            return Err(Error::unexpected(
                "protected unique id requires a scalar JSON_SELECT reference",
            ));
        }
        let json = self.read_protected(Path::new(&self.expand(selector.file)))?;
        let id = selector.select(&json)?;
        check_protected_id(&id)?;
        Ok(id)
    }

    /// The text of a file that is encrypted for this Windows user.
    pub fn read_protected(&self, file: &Path) -> Result<String> {
        let too_large = || Error::unexpected("descriptor JSON file exceeds the size limit");
        let data = fsutil::read(file)?;
        if data.len() > LARGEST_PROTECTED_FILE {
            return Err(too_large());
        }
        let plain = self.system.unprotect(&data)?;
        if plain.len() > LARGEST_PROTECTED_FILE {
            return Err(too_large());
        }
        Ok(String::from_utf8_lossy(&plain).into_owned())
    }

    fn built_in_id(&self, place: &str) -> Result<String> {
        if !self.key.trim().eq_ignore_ascii_case("rockstar") {
            let problem = format!("builtin unique id unsupported for platform {:?}", self.key);
            return Err(Error::unexpected(problem));
        }
        if place.is_empty() {
            return Err(Error::unexpected("empty built-in unique id file pattern"));
        }
        let pattern = self.expand(place);
        let mut files = fsutil::find(&pattern).unwrap_or_default();
        if files.is_empty() {
            let problem = format!("rockstar builtin unique id: no files matched {pattern}");
            return Err(Error::unexpected(problem));
        }
        files.sort_by_key(|file| Reverse(fsutil::changed(file).ok()));
        let emails = files.iter().filter_map(|file| {
            let data = fsutil::read(file).ok()?;
            rockstar_email(&String::from_utf8_lossy(&data)).map(str::to_owned)
        });
        emails.into_iter().next().ok_or_else(|| {
            let count = files.len();
            Error::unexpected(format!(
                "rockstar builtin unique id: no <Email> found in {count} files"
            ))
        })
    }
}

fn while_reading(error: Error) -> Error {
    match error {
        Error::Unexpected(what) => Error::unexpected(format!("read unique id: {what}")),
        error => error,
    }
}

/// The first mail address in a cache file of the Rockstar Games Launcher.
pub fn rockstar_email(text: &str) -> Option<&str> {
    let mut rest = text;
    loop {
        rest = rest.split_once("<Email>")?.1;
        let (email, behind) = rest.split_once("</Email>")?;
        if !email.trim().is_empty() {
            return Some(email.trim());
        }
        rest = behind;
    }
}

pub fn check_protected_id(id: &str) -> Result<()> {
    if id.is_empty() || id.len() > 128 {
        return Err(Error::unexpected(
            "protected JSON unique id has an invalid length",
        ));
    }
    if id.contains(|c: char| c.is_control() || c.is_whitespace()) {
        return Err(Error::unexpected(
            "protected JSON unique id contains invalid characters",
        ));
    }
    Ok(())
}

/// The ID in a registry value, or in the first one that fits a pattern such as `LastLogin_*`.
pub fn registry_id(registry: &dyn Registry, place: &str) -> Result<String> {
    let place = registry_path(place).unwrap_or(place.trim());
    if place.is_empty() {
        return Err(Error::unexpected("empty UniqueIdFile"));
    }
    let named = |what: &dyn std::fmt::Display| format!("unique id registry REG:{place}: {what}");
    let not_found = || Error::System {
        tried: named(&"read"),
        source: io::ErrorKind::NotFound.into(),
    };
    let value = if let Some((key, pattern)) = split_pattern(place) {
        let key = registry::parse_key(key)?;
        let values = registry.values(&key)?.ok_or_else(not_found)?;
        let mut fitting = values
            .into_iter()
            .filter(|(name, _)| fsutil::name_fits(pattern, name));
        let (_, value) = fitting.next().ok_or_else(|| {
            Error::unexpected(named(&format!("registry glob {place} matched no values")))
        })?;
        value
    } else {
        let place = registry::parse(place).map_err(|error| Error::unexpected(named(&error)))?;
        registry
            .value(&place.key, &place.name)?
            .ok_or_else(not_found)?
    };
    Ok(id_from_value(&value))
}

/// Numbers get their type behind them, and of binary data the ID is the SHA-1. The accounts of TcNo
/// have the same IDs.
pub(crate) fn id_from_value(value: &Value) -> String {
    match value {
        Value::Text(_) | Value::ExpandText(_) | Value::Texts(_) => {
            registry::to_text(value).trim().to_owned()
        }
        Value::Dword(number) => format!("{number}_{}", registry::DWORD),
        Value::Qword(number) => format!("{number}_{}", registry::QWORD),
        Value::Binary(data) | Value::Other { data, .. } => sha1_hex(data),
    }
}

pub fn sha1_hex(data: &[u8]) -> String {
    let digest = Sha1::digest(data);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}
