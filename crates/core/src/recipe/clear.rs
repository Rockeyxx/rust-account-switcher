//! Deletes the login, so that the launcher opens its sign-in page.

use std::fs;
use std::path::{Path, PathBuf};

use super::Installed;
use super::registry_dump::split_pattern;
use super::save::{Part, Place};
use super::select::{JSON_EMPTY_VALUE, has_action, registry_path, replace_json, split_action};
use crate::error::{Cause, Error, Result};
use crate::os::Value;
use crate::{fsutil, paths, registry, safe_delete};

/// `REG_DIR::<registry value>::<relative path>` is a file in a folder that the registry names, such
/// as the one of a game.
const REGISTRY_FOLDER: &str = "REG_DIR::";

impl Installed<'_> {
    /// Deletes what names the account. The rest of the login has no name then, whatever happens next.
    pub fn clear_id(&self) -> Result<()> {
        if let Some(place) = self.id_value() {
            return self.clear_value(place);
        }
        if let Some(folder) = self.id_folder() {
            self.check_delete(&folder)?;
            return fsutil::remove(&folder);
        }
        let is_one_value = |part: &Part| matches!(part.place, Place::Json { .. });
        let Some(pattern) = self.id_file() else {
            return Ok(());
        };
        if self.parts()?.iter().any(is_one_value) {
            // The ID is the whole login, so there is never a half of it.
            return Ok(());
        }
        for file in fsutil::find(&pattern)? {
            self.check_delete(&file)?;
            fsutil::remove(&file)?;
        }
        Ok(())
    }

    /// Deletes the files that fit a pattern. The others are replaced when a login is restored.
    pub fn clear_patterns(&self) -> Result<()> {
        for part in self.parts()? {
            let Place::Files(pattern) = &part.place else {
                continue;
            };
            if fsutil::has_pattern(pattern) {
                for file in fsutil::find(pattern)? {
                    self.check_delete(&file)?;
                    fsutil::remove(&file)?;
                }
            }
        }
        Ok(())
    }

    /// Deletes everything that the recipe clears.
    pub fn clear(&self) -> Result<()> {
        self.clear_files()?;
        self.clear_registry()
    }

    /// Deletes the files, and empties the values in files that have other settings too.
    pub fn clear_files(&self) -> Result<()> {
        for place in self.places_to_clear() {
            if registry_path(place).is_some() {
                continue;
            }
            if has_action(place, JSON_EMPTY_VALUE) {
                self.empty_value(place)?;
                continue;
            }
            let Some(path) = safe_delete::resolve(place, self.system, &self.context())? else {
                continue;
            };
            for found in safe_delete::matches(&path)? {
                self.check_delete(&found)?;
                fsutil::remove(&found)?;
            }
        }
        Ok(())
    }

    /// Deletes the registry values. TcNo does the same whether the recipe wants them deleted or
    /// empty.
    pub fn clear_registry(&self) -> Result<()> {
        let mut places = self.places_to_clear().filter_map(registry_path);
        places.try_for_each(|place| self.clear_value(place))
    }

    fn clear_value(&self, path: &str) -> Result<()> {
        let several = registry::key_of_all_values(path).map(|key| (key, "*"));
        let Some((key, pattern)) = several.or_else(|| split_pattern(path)) else {
            let place = registry::parse(path)?;
            return self.system.delete_value(&place.key, &place.name);
        };
        let key = registry::parse_key(key)?;
        for (name, _) in self.system.values(&key)?.unwrap_or_default() {
            if pattern == "*" || fsutil::name_fits(pattern, &name) {
                self.system.delete_value(&key, &name)?;
            }
        }
        Ok(())
    }

    fn places_to_clear(&self) -> impl Iterator<Item = &str> {
        let places = self.recipe.path_list_to_clear.iter();
        places.map(|place| place.trim()).filter(|p| !p.is_empty())
    }

    fn check_delete(&self, path: &Path) -> Result<()> {
        safe_delete::check(&path.to_string_lossy(), self.system, self.folder)
    }

    fn empty_value(&self, place: &str) -> Result<()> {
        let (file, path) = split_action(JSON_EMPTY_VALUE, place)
            .ok_or_else(|| Error::unexpected("bad JSON_EMPTY_VALUE"))?;
        let file = self.expand(file);
        let file = Path::new(&file);
        let json = match fsutil::read(file) {
            Err(error) if error.cause() == Some(Cause::NotFound) => return Ok(()),
            json => json?,
        };
        let changed = fsutil::changed(file)?;
        let json = replace_json(&String::from_utf8_lossy(&json), path, r#""""#)?;
        fsutil::write_at(file, json.as_bytes(), changed)
    }

    /// The files that only Add account deletes, as far as they exist. A launcher's own browser
    /// remembers the previous account in them.
    pub fn add_new_files(&self) -> Result<Vec<PathBuf>> {
        let mut files = Vec::new();
        for file in self.add_new_places()? {
            check_no_link(&file)?;
            match fs::symlink_metadata(&file) {
                Err(error) if Cause::of(&error) == Cause::NotFound => {}
                Err(error) => {
                    return Err(Error::system(|| format!("look at {}", file.display()))(
                        error,
                    ));
                }
                Ok(found) if found.is_file() => files.push(file),
                Ok(_) => {
                    let file = file.display();
                    let problem = format!("Add New login reset requires a regular file: {file}");
                    return Err(Error::unexpected(problem));
                }
            }
        }
        Ok(files)
    }

    fn add_new_places(&self) -> Result<Vec<PathBuf>> {
        let places = self.recipe.add_new_files_to_clear.iter();
        let place = |raw: &String| {
            if has_traversal(raw) {
                let problem = format!("Add New login file contains traversal: {raw}");
                return Err(Error::unexpected(problem));
            }
            self.exact_path(raw).map(PathBuf::from)
        };
        places.map(place).collect()
    }

    /// Moves these files aside, so that they can come back if the user cancels. An empty folder
    /// aside stands for a file that did not exist, because a new sign-in can create it. The cookies
    /// of one account would not fit to such a file of another one.
    pub fn set_aside(&self) -> Result<()> {
        let files = self.add_new_files()?;
        for file in self.add_new_places()? {
            let aside = aside_of(&file);
            if aside.exists() {
                // From an earlier try. The file there now is not the one from before the job.
                fsutil::remove(&file)?;
            } else if files.contains(&file) {
                fsutil::rename(&file, &aside)?;
            } else {
                fsutil::create_folder(&aside)?;
            }
        }
        Ok(())
    }

    /// Puts the files back that are aside.
    pub fn take_back(&self) -> Result<()> {
        for file in self.add_new_places()? {
            let aside = aside_of(&file);
            if aside.is_dir() {
                fsutil::remove(&file)?;
                fsutil::remove(&aside)?;
            } else if aside.exists() {
                fsutil::remove(&file)?;
                fsutil::rename(&aside, &file)?;
            }
        }
        Ok(())
    }

    pub fn has_files_aside(&self) -> Result<bool> {
        let places = self.add_new_places()?;
        Ok(places.iter().any(|file| aside_of(file).exists()))
    }

    /// Tries all of them, and returns the first error.
    pub fn discard_aside(&self) -> Result<()> {
        let places = self.add_new_places()?;
        let discarded = places.iter().map(|file| fsutil::remove(&aside_of(file)));
        discarded.fold(Ok(()), Result::and)
    }

    /// Deletes the files that the app was just writing when it was ended.
    pub fn remove_unfinished(&self) -> Result<()> {
        for part in self.parts()? {
            let path = match &part.place {
                Place::Registry(_) => continue,
                Place::Json { file, .. } | Place::Files(file) => file,
            };
            let path = Path::new(path);
            remove_unfinished_in(path.parent().unwrap_or(path), false)?;
            for found in fsutil::find(&path.to_string_lossy())? {
                remove_unfinished_in(&found, true)?;
            }
        }
        Ok(())
    }

    /// The files that a game leaves behind for the last account. A game that is not installed has
    /// none.
    pub fn switch_files(&self) -> Result<Vec<PathBuf>> {
        let mut files = Vec::new();
        for raw in &self.recipe.switch_files_to_clear {
            if has_traversal(raw) {
                let problem = format!("switch cleanup file contains traversal: {raw}");
                return Err(Error::unexpected(problem));
            }
            match raw.trim().strip_prefix(REGISTRY_FOLDER) {
                Some(place) => files.extend(self.file_in_registry_folder(place)?),
                None => files.push(self.exact_path(raw)?.into()),
            }
        }
        Ok(files)
    }

    fn file_in_registry_folder(&self, place: &str) -> Result<Option<PathBuf>> {
        let parts = place.split_once("::");
        let parts = parts.map(|(value, file)| (value.trim(), file.trim()));
        let is_right = |(value, file): &(&str, &str)| {
            !value.is_empty()
                && !file.is_empty()
                && !file.contains([':', '*', '?', '[', ']'])
                && !file.starts_with(['/', '\\'])
        };
        let Some((value, file)) = parts.filter(is_right) else {
            return Err(Error::unexpected(format!(
                "switch cleanup entry must be {REGISTRY_FOLDER}<registry value>::<relative path>: {place}"
            )));
        };
        let value = registry::parse(value)?;
        let Some(Value::Text(folder) | Value::ExpandText(folder)) =
            self.system.value(&value.key, &value.name)?
        else {
            return Ok(None);
        };
        let folder = folder.trim();
        let file = PathBuf::from(paths::join(folder, file));
        let is_usable = Path::new(folder).is_absolute() && self.check_delete(&file).is_ok();
        Ok(is_usable.then_some(file))
    }

    /// A path of the recipe that stands for exactly one file, and that may be deleted.
    fn exact_path(&self, raw: &str) -> Result<String> {
        let path = safe_delete::resolve(raw, self.system, &self.context())?.unwrap_or_default();
        if !Path::new(&path).is_absolute() || fsutil::has_pattern(&path) {
            let problem = format!("invalid session directory: {path}");
            return Err(Error::unexpected(problem));
        }
        self.check_delete(Path::new(&path))?;
        Ok(path)
    }
}

