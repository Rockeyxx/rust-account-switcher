//! Finds the launchers on this PC: at the place that the user has chosen, at the usual places, or
//! through a shortcut in the Start menu or on the desktop.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::catalog::{CATALOG, Recipe};
use crate::launcher::Found;
use crate::os::{Folders, System};
use crate::settings::Settings;
use crate::{fsutil, lnk, paths};

const NEW_EPIC: &str = "Epic Games";
const OLD_EPIC: &str = "Epic Games (Legacy)";

/// Apps of the Microsoft Store are opened with `shell:AppsFolder\<family>!<app>`.
const STORE_APP: &str = r"shell:AppsFolder\";

const START_MENU: &str = "Microsoft/Windows/Start Menu/Programs";

/// The launcher's program and its folder. `chosen` is the program that the user has named.
///
/// An app of the Microsoft Store has no program that could be started, so there both are the folder
/// of its package.
pub fn find(
    system: &dyn System,
    key: &str,
    recipe: &Recipe,
    chosen: Option<&Path>,
) -> Option<Found> {
    if let Some(family) = package(recipe) {
        let folder = system.package_folder(family)?;
        return Some(Found {
            program: folder.clone(),
            folder,
        });
    }
    let is_program = |file: &Path| file.metadata().is_ok_and(|found| !found.is_dir());
    let program = chosen
        .filter(|program| is_program(program))
        .map(Path::to_owned)
        .or_else(|| recipe.installed_program(system))
        .or_else(|| in_shortcuts(system, key, recipe))?;
    let folder = program.parent()?.to_owned();
    Some(Found { program, folder })
}

/// Every launcher with a recipe that is on this PC. `chosen` are the programs that the user has named.
pub fn all(
    system: &dyn System,
    chosen: &BTreeMap<String, PathBuf>,
) -> impl Iterator<Item = (&'static str, &'static Recipe, Found)> {
    CATALOG.names().into_iter().filter_map(move |key| {
        let recipe = CATALOG.recipe(key).ok()?;
        let found = find(system, key, recipe, chosen.get(key).map(PathBuf::as_path))?;
        Some((key, recipe, found))
    })
}

/// The family name of the Store package that the recipe opens.
pub fn package(recipe: &Recipe) -> Option<&str> {
    let app = recipe.exe_extra_args.trim().strip_prefix(STORE_APP)?;
    app.split('!').next()
}

/// The recipe names several shortcuts, such as those of the games of Riot. The launcher's program
/// has to be in the same folder as what the shortcut starts.
fn in_shortcuts(folders: &dyn Folders, key: &str, recipe: &Recipe) -> Option<PathBuf> {
    let name = recipe.program_name(folders)?;
    let titles = &recipe.get_path_from_shortcut_named;
    programs_of_shortcuts(folders, titles, &name).find(|program| belongs_to(key, program))
}

/// The programs with this name that are in the same folder as what a shortcut starts. The titles
/// have a `|` between them.
pub fn programs_of_shortcuts(
    folders: &dyn Folders,
    titles: &str,
    name: &str,
) -> impl Iterator<Item = PathBuf> {
    titles
        .split('|')
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .flat_map(move |title| shortcuts(folders, title))
        .filter_map(move |file| {
            let target = lnk::read(&file).ok()?.target;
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

/// The shortcuts with this name: the user's Start menu, the one of all users, the desktop. Only
/// Windows has such files.
pub fn shortcuts(folders: &dyn Folders, title: &str) -> Vec<PathBuf> {
    let name = format!("{title}.lnk");
    let mut found = Vec::new();
    if !cfg!(windows) {
        return found;
    }
    for place in ["%AppData%", "%ProgramData%"] {
        if let Some(menu) = paths::expand(&format!("{place}/{START_MENU}"), folders) {
            add_shortcuts(Path::new(&menu), &name, true, &mut found);
        }
    }
    let home = paths::home(folders);
    if !home.is_empty() {
        for desktop in ["Desktop", "OneDrive/Desktop"] {
            add_shortcuts(&Path::new(&home).join(desktop), &name, false, &mut found);
        }
    }
    found
}

fn add_shortcuts(folder: &Path, wanted: &str, deep: bool, found: &mut Vec<PathBuf>) {
    // A folder that cannot be read has nothing for the user either.
    for name in fsutil::names_in(folder).unwrap_or_default() {
        let path = folder.join(&name);
        let Ok(kind) = path.symlink_metadata() else {
            continue;
        };
        if kind.is_dir() {
            if deep {
                add_shortcuts(&path, wanted, deep, found);
            }
        } else if name.to_string_lossy().to_lowercase() == wanted.to_lowercase() {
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
