//! The recipes in `Platforms.json`, which is TcNo's file without a change.
//!
//! The names of the fields are those of the file. Paths are still text with placeholders.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use serde::{Deserialize, Deserializer};

use crate::error::{Error, Result};
use crate::os::Folders;
use crate::paths::expand;

/// All recipes of the app.
pub static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    Catalog::parse(include_str!("../../data/Platforms.json")).expect("a test reads this file")
});

/// In `PathListToClear`, this stands for all keys of `LoginFiles`.
const SAME_AS_LOGIN_FILES: &str = "SAME_AS_LOGIN_FILES";

#[derive(Debug)]
pub struct Catalog(BTreeMap<String, Recipe>);

impl Catalog {
    pub fn parse(json: &str) -> Result<Self> {
        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct File {
            platforms: Option<BTreeMap<String, Recipe>>,
        }
        let file: File = serde_json::from_str(json)
            .map_err(|error| Error::unexpected(format!("read Platforms.json: {error}")))?;
        let mut recipes = file
            .platforms
            .ok_or_else(|| Error::unexpected("missing Platforms"))?;
        for recipe in recipes.values_mut() {
            recipe.fill_in_paths_to_clear();
        }
        Ok(Self(recipes))
    }

    /// The names of all recipes in the order of the alphabet.
    pub fn names(&self) -> Vec<&str> {
        let mut names: Vec<_> = self.0.keys().map(String::as_str).collect();
        names.sort_by_key(|name| name.to_lowercase());
        names
    }

    pub fn recipe(&self, name: &str) -> Result<&Recipe> {
        self.0
            .get(name)
            .ok_or_else(|| Error::unexpected(format!("unknown platform: {name}")))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Recipe {
    /// Where the program usually is. The first one that exists counts.
    #[serde(deserialize_with = "one_or_more")]
    pub exe_location_default: Vec<String>,
    pub exe_extra_args: String,
    /// The names of Start menu entries, with `|` in between.
    pub get_path_from_shortcut_named: String,
    pub exes_to_end: Vec<String>,
    /// What an empty login lacks.
    pub path_list_to_clear: Vec<String>,
    /// Files that only Add account deletes.
    pub add_new_files_to_clear: Vec<String>,
    /// Files that a game leaves behind for the last account. They are deleted and never saved.
    pub switch_files_to_clear: Vec<String>,
    /// Each file or registry value of the login, and its name in the saved copy.
    pub login_files: BTreeMap<String, String>,
    pub all_files_required: bool,
    pub required_login_files: Vec<String>,
    pub disabled_by_default: bool,
    pub exit_before_interact: bool,
    pub exit_before_save: bool,
    /// Registry values are deleted for an empty login. Otherwise they become empty.
    pub reg_delete_on_clear: bool,
    pub unique_id_file: String,
    pub unique_id_method: String,
    pub unique_id_regex: String,
    pub extras: Extras,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Extras {
    pub config_overrides: Vec<ConfigOverride>,
    pub credential_session: Option<CredentialSession>,
    pub cache_paths: Vec<String>,
    #[serde(rename = "variables")]
    pub variables: BTreeMap<String, String>,
    pub profile_pic_path: String,
    pub profile_pic_from_file: String,
    pub profile_pic_regex: String,
    pub built_in_username_file: String,
    pub built_in_username_file_fallbacks: Vec<String>,
    #[serde(rename = "BuiltInUsernameJSONPath")]
    pub built_in_username_json_path: String,
    /// The value here has to be the ID of the account.
    #[serde(rename = "BuiltInUsernameJSONMatchPath")]
    pub built_in_username_json_match_path: String,
    pub built_in_profile_image_file: String,
    pub built_in_profile_image_file_fallbacks: Vec<String>,
    pub built_in_user_id: String,
    pub closing_method: String,
    pub force_closing_method: bool,
    /// Tells the launcher's own program to quit, such as `-shutdown` for Steam.
    pub quit_args: String,
}

/// One value that is set in a launcher's own settings.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ConfigOverride {
    pub file: String,
    /// `json` or `yaml`
    pub format: String,
    pub path: String,
    pub value: serde_json::Value,
}

/// A login that is a Windows credential together with files.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct CredentialSession {
    pub target: String,
    /// `<file>::<JSON path>`. If the value there exists, the login needs no credential.
    pub fallback_token_selector: String,
    pub snapshot_file: String,
    #[serde(rename = "JSONFiles")]
    pub json_files: Vec<String>,
}

impl Recipe {
    fn fill_in_paths_to_clear(&mut self) {
        let mut paths = Vec::new();
        for path in &self.path_list_to_clear {
            match path.trim() {
                "" => {}
                SAME_AS_LOGIN_FILES => paths.extend(self.login_files.keys().cloned()),
                path => paths.push(path.to_owned()),
            }
        }
        self.path_list_to_clear = paths;
    }

    /// The usual places of the program that this system can have.
    fn programs(&self, folders: &dyn Folders) -> impl Iterator<Item = String> {
        self.exe_location_default
            .iter()
            .filter_map(move |path| expand(path.trim(), folders))
    }

