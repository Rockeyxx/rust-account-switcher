//! Reads the values that a recipe names: IDs, names and addresses of pictures.
//!
//! A value is a path, a web address, or a word that says where it is read from:
//!
//! | Text | Where it is |
//! | --- | --- |
//! | `JSON_SELECT::<file>::<path>` | JSON file |
//! | `YAML_SELECT::<file>::<path>` | YAML file |
//! | `leveldb:<folder>:<key>:<JSON path>` | LevelDB |
//! | `SQLITE:<file>\|<query>` | SQLite |
//! | `LATEST_MODIFIED_FILE:<pattern>` | The path of the newest file |
//!
//! Placeholders such as `%AppData%` and the recipe's own variables are filled in first, and the
//! transforms behind the text are done last.

use std::collections::BTreeMap;
use std::path::{MAIN_SEPARATOR_STR, Path};
use std::sync::LazyLock;

use regex::Regex;

use super::catalog::Recipe;
use super::leveldb::{self, Database, Reference};
use super::riot::is_riot_call;
use super::select::{
    JSON_SELECT, JsonSelector, YamlSelector, has_action, is_yaml_select, newest_file, read_text,
};
use super::sqlite;
use super::transforms::apply;
use crate::error::{Error, Result};
use crate::fsutil;
use crate::os::Folders;
use crate::paths::{self, Context};

pub const NEWEST_FILE: &str = "LATEST_MODIFIED_FILE:";
pub const SQLITE: &str = "SQLITE:";

/// The variables of a recipe by their names in small letters. One that could not be read is empty.
pub type Variables = BTreeMap<String, String>;

pub struct Reader<'a> {
    pub recipe: &'a Recipe,
    pub folders: &'a dyn Folders,
    pub context: Context<'a>,
    /// The folder of a saved account. The values are read from the launcher's own files without it.
    pub saved: Option<&'a str>,
}

