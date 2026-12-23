//! Writes the logins of a made-up PC as TcNo saves them.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use raswitcher_core::fsutil;
use raswitcher_core::os::Registry as _;
use raswitcher_core::os::Value;
use raswitcher_core::paths::{self, windows_file_name};
use raswitcher_core::recipe::Installed;
use raswitcher_core::recipe::catalog::CATALOG;
use raswitcher_core::registry;
use serde::Deserialize;
use serde_json::json;
use tempfile::TempDir;

use crate::pc::Pc;

/// Every file and folder with its content and time.
pub type Everything = BTreeMap<PathBuf, (Option<Vec<u8>>, SystemTime)>;

pub fn everything_in(folder: &Path) -> Everything {
    let mut found = BTreeMap::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let time = path.metadata().unwrap().modified().unwrap();
            let content = path.is_file().then(|| fs::read(&path).unwrap());
            if content.is_none() {
                folders.push(path.clone());
            }
            found.insert(path, (content, time));
        }
    }
    found
}

/// A recipe of the last C# version, from its own `Platforms.json`.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct OlderRecipe {
    login_files: BTreeMap<String, String>,
    unique_id_method: String,
}

fn older_recipes() -> BTreeMap<String, OlderRecipe> {
    let text = fs::read_to_string("tests/files/tcno/csharp-recipes.json").unwrap();
    serde_json::from_str(&text).unwrap()
}

/// The folder with TcNo's data.
pub struct Tcno {
    folder: TempDir,
}

