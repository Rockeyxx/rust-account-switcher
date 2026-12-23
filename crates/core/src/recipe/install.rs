//! Finds the launchers on this PC: at the place that the user has chosen, at the usual places, or
//! through a shortcut in the Start menu or on the desktop.

use std::collections::BTreeMap;
use std::fs::DirEntry;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use super::catalog::{CATALOG, Recipe};
use crate::launcher::{Found, KEYS};
use crate::os::{Folders, System};
use crate::settings::Settings;
use crate::{lnk, paths};

const NEW_EPIC: &str = "Epic Games";
const OLD_EPIC: &str = "Epic Games (Legacy)";

/// Apps of the Microsoft Store are opened with `shell:AppsFolder\<family>!<app>`.
const STORE_APP: &str = r"shell:AppsFolder\";

const START_MENU: &str = "Microsoft/Windows/Start Menu/Programs";

/// The search for launchers. All launchers of a job or of the window share one, because most of them
/// are not on the PC, and each of those is looked for in all shortcuts.
#[derive(Debug, Default)]
pub struct Search {
    /// The programs that the user has named, by the key of the launcher.
    chosen: BTreeMap<String, PathBuf>,
    /// Listed when a launcher needs them for the first time.
    shortcuts: OnceLock<Vec<PathBuf>>,
}

impl Search {
    pub fn new(chosen: BTreeMap<String, PathBuf>) -> Self {
        Self {
            chosen,
            shortcuts: OnceLock::new(),
        }
    }

    /// The launcher's program and its folder.
    ///
    /// An app of the Microsoft Store has no program that could be started, so there both are the
    /// folder of its package.
    pub fn find(&self, system: &dyn System, key: &str, recipe: &Recipe) -> Option<Found> {
        if let Some(family) = package(recipe) {
            let folder = system.package_folder(family)?;
            return Some(Found {
                program: folder.clone(),
                folder,
            });
        }
        let is_program = |file: &Path| file.metadata().is_ok_and(|found| !found.is_dir());
        let program = self
            .chosen
            .get(key)
            .filter(|program| is_program(program))
            .cloned()
            .or_else(|| recipe.installed_program(system))
            .or_else(|| self.in_shortcuts(system, key, recipe))?;
        let folder = program.parent()?.to_owned();
        Some(Found { program, folder })
    }

    /// Every launcher with a recipe that is on this PC.
    pub fn all(
        &self,
        system: &dyn System,
    ) -> impl Iterator<Item = (&'static str, &'static Recipe, Found)> {
        CATALOG.names().into_iter().filter_map(move |key| {
            let recipe = CATALOG.recipe(key).ok()?;
            Some((key, recipe, self.find(system, key, recipe)?))
        })
    }

    /// The recipe names several shortcuts, such as those of the games of Riot. The launcher's program
    /// has to be in the same folder as what the shortcut starts.
    fn in_shortcuts(&self, folders: &dyn Folders, key: &str, recipe: &Recipe) -> Option<PathBuf> {
        let name = recipe.program_name(folders)?;
        let titles = &recipe.get_path_from_shortcut_named;
        let shortcuts = self.shortcuts.get_or_init(|| all_shortcuts(folders));
        programs_of_shortcuts(shortcuts, titles, &name).find(|program| belongs_to(key, program))
    }
}

/// The family name of the Store package that the recipe opens.
pub fn package(recipe: &Recipe) -> Option<&str> {
    let app = recipe.exe_extra_args.trim().strip_prefix(STORE_APP)?;
    app.split('!').next()
}

/// The programs with this name that are in the same folder as what a shortcut starts. The titles
/// have a `|` between them.
pub fn programs_of_shortcuts(
    shortcuts: &[PathBuf],
    titles: &str,
    name: &str,
) -> impl Iterator<Item = PathBuf> {
    titles
        .split('|')
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .flat_map(move |title| with_title(shortcuts, title))
        .filter_map(move |file| {
            let target = lnk::read(file).ok()?.target;
            let (folder, _) = paths::split(target.trim());
            let program = PathBuf::from(paths::join(&folder, name));
            program.is_file().then_some(program)
        })
}

/// Both versions of the Epic Games Launcher have the same name, also in the Start menu. Only the
/// older one has its program in such a folder.
fn belongs_to(key: &str, program: &Path) -> bool {
    let names: Vec<_> = program
        .iter()
        .map(|name| name.to_string_lossy().to_lowercase())
        .collect();
    let is_old = names
        .windows(2)
        .any(|names| names == ["portal", "binaries"]);
    match key {
        NEW_EPIC => !is_old,
        OLD_EPIC => is_old,
        _ => true,
    }
}

/// The shortcuts with this name.
pub fn with_title<'a>(
    shortcuts: &'a [PathBuf],
    title: &str,
) -> impl Iterator<Item = &'a PathBuf> + use<'a> {
    let wanted = format!("{title}.lnk").to_lowercase();
    let name = |file: &Path| {
        file.file_name()
            .map(|name| name.to_string_lossy().to_lowercase())
    };
    let is_wanted = move |file: &&PathBuf| name(file).as_ref() == Some(&wanted);
    shortcuts.iter().filter(is_wanted)
}