impl Reader<'_> {
    /// The recipe's own variables.
    pub fn variables(&self) -> Variables {
        let mut variables = Variables::new();
        for (name, text) in &self.recipe.extras.variables {
            let (name, text) = (name.trim().to_lowercase(), text.trim());
            if name.is_empty() || text.is_empty() {
                continue;
            }
            let value = if leveldb::is_reference(text) {
                self.leveldb_value(text)
            } else if is_selector(text) {
                self.value(text, &variables)
            } else {
                Ok(self.filled_in(&fill_in(&self.expand(text), &variables)))
            };
            variables.insert(name, value.unwrap_or_default());
        }
        variables
    }

    /// Adds the ID that `BuiltInUserId` names, for the placeholders `%builtinuserid%` and
    /// `%BuiltInUserId%`.
    pub fn add_user_id(&self, launcher: &str, variables: &mut Variables) {
        let user_id = self.user_id(launcher, variables).unwrap_or_default();
        if !user_id.is_empty() {
            variables.insert("builtinuserid".into(), user_id.clone());
            variables.insert("BuiltInUserId".into(), user_id);
        }
    }

    /// The value of `BuiltInUserId`. For Battle.net this is the ID in the log file that the recipe
    /// names, or the path of that file if there is none in it.
    pub fn user_id(&self, launcher: &str, variables: &Variables) -> Result<String> {
        let value = self.value(&self.recipe.extras.built_in_user_id, variables)?;
        if launcher.trim().eq_ignore_ascii_case("BattleNet")
            && let Ok(log) = std::fs::read(&value)
            && let Some(id) = battle_net_id(&String::from_utf8_lossy(&log))
        {
            return Ok(id.to_owned());
        }
        Ok(value)
    }

    /// Reads one value. Empty if the recipe names none, or if the file has none.
    pub fn value(&self, text: &str, variables: &Variables) -> Result<String> {
        let text = fill_in(text.trim(), variables);
        let text = text.trim();
        if text.is_empty() {
            return Ok(String::new());
        }
        if has_action(text, JSON_SELECT) {
            let selector = JsonSelector::parse(text)?;
            let file = self.place(selector.file)?;
            let value = selector.select(&read_text(Path::new(&file), "JSON")?)?;
            return Ok(self.filled_in(&value));
        }
        if is_yaml_select(text) {
            let selector = YamlSelector::parse(text)?;
            return selector.select(&self.place(selector.file)?);
        }
        if is_riot_call(text) {
            return Err(Error::unexpected("only the running Riot Client knows this"));
        }
        if let Some(pattern) = after(text, NEWEST_FILE) {
            return self.newest_file(pattern);
        }
        if leveldb::is_reference(text) {
            return Ok(self.filled_in(&self.leveldb_value(text)?));
        }
        if let Some(query) = after(text, SQLITE) {
            return Ok(self.filled_in(&self.sqlite_value(query)?));
        }
        Ok(self.filled_in(&self.expand(text)))
    }

    fn filled_in(&self, value: &str) -> String {
        apply(value.trim()).trim().to_owned()
    }

    /// The path of the newest file that fits the pattern, or nothing.
    pub fn newest_file(&self, pattern: &str) -> Result<String> {
        if pattern.trim().is_empty() {
            return Err(Error::unexpected("empty latest modified file pattern"));
        }
        let newest = newest_file(&self.expand(pattern))?.unwrap_or_default();
        Ok(newest.to_string_lossy().trim().to_owned())
    }

    /// Reads `<file>|<query>`.
    pub fn sqlite_value(&self, text: &str) -> Result<String> {
        let parts = text.split_once('|');
        let (database, query) = parts
            .filter(|(database, query)| !database.trim().is_empty() && !query.is_empty())
            .ok_or_else(|| Error::unexpected("bad SQLITE format"))?;
        Ok(sqlite::read(&self.expand(database), query)?.trim().into())
    }

    fn leveldb_value(&self, text: &str) -> Result<String> {
        let reference = Reference::parse(text)?;
        let folder = self.place(reference.folder)?;
        // The names in the saved account are written as Windows writes them.
        Database::open(&self.expand(&folder))?.value(reference.key, reference.json_path)
    }

    /// Fills in the placeholders of a path. Empty if this system has no such folder.
    pub fn expand(&self, text: &str) -> String {
        paths::expand_with(text, self.folders, &self.context).unwrap_or_default()
    }

    /// Where a file or folder of the launcher is, or its copy in the saved account.
    fn place(&self, text: &str) -> Result<String> {
        let path = self.expand(text);
        match self.saved {
            None => Ok(path),
            Some(account) => self.saved_place(&path, account).ok_or_else(|| {
                Error::unexpected(format!("the saved account has no copy of {text:?}"))
            }),
        }
    }

    /// Where the saved account has its copy of a path. Nothing if the path is not in `LoginFiles`.
    pub fn saved_place(&self, path: &str, account: &str) -> Option<String> {
        let path = path.trim();
        if path.is_empty() || account.trim().is_empty() {
            return None;
        }
        let places = self.recipe.login_files.iter().filter_map(|(live, saved)| {
            let folder = part_before_pattern(&self.expand(live));
            let (start, rest) = path.split_at_checked(folder.len())?;
            let fits = !folder.is_empty() && start.to_lowercase() == folder.to_lowercase();
            fits.then_some((folder.len(), saved, rest))
        });
        // The most exact one, if several contain the path.
        let (_, saved, rest) = places.max_by_key(|(length, ..)| *length)?;
        // `save.rs` separates the folders of this name in the same way on both systems.
        let saved = paths::join(account, &to_system(&saved.replace('\\', "/")));
        Some(paths::join(&saved, &to_system(rest)))
    }
}

fn to_system(path: &str) -> String {
    path.replace('/', MAIN_SEPARATOR_STR)
}

/// Puts the values in the place of `%name%`.
pub fn fill_in(text: &str, variables: &Variables) -> String {
    let named = variables.iter().filter(|(name, _)| !name.trim().is_empty());
    named.fold(text.to_owned(), |text, (name, value)| {
        text.replace(&format!("%{name}%"), value)
    })
}

/// Whether a variable is read from somewhere. Other ones are paths and addresses.
pub fn is_selector(text: &str) -> bool {
    is_yaml_select(text) || is_riot_call(text)
}

/// The rest of a text that begins with this word, in small or capital letters.
pub fn after<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let (start, rest) = text.split_at_checked(word.len())?;
    start.eq_ignore_ascii_case(word).then(|| rest.trim())
}

/// The part of a path in front of a pattern, up to a separator.
pub fn part_before_pattern(path: &str) -> String {
    let path = path.trim();
    let Some(at) = path.find(fsutil::WILDCARDS) else {
        return path.to_owned();
    };
    let before = &path[..at];
    if before.ends_with(['/', '\\']) {
        before.to_owned()
    } else {
        paths::clean(&paths::split(before).0)
    }
}

