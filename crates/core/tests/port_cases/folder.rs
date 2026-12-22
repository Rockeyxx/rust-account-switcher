use std::collections::BTreeMap;
use std::fs;
use std::path::{MAIN_SEPARATOR_STR, Path, PathBuf};

use raswitcher_core::error::Result;
use serde_json::{Value, json};
use tempfile::TempDir;

/// A new folder with the files of a recorded call. A name that ends with `/` is a folder. In Go,
/// the package `portfiles` does the same.
pub struct TestFolder(TempDir);

impl TestFolder {
    pub fn read(files: &Value) -> Option<Self> {
        let files: Option<BTreeMap<String, String>> = serde_json::from_value(files.clone()).ok()?;
        let folder = Self(tempfile::tempdir().unwrap());
        for (name, text) in files.unwrap_or_default() {
            let path = folder.path(&name);
            if name.ends_with('/') {
                fs::create_dir_all(path).unwrap();
            } else {
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, text).unwrap();
            }
        }
        Some(folder)
    }

    pub fn path(&self, name: &str) -> PathBuf {
        PathBuf::from(self.text_path(name))
    }

    pub fn text_path(&self, name: &str) -> String {
        let name = name.replace('/', MAIN_SEPARATOR_STR);
        format!("{}{MAIN_SEPARATOR_STR}{name}", self.0.path().display())
    }

    /// The path inside of the folder, with `/`.
    pub fn inside(&self, path: &Path) -> String {
        let inside = path.strip_prefix(self.0.path()).unwrap();
        inside.to_str().unwrap().replace('\\', "/")
    }

    pub fn all(&self) -> Value {
        let mut found = BTreeMap::new();
        self.collect(self.0.path(), &mut found);
        json!(found)
    }

    fn collect(&self, folder: &Path, found: &mut BTreeMap<String, String>) {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let name = self.inside(&path);
            if path.is_dir() {
                found.insert(name + "/", String::new());
                self.collect(&path, found);
            } else {
                found.insert(name, fs::read_to_string(&path).unwrap());
            }
        }
    }
}

/// The name of the cause, or nothing if it went well. The texts of the system are other ones in Wine
/// than in Windows.
pub fn cause<T>(result: &Result<T>) -> String {
    match result {
        Ok(_) => String::new(),
        Err(error) => error
            .cause()
            .map_or_else(|| error.to_string(), |cause| format!("{cause:?}")),
    }
}
