//! Where Steam is on this PC.

use std::path::{Path, PathBuf};

use crate::launcher::Found;
use crate::os::{Folder, Folders, Hive, Key, Registry, Value};
use crate::paths;
use crate::recipe::catalog::{CATALOG, Recipe};

pub fn recipe() -> &'static Recipe {
    CATALOG.recipe("Steam").expect("a test reads this file")
}

/// Where Steam keeps its settings for this user.
pub fn key() -> Key {
    Key::new(Hive::CurrentUser, r"Software\Valve\Steam")
}

/// Steam's folder and program. `chosen` is the program that the user has chosen.
///
/// A Steam that was moved can leave its old folder behind, so one with accounts comes first.
pub fn find(
    folders: &dyn Folders,
    registry: &dyn Registry,
    chosen: Option<&Path>,
) -> Option<Found> {
    let name = program_name(folders);
    let steams = candidates(folders, registry, chosen)
        .into_iter()
        .map(|folder| Found {
            program: folder.join(&name),
            folder,
        });
    let steams: Vec<_> = steams.filter(|steam| steam.program.is_file()).collect();
    let with_accounts = steams.iter().find(|s| login_users(&s.folder).is_file());
    with_accounts.or(steams.first()).cloned()
}

/// Every folder where Steam can be: the one that the user has chosen, the one that Steam names in
/// the registry, and the usual ones. They do not have to exist.
pub fn candidates(
    folders: &dyn Folders,
    registry: &dyn Registry,
    chosen: Option<&Path>,
) -> Vec<PathBuf> {
    let folder = |program: PathBuf| paths::split(&program.to_string_lossy()).0;
    let named = match registry.value(&key(), "SteamPath") {
        Ok(Some(Value::Text(path))) => folder_of(&path),
        _ => None,
    };
    let places = [
        chosen.map(Path::to_owned).map(folder),
        named,
        recipe().installed_program(folders).map(folder),
        recipe().usual_program(folders).map(|p| folder(p.into())),
        usual_on_linux(folders),
    ];
    let mut found = Vec::new();
    for place in places.into_iter().flatten() {
        let place = PathBuf::from(place);
        if place != Path::new(".") && !found.contains(&place) {
            found.push(place);
        }
    }
    found
}

/// The list of Steam's accounts.
pub fn login_users(folder: &Path) -> PathBuf {
    let config = paths::join(&folder.to_string_lossy(), "config");
    paths::join(&config, "loginusers.vdf").into()
}

pub fn program_name(folders: &dyn Folders) -> String {
    let other = if cfg!(windows) {
        "steam.exe"
    } else {
        "steam.sh"
    };
    let name = recipe().program_name(folders);
    name.unwrap_or_else(|| other.into())
}

fn usual_on_linux(folders: &dyn Folders) -> Option<String> {
    if cfg!(windows) {
        return None;
    }
    let home = folders.folder(Folder::Home)?;
    let home = home.to_str().filter(|home| !home.is_empty())?;
    Some(paths::join(home, ".local/share/Steam"))
}

/// The folder in a text that can also name the program, such as `c:/program files (x86)/steam`.
pub fn folder_of(path: &str) -> Option<String> {
    let path = path.trim();
    if path.is_empty() {
        None
    } else if path.to_lowercase().ends_with(".exe") {
        Some(paths::split(path).0)
    } else {
        Some(paths::clean(path))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::os::fake::Fake;

    /// A PC with these folders of Steam. Those with a `+` have an account list.
    fn pc(steams: &[&str]) -> (tempfile::TempDir, Fake) {
        let root = tempfile::tempdir().unwrap();
        for steam in steams {
            let folder = root.path().join(steam.trim_end_matches('+'));
            fs::create_dir_all(folder.join("config")).unwrap();
            fs::write(folder.join("steam.exe"), "").unwrap();
            if steam.ends_with('+') {
                fs::write(login_users(&folder), "").unwrap();
            }
        }
        let fake = Fake::new(root.path());
        (root, fake)
    }

    /// The found folder, below the folder of the test.
    fn found(root: &Path, fake: &Fake, chosen: Option<&str>) -> Option<String> {
        let chosen = chosen.map(|folder| root.join(folder).join("steam.exe"));
        let found = find(fake, fake, chosen.as_deref())?;
        assert_eq!(found.program, found.folder.join("steam.exe"));
        let below = found.folder.strip_prefix(root).unwrap();
        Some(below.to_str().unwrap().replace('\\', "/"))
    }

    fn steam_names(root: &Path, fake: &Fake, folder: &str) {
        let path = root.join(folder).to_str().unwrap().replace('\\', "/");
        fake.set_value(&key(), "SteamPath", &Value::Text(path))
            .unwrap();
    }

    const USUAL: &str = "Program Files (x86)/Steam";
    const USUAL_USED: &str = "Program Files (x86)/Steam+";

    #[test]
    fn steam_on_another_drive_is_found_where_it_says() {
        let (root, fake) = pc(&["games/Steam+"]);
        assert_eq!(found(root.path(), &fake, None), None);
        steam_names(root.path(), &fake, "games/Steam");
        let there = Some("games/Steam".into());
        assert_eq!(found(root.path(), &fake, None), there);
        // The user has chosen a program that is gone by now.
        assert_eq!(found(root.path(), &fake, Some("old/Steam")), there);
    }

    #[test]
    fn a_folder_with_accounts_comes_before_one_without() {
        let (root, fake) = pc(&["chosen", "named+", USUAL_USED]);
        steam_names(root.path(), &fake, "named");
        let find = |chosen| found(root.path(), &fake, chosen).unwrap();
        assert_eq!(find(Some("chosen")), "named");
        fs::write(login_users(&root.path().join("chosen")), "").unwrap();
        assert_eq!(find(Some("chosen")), "chosen");
        assert_eq!(find(None), "named");
    }

    #[test]
    fn a_steam_that_was_never_used_is_found() {
        let (root, fake) = pc(&["chosen", USUAL]);
        let find = |chosen| found(root.path(), &fake, chosen).unwrap();
        assert_eq!(find(None), USUAL);
        assert_eq!(find(Some("chosen")), "chosen");
    }

    #[test]
    fn a_folder_without_the_program_does_not_count() {
        let (root, fake) = pc(&["left behind+", USUAL]);
        fs::remove_file(root.path().join("left behind/steam.exe")).unwrap();
        steam_names(root.path(), &fake, "left behind");
        assert_eq!(found(root.path(), &fake, None).unwrap(), USUAL);
    }
}