/// All shortcuts: the user's Start menu, the one of all users, the desktop. Only Windows has such
/// files.
pub fn all_shortcuts(folders: &dyn Folders) -> Vec<PathBuf> {
    let mut found = Vec::new();
    if !cfg!(windows) {
        return found;
    }
    for place in ["%AppData%", "%ProgramData%"] {
        if let Some(menu) = paths::expand(&format!("{place}/{START_MENU}"), folders) {
            add_shortcuts(Path::new(&menu), true, &mut found);
        }
    }
    let home = paths::home(folders);
    if !home.is_empty() {
        for desktop in ["Desktop", "OneDrive/Desktop"] {
            add_shortcuts(&Path::new(&home).join(desktop), false, &mut found);
        }
    }
    found
}

fn add_shortcuts(folder: &Path, deep: bool, found: &mut Vec<PathBuf>) {
    // A folder that cannot be read has nothing for the user either.
    let entries = folder
        .read_dir()
        .and_then(Iterator::collect::<io::Result<_>>);
    let mut entries: Vec<DirEntry> = entries.unwrap_or_default();
    entries.sort_by_key(DirEntry::file_name);
    for entry in entries {
        // Windows names the kind together with the name, so no file is opened for it.
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_dir() {
            if deep {
                add_shortcuts(&path, deep, found);
            }
        } else if path
            .extension()
            .is_some_and(|end| end.eq_ignore_ascii_case("lnk"))
        {
            found.push(path);
        }
    }
}

/// Decides which launchers the app shows. At the first start it shows all that `is_installed`
/// finds, or Steam if there is none. Later it looks only for the ones that an update has added.
///
/// The recipes of 9 launchers say that they are never shown by themselves.
pub fn show_new(settings: &mut Settings, keys: &[&str], is_installed: impl Fn(&str) -> bool) {
    let is_first_start = settings.known.is_empty();
    for &key in keys {
        if settings.known.iter().any(|known| known == key) {
            continue;
        }
        let is_optional = CATALOG
            .recipe(key)
            .is_ok_and(|recipe| recipe.disabled_by_default);
        if !is_optional && is_installed(key) {
            settings.launchers.entry(key.into()).or_default().shown = true;
        }
        settings.known.push(key.into());
    }
    let shows_nothing = !settings.launchers.values().any(|launcher| launcher.shown);
    if is_first_start && shows_nothing {
        settings.launchers.entry("Steam".into()).or_default().shown = true;
    }
}

/// The launcher that has taken the place of this one. Meta gave its program Oculus a new name, and
/// both keep the login in the same folder, so a switch in one changes the other as well.
pub fn successor(key: &str) -> Option<&'static str> {
    (key == "Oculus").then_some("Meta Horizon Link")
}

/// Whether the window shows this launcher. One with a [`successor`] on this PC is not shown, and the
/// successor takes its place until the user turns it off.
pub fn is_shown(settings: &Settings, key: &str, is_installed: impl Fn(&str) -> bool) -> bool {
    let is_on = |key: &str| settings.launchers.get(key).map(|launcher| launcher.shown);
    if successor(key).is_some_and(&is_installed) {
        return false;
    }
    is_on(key).unwrap_or_else(|| {
        let mut replaced = KEYS.into_iter().filter(|old| successor(old) == Some(key));
        is_installed(key) && replaced.any(|old| is_on(old) == Some(true))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_new_program_of_meta_takes_the_place_of_oculus() {
        const OLD: &str = "Oculus";
        const NEW: &str = "Meta Horizon Link";
        let shown = |on: &[(&str, bool)], installed: &[&str]| {
            let mut settings = Settings::default();
            for (key, shown) in on {
                let launcher = settings.launchers.entry((*key).into()).or_default();
                launcher.shown = *shown;
            }
            [OLD, NEW].map(|key| is_shown(&settings, key, |key| installed.contains(&key)))
        };
        let both = [(OLD, true), (NEW, true)];
        assert_eq!(shown(&both, &[OLD, NEW]), [false, true]);
        assert_eq!(shown(&both, &[OLD]), [true, true]);
        // Accounts of a program that is gone stay in the window, as for every launcher.
        assert_eq!(shown(&[(OLD, true)], &[]), [true, false]);
        // An update has brought the new program.
        assert_eq!(shown(&[(OLD, true)], &[OLD, NEW]), [false, true]);
        assert_eq!(shown(&[(OLD, true)], &[NEW]), [false, true]);
        // The user does not want to see it.
        assert_eq!(shown(&[(OLD, false)], &[NEW]), [false, false]);
        assert_eq!(shown(&[(OLD, true), (NEW, false)], &[NEW]), [false, false]);
        assert_eq!(shown(&[], &[OLD, NEW]), [false, false]);
    }
}