/// The ID in the last database that Battle.net's log names.
pub fn battle_net_id(log: &str) -> Option<&str> {
    static OPENED: LazyLock<Regex> = LazyLock::new(|| {
        let database = r"[\\/]Battle\.net[\\/]Account[\\/]([0-9]+)[\\/]account\.db";
        Regex::new(&format!(r"(?i)Opened database at:\s+.*{database}")).expect("this is correct")
    });
    let last = OPENED.captures_iter(log).last()?;
    Some(last.get(1)?.as_str())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::os::fake::Fake;

    fn put(folder: &Path, name: &str, text: &str) {
        let file = folder.join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    fn copy_database(name: &str, folder: &Path) {
        let from: std::path::PathBuf = ["tests", "files", "discord", name].iter().collect();
        fs::create_dir_all(folder).unwrap();
        for file in fs::read_dir(from).unwrap() {
            let file = file.unwrap();
            fs::copy(file.path(), folder.join(file.file_name())).unwrap();
        }
    }

    /// Reads values for the account in `saved`. The launcher's own files are in `live`.
    fn read_saved(root: &Path, login_files: &[(&str, &str)], value: &str) -> Result<String> {
        let in_root = |text: &str| text.replace("{root}", root.to_str().unwrap());
        let login_files = login_files
            .iter()
            .map(|(live, saved)| (in_root(live), (*saved).to_owned()));
        let recipe = Recipe {
            login_files: login_files.collect(),
            ..Recipe::default()
        };
        let (system, account) = (Fake::new(root), in_root("{root}/saved"));
        let mut reader = Reader {
            recipe: &recipe,
            folders: &system,
            context: Context::default(),
            saved: None,
        };
        let value = in_root(value);
        // The value is there, but it can belong to another account.
        assert!(!reader.value(&value, &Variables::new())?.is_empty());
        reader.saved = Some(&account);
        reader.value(&value, &Variables::new())
    }

    #[test]
    fn a_value_of_the_open_account_is_never_taken_for_a_saved_one() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        copy_database("leveldb", &root.join("live/db"));
        put(root, "live/a.json", r#"{"a":"open"}"#);
        put(root, "live/a.yaml", "a: open\n");
        let values = [
            "leveldb:{root}/live/db:MultiAccountStore:_state.users.0.username",
            "JSON_SELECT::{root}/live/a.json::a",
            "YAML_SELECT::{root}/live/a.yaml::a",
        ];
        for value in values {
            // Neither if the recipe does not save the file, nor if the copy is missing.
            for login_files in [[("{root}/other", "x")], [("{root}/live/", "all")]] {
                let read = read_saved(root, &login_files, value);
                assert!(read.is_err(), "{value}: {read:?}");
            }
        }
    }

    #[test]
    fn the_most_exact_entry_says_where_the_copy_is() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        let files = [
            ("live/a.json", "open"),
            ("live2/a.json", "open"),
            ("saved/all/a.json", "all"),
            ("saved/all/2/a.json", "wrong"),
            ("saved/exact/a.json", "exact"),
        ];
        for (name, value) in files {
            put(root, name, &format!(r#"{{"a":"{value}"}}"#));
        }
        // The first text begins like the path of the second one.
        let login_files = [("{root}/live/", "all"), ("{root}/live2/*.json", "exact/")];
        let read = |value| read_saved(root, &login_files, value).unwrap();
        assert_eq!(read("JSON_SELECT::{root}/live/a.json::a"), "all");
        assert_eq!(read("JSON_SELECT::{root}/live2/a.json::a"), "exact");
    }

    #[test]
    fn capital_letters_do_not_matter_for_a_saved_place() {
        let recipe = Recipe {
            login_files: [("/Games/Ünï/".to_owned(), "all".to_owned())].into(),
            ..Recipe::default()
        };
        let system = Fake::new("/x");
        let reader = Reader {
            recipe: &recipe,
            folders: &system,
            context: Context::default(),
            saved: None,
        };
        let place = reader.saved_place(&reader.expand("/games/ÜNÏ/b/a.json"), "/saved");
        assert_eq!(
            place,
            Some(paths::join("/saved", &to_system("all/b/a.json")))
        );
        assert_eq!(
            reader.saved_place(&reader.expand("/games/日本"), "/saved"),
            None
        );
    }

    #[test]
    fn square_brackets_belong_to_the_folder() {
        assert_eq!(
            part_before_pattern("/[Games]/x/data_*"),
            "/[Games]/x".replace('/', MAIN_SEPARATOR_STR)
        );
        assert_eq!(part_before_pattern("/[Games]/x"), "/[Games]/x");
    }
}
