//! Sets a value in a launcher's own settings. Ubisoft Connect needs it, so that it really ends when
//! its window is closed.

use std::path::Path;

use super::Installed;
use super::catalog::ConfigOverride;
use super::clear::check_no_link;
use super::select::{json_value, read_text, replace_json, replace_yaml};
use super::session_paths::is_same;
use crate::error::{Cause, Error, Result};
use crate::{fsutil, safe_delete};

impl Installed<'_> {
    /// Sets all values that the recipe names. The launcher has to be closed. A file that does not
    /// exist is left to the launcher, and so is one that is not written as expected.
    ///
    /// The files keep their time, or it would look as if the launcher had been used.
    pub fn apply_overrides(&self) -> Result<()> {
        for change in &self.recipe.extras.config_overrides {
            let file = self.expand(&change.file);
            let path = Path::new(&file);
            check_no_link(path)?;
            if !self.is_login_file(&file) {
                let problem = format!("config override file is not included in LoginFiles: {file}");
                return Err(Error::unexpected(problem));
            }
            if path.exists() && !path.is_file() {
                let problem = format!(
                    "read config override file {file}: session file is not regular or exceeds its size limit"
                );
                return Err(Error::unexpected(problem));
            }
            let text = match read_text(path, "config override") {
                Err(error) if error.cause() == Some(Cause::NotFound) => continue,
                text => text?,
            };
            if let Some(changed) = patch(&text, change)?
                && changed != text
            {
                fsutil::write_at(path, changed.as_bytes(), fsutil::changed(path)?)?;
            }
        }
        Ok(())
    }

    /// Whether the file is saved with the login. Another one would keep the change for all accounts.
    fn is_login_file(&self, file: &str) -> bool {
        self.recipe.login_files.keys().any(|raw| {
            let live = self.expand(raw);
            if fsutil::has_pattern(&live) {
                let found = fsutil::find(&live).unwrap_or_default();
                return found
                    .iter()
                    .any(|found| is_same(&found.to_string_lossy(), file));
            }
            is_same(&live, file) || Path::new(&live).is_dir() && safe_delete::is_in(file, &live)
        })
    }
}

/// The file with the new value. Nothing if it has to stay as it is, because it is not written as
/// expected.
pub fn patch(text: &str, change: &ConfigOverride) -> Result<Option<String>> {
    let is_plain =
        |key: &str| !key.trim().is_empty() && !key.contains(['*', '?', '[', ']', '#', '\\']);
    if !change.path.split('.').all(is_plain) {
        return Err(Error::unexpected(
            "config path requires plain mapping keys separated by dots",
        ));
    }
    let serde_json::Value::String(value) = &change.value else {
        return Err(Error::unexpected("config override requires a text"));
    };
    match change.format.trim().to_lowercase().as_str() {
        "yaml" | "yml" => Ok(replace_yaml(text, &change.path, value)),
        "json" => {
            let is_replaceable = gjson::valid(text)
                && json_value(text, "@this").is_some_and(|all| all.kind() == gjson::Kind::Object)
                && json_value(text, &change.path).is_none_or(|old| {
                    !matches!(old.kind(), gjson::Kind::Object | gjson::Kind::Array)
                });
            if !is_replaceable {
                return Ok(None);
            }
            replace_json(text, &change.path, &change.value.to_string()).map(Some)
        }
        format => Err(Error::unexpected(format!(
            "unsupported config format {format:?}"
        ))),
    }
}