    /// The first usual place of the program, whether it is there or not.
    pub fn usual_program(&self, folders: &dyn Folders) -> Option<String> {
        self.programs(folders).next()
    }

    /// The file name of the program, such as `upc.exe`.
    pub fn program_name(&self, folders: &dyn Folders) -> Option<String> {
        let program = self.usual_program(folders)?;
        let name = Path::new(&program).file_name()?;
        Some(name.to_string_lossy().into_owned())
    }

    /// The program, if it is in one of its usual places.
    pub fn installed_program(&self, folders: &dyn Folders) -> Option<PathBuf> {
        self.programs(folders)
            .map(PathBuf::from)
            .find(|program| program.metadata().is_ok_and(|found| !found.is_dir()))
    }

    pub fn closing(&self) -> Closing {
        Closing::from_name(&self.extras.closing_method)
    }
}

/// How the programs of a launcher are ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closing {
    /// Windows' close message first. What still runs then is ended.
    Combined,
    /// Only the close message.
    Close,
    /// Ended at once.
    TaskKill,
    /// With Alt+F4.
    Electron,
}

impl Closing {
    /// Only Windows knows the other three ways.
    pub fn from_name(name: &str) -> Self {
        let ways: &[_] = if cfg!(windows) {
            &[
                ("Close", Self::Close),
                ("TaskKill", Self::TaskKill),
                ("Electron", Self::Electron),
            ]
        } else {
            &[]
        };
        ways.iter()
            .find(|(way, _)| way.eq_ignore_ascii_case(name.trim()))
            .map_or(Self::Combined, |(_, closing)| *closing)
    }
}

/// The start options in a line of a recipe.
pub fn split_args(line: &str) -> Vec<String> {
    line.split_whitespace().map(str::to_owned).collect()
}

/// The name that the user sees. It is the one of the recipe, except for these six.
pub fn shown_name(key: &str) -> &str {
    match key {
        "EA Desktop" => "EA app",
        "BattleNet" => "Battle.net",
        "Ubisoft" => "Ubisoft Connect",
        "GeForce Now" => "GeForce NOW",
        "Spotify (Windows Store)" => "Spotify",
        "WhatsApp (Microsoft Store)" => "WhatsApp",
        key => key,
    }
}

/// The name of the icon file without its extension, such as `battlenet`.
pub fn icon(key: &str) -> String {
    let name = match key {
        "Epic Games (Legacy)" => "Epic Games",
        key => shown_name(key),
    };
    name.to_lowercase()
        .replace(' ', "-")
        .replace(['.', ':'], "")
}

/// One path or a list of them, without empty ones.
fn one_or_more<'de, D: Deserializer<'de>>(json: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Paths {
        One(String),
        More(Vec<Option<String>>),
    }
    let paths = match Option::deserialize(json)? {
        None => Vec::new(),
        Some(Paths::One(path)) => vec![Some(path)],
        Some(Paths::More(paths)) => paths,
    };
    Ok(paths
        .iter()
        .flatten()
        .map(|path| path.trim())
        .filter(|path| !path.is_empty())
        .map(str::to_owned)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launcher::KEYS;

    #[test]
    fn every_launcher_except_xbox_and_the_store_has_a_recipe() {
        let mut keys = KEYS.to_vec();
        keys.retain(|key| !["Xbox", "Microsoft Store"].contains(key));
        let mut names = CATALOG.names();
        keys.sort_unstable();
        names.sort_unstable();
        assert_eq!(names, keys);
    }

    #[test]
    fn names_and_icons_are_those_of_the_design() {
        let shown = |key| (shown_name(key), icon(key));
        assert_eq!(shown("BattleNet"), ("Battle.net", "battlenet".into()));
        assert_eq!(shown("EA Desktop"), ("EA app", "ea-app".into()));
        assert_eq!(
            shown("Arena Breakout: Infinite"),
            ("Arena Breakout: Infinite", "arena-breakout-infinite".into())
        );
        assert_eq!(
            shown("Epic Games (Legacy)"),
            ("Epic Games (Legacy)", "epic-games".into())
        );
        // 30 launchers, and both Epic recipes have the same icon.
        let icons: std::collections::BTreeSet<_> = KEYS.into_iter().map(icon).collect();
        assert_eq!(icons.len(), 29);
    }

    #[test]
    fn a_folder_has_no_program_name() {
        let recipe = Recipe {
            exe_location_default: vec!["/".into()],
            ..Recipe::default()
        };
        assert_eq!(
            recipe.program_name(&crate::os::fake::Fake::new("/unused")),
            None
        );
    }

    #[test]
    fn nine_launchers_are_hidden_at_first() {
        let hidden: Vec<_> = CATALOG
            .names()
            .into_iter()
            .filter(|name| CATALOG.recipe(name).unwrap().disabled_by_default)
            .map(shown_name)
            .collect();
        assert_eq!(
            hidden,
            [
                "Discord",
                "Discord Canary",
                "Discord PTB",
                "GeForce NOW",
                "OBS Studio",
                "PS Remote Play",
                "Spotify",
                "Telegram Desktop",
                "WhatsApp",
            ]
        );
    }
}
