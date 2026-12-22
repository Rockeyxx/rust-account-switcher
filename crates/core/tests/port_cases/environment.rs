use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use raswitcher_core::error::Result;
use raswitcher_core::os::{Folder, Folders};
use serde_json::Value;

/// Exactly the variables that a recorded call had, and no folders besides those. In Go,
/// `PortEnvironment` sets them.
///
/// `os::fake::Fake` cannot be used for this, because it knows a value for each common variable.
pub struct Environment(BTreeMap<String, String>);

impl Environment {
    pub fn read(variables: &Value) -> Option<Self> {
        // `null` is an empty map in Go.
        let variables: Option<_> = serde_json::from_value(variables.clone()).ok()?;
        Some(Self(variables.unwrap_or_default()))
    }
}

impl Folders for Environment {
    fn folder(&self, folder: Folder) -> Option<PathBuf> {
        match folder {
            Folder::Home if cfg!(target_os = "linux") => self.0.get("HOME").map(PathBuf::from),
            _ => None,
        }
    }

    fn variable(&self, name: &str) -> Option<String> {
        self.0.get(name).cloned()
    }

    fn free_space(&self, _path: &Path) -> Result<u64> {
        unimplemented!("no recording depends on the free space")
    }
}
