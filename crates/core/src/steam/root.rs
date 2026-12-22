//! Where Steam is on this PC.

use std::path::{Path, PathBuf};

use crate::os::{Folder, Folders};
use crate::paths;
use crate::recipe::catalog::{CATALOG, Recipe};

pub fn recipe() -> &'static Recipe {
    CATALOG.recipe("Steam").expect("a test reads this file")
}

/// Steam's folder with the accounts, as TcNo finds it.
pub fn find(folders: &dyn Folders, chosen: Option<&str>) -> Option<PathBuf> {
    let candidates = candidates(folders, chosen);
    candidates
        .iter()
        .find(|folder| login_users(folder).is_file())
        .or(candidates.first())
        .cloned()
}

/// Every place where Steam can be, the most likely one first.
pub fn candidates(folders: &dyn Folders, chosen: Option<&str>) -> Vec<PathBuf> {
    let recipe = recipe();
    let installed = recipe.installed_program(folders);
    let programs = [
        chosen
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .map(PathBuf::from),
        installed,
        recipe.usual_program(folders).map(PathBuf::from),
    ];
    let mut found = Vec::new();
    for program in programs.into_iter().flatten() {
        let folder = paths::split(&program.to_string_lossy()).0;
        let folder = PathBuf::from(paths::clean(&folder));
        if folder != Path::new(".") && !found.contains(&folder) {
            found.push(folder);
        }
    }
    found
}

pub fn login_users(folder: &Path) -> PathBuf {
    let config = paths::join(&folder.to_string_lossy(), "config");
    PathBuf::from(paths::clean(&paths::join(&config, "loginusers.vdf")))
}

pub fn program(folders: &dyn Folders, folder: &str) -> Option<String> {
    let folder = folder.trim();
    let name = program_name(folders);
    let expected = (!folder.is_empty()).then(|| paths::join(folder, &name));
    let there = expected.clone().filter(|path| Path::new(path).is_file());
    there
        .or_else(|| {
            let installed = recipe().installed_program(folders)?;
            Some(installed.to_string_lossy().into_owned())
        })
        .or(expected)
}

pub fn program_name(folders: &dyn Folders) -> String {
    let fallback = if cfg!(windows) {
        "steam.exe"
    } else {
        "steam.sh"
    };
    let name = recipe().program_name(folders);
    name.unwrap_or_else(|| fallback.into())
}

/// Where Steam installs itself.
pub fn usual_folder(folders: &dyn Folders) -> Option<String> {
    if cfg!(windows) {
        return Some(r"C:\Program Files (x86)\Steam".into());
    }
    let home = folders.folder(Folder::Home)?;
    let home = home.to_str().filter(|home| !home.is_empty())?;
    Some(paths::join(home, ".local/share/Steam"))
}

/// The folder in a path that can also name the program.
pub fn folder_of(path: &str) -> String {
    let path = path.trim();
    if path.is_empty() {
        return String::new();
    }
    if path.to_lowercase().ends_with(".exe") {
        paths::clean(&paths::split(path).0)
    } else {
        paths::clean(path)
    }
}