impl Tcno {
    pub fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        fs::create_dir(folder.path().join("LoginCache")).unwrap();
        Self { folder }
    }

    pub fn path(&self) -> &Path {
        self.folder.path()
    }

    pub fn data(&self) -> &str {
        self.path().to_str().unwrap()
    }

    pub fn everything(&self) -> Everything {
        everything_in(self.path())
    }

    pub fn write(&self, name: &str, text: impl AsRef<[u8]>) {
        let file = self.path().join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    /// Version 4 saves the account that is signed in to the launcher.
    pub fn save(&self, pc: &Pc, id: &str, name: &str) {
        let key = pc.sample.key;
        let launcher = format!("LoginCache/{}", windows_file_name(key, None));
        let login = self.path().join(&launcher).join(name);
        fs::create_dir_all(&login).unwrap();
        let folder = pc.launchers[0].find().unwrap().folder;
        let installed = Installed {
            key,
            recipe: CATALOG.recipe(key).unwrap(),
            folder: folder.to_str().unwrap(),
            system: &*pc.system,
        };
        if installed.has_session() {
            installed.session().unwrap().save(&login, id).unwrap();
        } else {
            installed.copy_login(&login).unwrap();
        }
        let dump = login.join("reg.json");
        if dump.is_file() {
            // Only RASwitcher has these marks.
            let text = fs::read(&dump).unwrap();
            let mut entries: serde_json::Value = serde_json::from_slice(&text).unwrap();
            for entry in entries.as_object_mut().unwrap().values_mut() {
                for mark in ["empty", "raw"] {
                    entry.as_object_mut().unwrap().remove(mark);
                }
            }
            fs::write(&dump, entries.to_string()).unwrap();
        }
        self.list(&launcher, id, name, true);
    }

    /// The C# version saves the account that is signed in to the launcher. Returns the paths of the
    /// files that it has copied, or nothing if it did not know the launcher.
    pub fn save_older(&self, pc: &Pc, id: &str, name: &str) -> Option<Vec<PathBuf>> {
        let key = pc.sample.key;
        let older_key = match key {
            "Epic Games" => return None,
            "Epic Games (Legacy)" => "Epic Games",
            key => key,
        };
        let recipes = older_recipes();
        let recipe = recipes.get(older_key)?;
        let launcher = format!("LoginCache/{}", older_key.replace(':', ""));
        let login = self.path().join(&launcher).join(name);
        fs::create_dir_all(&login).unwrap();
        let folder = pc.launchers[0].find().unwrap().folder;
        let expand = |path: &str| {
            let context = paths::Context {
                launcher_folder: folder.to_str().unwrap(),
                ..paths::Context::default()
            };
            paths::expand_with(path, &*pc.system, &context).unwrap()
        };
        let mut values = BTreeMap::new();
        let mut copied = Vec::new();
        for (live, saved) in &recipe.login_files {
            let to = saved
                .split('\\')
                .fold(login.clone(), |path, name| path.join(name));
            if let Some(place) = live.strip_prefix("REG:") {
                let place = registry::parse(place).unwrap();
                match pc.system.value(&place.key, &place.name).unwrap() {
                    Some(Value::Text(text)) => _ = values.insert(live, text),
                    Some(Value::Binary(data)) => _ = values.insert(live, hex(&data)),
                    // It only writes a line into its log.
                    _ => {}
                }
            } else if live.starts_with("JSON_SELECT_FIRST,") {
                let file = expand(live.split("::").nth(1).unwrap());
                let json: serde_json::Value =
                    serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
                let names = json["Client"]["SavedAccountNames"].as_str().unwrap();
                let first = names.split(',').next().unwrap();
                fs::write(to, format!("\"{first}\"")).unwrap();
            } else if live.contains('*') {
                let live = expand(live);
                let to = match saved.contains('*') {
                    true => to.parent().unwrap().to_owned(),
                    false => to,
                };
                for from in fsutil::find(&live).unwrap() {
                    // Only a pattern without a name takes folders too.
                    if from.is_file()
                        || live.ends_with(['/', '\\'])
                        || live.ends_with("\\*")
                        || live.ends_with("/*")
                    {
                        copy(&from, &to.join(from.file_name().unwrap()), &mut copied);
                    }
                }
            } else {
                let from = PathBuf::from(expand(live));
                if from.is_dir() {
                    copy(&from, &to, &mut copied);
                } else if from.is_file() {
                    let to = to.with_file_name(from.file_name().unwrap());
                    copy(&from, &to, &mut copied);
                }
            }
        }
        if recipe
            .login_files
            .keys()
            .any(|live| live.starts_with("REG:"))
        {
            fs::write(login.join("reg.json"), json!(values).to_string()).unwrap();
        }
        self.list(&launcher, id, name, false);
        Some(copied)
    }

    /// Whether the C# version made up the IDs of this launcher.
    pub fn made_up_ids(launcher: &str) -> bool {
        let recipes = older_recipes();
        let recipe = recipes.get(launcher);
        recipe.is_some_and(|recipe| recipe.unique_id_method == "CREATE_ID_FILE")
    }

    /// Adds an account to TcNo's list. The newest one comes first.
    pub fn list(&self, launcher: &str, id: &str, name: &str, version_4: bool) {
        let file = self.path().join(launcher).join("ids.json");
        let older = fs::read(&file).map_or(json!({}), |t| serde_json::from_slice(&t).unwrap());
        let mut names = match version_4 {
            true => older.get("ids").cloned().unwrap_or(json!({})),
            false => older,
        };
        names[id] = json!(name);
        let list = match version_4 {
            true => json!({ "ids": names, "lastused": {} }),
            false => names,
        };
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, list.to_string()).unwrap();
        let order = self.path().join(launcher).join("order.json");
        let mut ids: Vec<String> =
            fs::read(&order).map_or(vec![], |text| serde_json::from_slice(&text).unwrap());
        ids.insert(0, id.to_owned());
        fs::write(order, json!(ids).to_string()).unwrap();
    }
}

/// How the C# version writes binary data.
fn hex(data: &[u8]) -> String {
    data.iter().fold("(hex) ".to_owned(), |mut text, byte| {
        write!(text, "{byte:02X}").unwrap();
        text
    })
}

fn copy(from: &Path, to: &Path, copied: &mut Vec<PathBuf>) {
    if from.is_dir() {
        fs::create_dir_all(to).unwrap();
        for entry in fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            copy(&entry.path(), &to.join(entry.file_name()), copied);
        }
        return;
    }
    fs::create_dir_all(to.parent().unwrap()).unwrap();
    let time = from.metadata().unwrap().modified().unwrap();
    fs::write(to, fs::read(from).unwrap()).unwrap();
    let file = fs::File::options().write(true).open(to).unwrap();
    file.set_modified(time).unwrap();
    copied.push(from.to_owned());
}
