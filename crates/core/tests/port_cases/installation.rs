use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use raswitcher_core::error::Result;
use raswitcher_core::fsutil::names_in;
use raswitcher_core::os::fake::Fake;
use raswitcher_core::os::{Hive, Key, Registry, Value as Data};
use raswitcher_core::recipe::Installed;
use raswitcher_core::recipe::catalog::{Catalog, Recipe};
use raswitcher_core::recipe::registry_dump::Entry;
use serde_json::{Value, json};

use super::files::{Files, bytes};

/// All registry values of a recorded call are below this key.
const KEY: &str = r"Software\Port Flow";

/// A launcher in a test folder. In Go, `portFlow` makes the same one.
pub struct Installation {
    pub files: Files,
    pub system: Fake,
    key: String,
    recipe: Recipe,
    folder: String,
}

impl Installation {
    /// The arguments are the key, the recipe as JSON, the files, the variables and the folder of
    /// the launcher.
    pub fn read(args: &[Value]) -> Option<Self> {
        let [key, recipe, files, variables, folder, ..] = args else {
            return None;
        };
        let files = Files::new(files)?;
        let key = key.as_str()?.to_owned();
        let root = files.put_in("{root}");
        let system = Fake::new(&root);
        let variables: BTreeMap<String, String> = serde_json::from_value(variables.clone()).ok()?;
        for name in [
            "USERPROFILE",
            "AppData",
            "LocalAppData",
            "ProgramData",
            "ProgramFiles",
            "ProgramFiles(x86)",
        ] {
            let value = variables.get(name).map_or("", String::as_str);
            system.set_variable(name, files.put_in(value));
        }
        // A path of Windows has to be escaped in JSON.
        let recipe = recipe
            .as_str()?
            .replace("{root}", &root.replace('\\', r"\\"));
        let name = Value::from(key.as_str());
        let catalog = Catalog::parse(&format!(r#"{{"Platforms":{{{name}:{recipe}}}}}"#));
        let recipe = catalog.unwrap().recipe(&key).unwrap().clone();
        Some(Self {
            folder: files.put_in(folder.as_str()?),
            files,
            system,
            key,
            recipe,
        })
    }

    /// Only files, without a recipe and without folders of the system.
    pub fn with_files(files: &Value) -> Option<Self> {
        Self::read(&[
            json!("Example"),
            json!("{}"),
            files.clone(),
            json!({}),
            json!(""),
        ])
    }

    pub fn with_id_file(files: &Value, file: &str) -> Option<Self> {
        let recipe = json!({"UniqueIdMethod": "CREATE_ID_FILE", "UniqueIdFile": file});
        let recipe = json!(recipe.to_string());
        Self::read(&[
            json!("Example"),
            recipe,
            files.clone(),
            json!({}),
            json!(""),
        ])
    }

    pub fn set_recipe(&mut self, key: &str, recipe: Recipe) {
        (self.key, self.recipe) = (key.into(), recipe);
    }

    pub fn installed(&self) -> Installed<'_> {
        Installed {
            key: &self.key,
            recipe: &self.recipe,
            folder: &self.folder,
            system: &self.system,
        }
    }

    /// The text of an error of TcNo, or what an error of the system means.
    pub fn problem<T>(&self, result: &Result<T>) -> String {
        let Err(error) = result else {
            return String::new();
        };
        match error.cause() {
            Some(cause) => format!("{cause:?}"),
            None => self.files.take_out(&error.to_string()),
        }
    }

    /// All files of the test folder with their contents, and the folders.
    pub fn files_now(&self) -> Vec<String> {
        let root = self.files.put_in("{root}");
        all_files(Path::new(&root), |text| self.files.take_out(text))
    }
}

/// In Go, `portAllFiles` does the same.
pub fn all_files(root: &Path, take_out: impl Fn(&str) -> String) -> Vec<String> {
    let mut found = vec!["./".to_owned()];
    let mut folders = vec![(root.to_owned(), String::new())];
    while let Some((folder, inside)) = folders.pop() {
        for name in names_in(&folder).unwrap() {
            let path = folder.join(&name);
            let name = take_out(&format!("{inside}{}", name.to_str().unwrap())).replace('\\', "/");
            if path.is_dir() {
                found.push(format!("{name}/"));
                folders.push((path, name + "/"));
            } else {
                let content = String::from_utf8_lossy(&fs::read(&path).unwrap()).into_owned();
                found.push(format!("{name}={content}"));
            }
        }
    }
    found.sort();
    found
}

/// The step that failed, without the words of a library.
pub fn id_problem(problem: String) -> String {
    let steps = [
        "unique id regex compile",
        "read unique id: parse YAML file",
        "open leveldb",
        "read leveldb key",
    ];
    let step = steps.into_iter().find(|step| problem.starts_with(step));
    step.map_or(problem, str::to_owned)
}

/// Writes values such as `Key:Name=1:text`. In Go, `portRegistry` explains them.
pub fn fill_registry(system: &Fake, values: &Value) -> Option<()> {
    let values: Option<Vec<String>> = serde_json::from_value(values.clone()).ok()?;
    for value in values.unwrap_or_default() {
        let (place, value) = value.split_once('=')?;
        let (key, name) = place.rsplit_once(':')?;
        let (kind, data) = value.split_once(':')?;
        let value = match kind {
            "1" => Data::Text(data.into()),
            "2" => Data::ExpandText(data.into()),
            "3" => Data::Binary(bytes(data)),
            "4" => Data::Dword(data.parse().ok()?),
            _ => return None,
        };
        let key = Key::new(Hive::CurrentUser, format!(r"{KEY}\{key}"));
        system.set_value(&key, name, &value).unwrap();
    }
    Some(())
}

/// All values, but with the data as it is saved.
pub fn registry_now(system: &Fake) -> Vec<String> {
    let mut found: Vec<_> = system
        .registry()
        .iter()
        .map(|(key, name, value)| {
            let key = key.path.strip_prefix(KEY).unwrap().trim_start_matches('\\');
            let entry = Entry::new(value);
            format!("{key}:{name}={}:{}", entry.kind, entry.text)
        })
        .collect();
    found.sort();
    found
}