/// Where a file is while it is aside.
fn aside_of(file: &Path) -> PathBuf {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    file.with_file_name(format!(".raswitcher-{name}"))
}

/// Does nothing if this is no folder.
fn remove_unfinished_in(folder: &Path, deep: bool) -> Result<()> {
    if !folder.is_dir() || fsutil::is_link(folder)? {
        return Ok(());
    }
    for name in fsutil::names_in(folder).unwrap_or_default() {
        let path = folder.join(&name);
        if fsutil::is_unfinished(&name) {
            fsutil::remove(&path)?;
        } else if deep {
            remove_unfinished_in(&path, deep)?;
        }
    }
    Ok(())
}

/// Deletes the files as far as possible. A running game has its program open, and that must not stop
/// a switch.
pub fn delete_switch_files(files: &[PathBuf]) {
    for file in files {
        let is_file = fs::symlink_metadata(file).is_ok_and(|found| found.is_file());
        if is_file && check_no_link(file).is_ok() {
            let _ = fsutil::remove(file);
        }
    }
}

/// Fails if the path or a folder above it is a link.
pub fn check_no_link(path: &Path) -> Result<()> {
    if !path.is_absolute() {
        return Err(Error::unexpected("session path must be absolute"));
    }
    for part in path.ancestors() {
        match fsutil::is_link(part) {
            Ok(true) => {
                let part = part.display();
                let problem = format!("session path contains a link: {part}");
                return Err(Error::unexpected(problem));
            }
            Err(error) if error.cause() != Some(Cause::NotFound) => return Err(error),
            _ => {}
        }
    }
    Ok(())
}

pub fn has_traversal(path: &str) -> bool {
    path.split(['/', '\\']).any(|part| part == "..")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_through_a_link_is_refused() {
        let root = tempfile::tempdir().unwrap();
        let (real, link) = (root.path().join("real"), root.path().join("link"));
        fs::create_dir_all(&real).unwrap();
        fs::write(real.join("file"), "a").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&real, &link).unwrap();
        #[cfg(windows)]
        std::os::windows::fs::symlink_dir(&real, &link).unwrap();

        for right in [
            real.join("file"),
            real.join("none"),
            root.path().join("none/a"),
        ] {
            assert!(check_no_link(&right).is_ok(), "{}", right.display());
        }
        for wrong in [link.clone(), link.join("file"), link.join("none")] {
            let problem = check_no_link(&wrong).unwrap_err().to_string();
            assert!(problem.contains("contains a link"), "{problem}");
        }
    }
}
