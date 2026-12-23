//! Puts a saved login back.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::Installed;
use super::registry_dump::Dump;
use super::save::{Place, REGISTRY_FILE};
use super::select::{JsonSelector, registry_path, replace_json};
use super::session_paths::is_same;
use crate::error::{Cause, Error, Result};
use crate::fsutil;

/// What has to be done for the files of a login.
#[derive(Default)]
struct Copies {
    folders: Vec<PathBuf>,
    /// From and to.
    files: Vec<(PathBuf, PathBuf)>,
}

impl Installed<'_> {
    /// Copies a saved login to where the launcher looks for it. The files keep their times. A part
    /// that was not saved is left out, unless the recipe requires all of them.
    ///
    /// What names the account comes last. If the app is ended before that, nobody can take the half
    /// login for a complete one.
    pub fn restore_login(&self, login: &Path) -> Result<()> {
        let dump = read_dump(login)?;
        let mut copies = Copies::default();
        // Discord has the ID in a database of several files. They appear all at once.
        let database = self.id_folder().filter(|folder| !folder.exists());
        let mut database = database.map(|folder| (fsutil::unfinished_next_to(&folder), folder));
        let mut has_database = false;
        let mut id_values = Vec::new();
        for part in self.parts()? {
            let saved = part.saved_in(login);
            match &part.place {
                Place::Registry(place) if self.is_id_value(place) => id_values.push(*place),
                Place::Registry(place) => dump.restore(self.system, place)?,
                Place::Json { file, selector } => {
                    restore_value(&saved, Path::new(file), selector)?;
                }
                Place::Files(path) => match &database {
                    Some((new, folder)) if is_same(path, &folder.to_string_lossy()) => {
                        self.plan(&saved, &new.to_string_lossy(), &mut copies)?;
                        has_database = saved.is_dir();
                    }
                    _ => self.plan(&saved, path, &mut copies)?,
                },
            }
        }
        for folder in &copies.folders {
            fsutil::create_folder(folder)?;
        }
        // Two parts can have the same folder in the saved login, as in the recipe of Telegram.
        let mut seen = HashSet::new();
        copies.files.retain(|copy| seen.insert(copy.clone()));
        let names_account = |(_, to): &(PathBuf, PathBuf)| self.names_account(to);
        let (last, first): (Vec<_>, Vec<_>) = copies.files.into_iter().partition(names_account);
        for (from, to) in first.iter().chain(&last) {
            fsutil::copy_file(from, to)?;
        }
        if let Some((new, folder)) = database.take_if(|_| has_database) {
            fsutil::rename(&new, &folder)?;
        }
        let mut id_values = id_values.into_iter();
        id_values.try_for_each(|place| dump.restore(self.system, place))
    }

    fn is_id_value(&self, place: &str) -> bool {
        let place = registry_path(place).unwrap_or(place).trim();
        self.id_value()
            .is_some_and(|id| id.eq_ignore_ascii_case(place))
    }

    /// Replaces the login by a saved one, or by an empty one.
    ///
    /// The recipe of OBS Studio clears nothing, because its files are also the settings and scenes
    /// of the user. They are deleted only if the switch has just saved them.
    pub fn replace_login(&self, login: Option<&Path>) -> Result<()> {
        let keeps_files = self.recipe.path_list_to_clear.is_empty();
        let clears = !keeps_files || login.is_some() && self.has_login()?;
        self.clear_id()?;
        if keeps_files && clears {
            self.clear_patterns()?;
        } else if clears {
            self.clear()?;
        }
        login.map_or(Ok(()), |login| self.restore_login(login))
    }

    fn plan(&self, saved: &Path, live: &str, copies: &mut Copies) -> Result<()> {
        let is_pattern = fsutil::has_pattern(live);
        let live = if is_pattern {
            PathBuf::from(fsutil::pattern_folder(live))
        } else {
            PathBuf::from(live)
        };
        if is_pattern {
            copies.folders.push(live.clone());
        }
        match fs::metadata(saved) {
            Ok(found) if found.is_dir() => copies.add_folder(saved, live),
            Ok(_) if is_pattern => {
                let to = live.join(saved.file_name().unwrap_or_default());
                copies.files.push((saved.to_owned(), to));
                Ok(())
            }
            Ok(_) => {
                copies.files.push((saved.to_owned(), live));
                Ok(())
            }
            Err(error)
                if Cause::of(&error) == Cause::NotFound && !self.recipe.all_files_required =>
            {
                Ok(())
            }
            Err(error) => Err(Error::system(|| format!("look at {}", saved.display()))(
                error,
            )),
        }
    }
}

impl Copies {
    fn add_folder(&mut self, from: &Path, to: PathBuf) -> Result<()> {
        for name in fsutil::names_in(from)
            .map_err(Error::system(|| format!("look into {}", from.display())))?
        {
            let (from, to) = (from.join(&name), to.join(&name));
            if from.is_dir() {
                self.add_folder(&from, to)?;
            } else {
                self.files.push((from, to));
            }
        }
        self.folders.push(to);
        Ok(())
    }
}

/// The registry values of a saved login. Empty if it has none.
pub fn read_dump(login: &Path) -> Result<Dump> {
    let data = match fsutil::read(&login.join(REGISTRY_FILE)) {
        Err(error) if error.cause() == Some(Cause::NotFound) => return Ok(Dump::default()),
        data => data?,
    };
    if data.is_empty() {
        return Ok(Dump::default());
    }
    Dump::parse(&String::from_utf8_lossy(&data))
}

/// Puts one value into a file whose other settings stay. The file keeps its time, because it would
/// look as if the launcher had been used.
fn restore_value(saved: &Path, file: &Path, selector: &JsonSelector) -> Result<()> {
    let value = fsutil::read(saved)?;
    let value = String::from_utf8_lossy(&value);
    let (json, changed) = match fsutil::read(file) {
        Err(error) if error.cause() == Some(Cause::NotFound) => {
            ("{}".to_owned(), fsutil::changed(saved)?)
        }
        json => (
            String::from_utf8_lossy(&json?).into_owned(),
            fsutil::changed(file)?,
        ),
    };
    let json = replace_json(&json, selector.path, &value)?;
    fsutil::write_at(file, json.as_bytes(), changed)
}
