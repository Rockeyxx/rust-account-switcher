//! `settings.json`, and how the app keeps this file and `accounts.json`: with the last good copy,
//! and without touching what a newer version has written.

use std::collections::BTreeMap;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use time::OffsetDateTime;

use crate::error::{Cause, Error, Problem, Result};
use crate::fsutil;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Whether a notification warns before a Steam login ends. Off by default, because Windows starts
    /// the app every day for it.
    pub warn: bool,
    /// How many days before the end, from 5 to 60 in steps of 5.
    #[serde(deserialize_with = "warn_days")]
    pub warn_days: u32,
    pub renew: Renew,
    pub on_close: OnClose,
    /// Whether switches are counted.
    pub stats: bool,
    /// When the counting began or was last cleared.
    #[serde(with = "time::serde::rfc3339::option")]
    pub stats_since: Option<OffsetDateTime>,
    /// By the key of the launcher.
    pub launchers: BTreeMap<String, LauncherSettings>,
    /// The launchers that the app has already looked for on this PC.
    pub known: Vec<String>,
    /// The launcher that was open last.
    pub last_launcher: Option<String>,
    pub window: Option<WindowPlace>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub last_update_check: Option<OffsetDateTime>,
    /// The newer version that was found, so that the Update button is there again after a restart.
    pub update_version: Option<String>,
    /// The version that ran last, for the note after an update.
    pub last_version: Option<String>,
}

/// The setting Renew automatically.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Renew {
    #[default]
    Off,
    /// While you're away.
    Away,
}

/// What stays when the window is closed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OnClose {
    /// The icon next to the clock.
    #[default]
    Icon,
    Quit,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LauncherSettings {
    pub shown: bool,
    /// Chosen by the user, if the app has not found it.
    pub program: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowPlace {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            warn: false,
            warn_days: 20,
            renew: Renew::default(),
            on_close: OnClose::default(),
            stats: true,
            stats_since: None,
            launchers: BTreeMap::new(),
            known: Vec::new(),
            last_launcher: None,
            window: None,
            last_update_check: None,
            update_version: None,
            last_version: None,
        }
    }
}

fn warn_days<'de, D: Deserializer<'de>>(from: D) -> Result<u32, D::Error> {
    let days = u32::deserialize(from)?.clamp(5, 60);
    Ok((days + 2) / 5 * 5)
}

/// The version of the files that this app writes.
const VERSION: u32 = 1;

/// A JSON file of the app. Reading and changing go through this type, also from two threads.
pub struct DataFile<T> {
    path: PathBuf,
    /// The last good copy.
    last: PathBuf,
    /// A damaged file without a good copy. The app never reads it, but somebody can repair it.
    damaged: PathBuf,
    changing: Mutex<()>,
    content: PhantomData<fn() -> T>,
}

/// What a file on the disk is.
enum Found<T> {
    Nothing,
    Good { data: T, bytes: Vec<u8> },
    Damaged,
    Newer,
}

#[derive(Serialize)]
struct Written<'a, T> {
    version: u32,
    #[serde(flatten)]
    data: &'a T,
}

impl<T: Default + Serialize + DeserializeOwned> DataFile<T> {
    /// `name` is the file name without `.json`.
    pub fn new(folder: &Path, name: &str) -> Self {
        Self {
            path: folder.join(format!("{name}.json")),
            last: folder.join(format!("{name}.last.json")),
            damaged: folder.join(format!("{name}.damaged.json")),
            changing: Mutex::new(()),
            content: PhantomData,
        }
    }

    /// Reads the file, or its last good copy if it is damaged. Fails with `DataFromNewerVersion` if
    /// a newer version of the app has written it.
    pub fn read(&self) -> Result<T> {
        match look(&self.path)? {
            Found::Good { data, .. } => Ok(data),
            Found::Newer => Err(Problem::DataFromNewerVersion.into()),
            Found::Nothing | Found::Damaged => self.read_last(),
        }
    }

    /// Reads the file, changes the data and writes it, without a change of another thread in
    /// between. If this fails, the file is the same as before.
    pub fn change<R>(&self, change: impl FnOnce(&mut T) -> R) -> Result<R> {
        let _one_at_a_time = self.changing.lock().unwrap_or_else(|e| e.into_inner());
        let (mut data, old) = match look(&self.path)? {
            Found::Good { data, bytes } => (data, Some(bytes)),
            Found::Newer => return Err(Problem::DataFromNewerVersion.into()),
            Found::Nothing => (self.read_last()?, None),
            Found::Damaged => {
                if !matches!(look::<T>(&self.last)?, Found::Good { .. }) {
                    fsutil::write(&self.damaged, &fsutil::read(&self.path)?)?;
                }
                (self.read_last()?, None)
            }
        };
        let result = change(&mut data);
        let written = Written {
            version: VERSION,
            data: &data,
        };
        let new = serde_json::to_vec_pretty(&written)
            .map_err(|_| Error::unexpected("the data cannot be written as JSON"))?;
        if let Some(old) = old {
            if old == new {
                return Ok(result);
            }
            // A damaged file never gets here, so it cannot replace the good copy.
            fsutil::write(&self.last, &old)?;
        }
        fsutil::write(&self.path, &new)?;
        Ok(result)
    }

    /// Whether the file is damaged and has no good copy, so that reading gives empty data. The next
    /// change starts anew, and nobody can see this any more.
    pub fn is_lost(&self) -> Result<bool> {
        let found = [look::<T>(&self.path)?, look::<T>(&self.last)?];
        let usable = |found: &Found<T>| matches!(found, Found::Good { .. } | Found::Newer);
        let damaged = |found: &Found<T>| matches!(found, Found::Damaged);
        Ok(!found.iter().any(usable) && found.iter().any(damaged))
    }

    fn read_last(&self) -> Result<T> {
        match look(&self.last)? {
            Found::Good { data, .. } => Ok(data),
            Found::Newer => Err(Problem::DataFromNewerVersion.into()),
            Found::Nothing | Found::Damaged => Ok(T::default()),
        }
    }
}

/// An error means that the file is there but could not be read, for example because another program
/// has locked it. Such a file is not damaged.
fn look<T: DeserializeOwned>(path: &Path) -> Result<Found<T>> {
    let bytes = match fsutil::read(path) {
        Err(error) if error.cause() == Some(Cause::NotFound) => return Ok(Found::Nothing),
        bytes => bytes?,
    };
    let Ok(json) = serde_json::from_slice::<Value>(&bytes) else {
        return Ok(Found::Damaged);
    };
    match json.get("version").and_then(Value::as_u64) {
        Some(version) if version == u64::from(VERSION) => {}
        Some(version) if version > u64::from(VERSION) => return Ok(Found::Newer),
        _ => return Ok(Found::Damaged),
    }
    Ok(match serde_json::from_value(json) {
        Ok(data) => Found::Good { data, bytes },
        Err(_) => Found::Damaged,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_warning_is_from_5_to_60_days_in_steps_of_5() {
        for (written, read) in [
            (0, 5),
            (5, 5),
            (7, 5),
            (8, 10),
            (20, 20),
            (58, 60),
            (999, 60),
        ] {
            let json = format!(r#"{{"warn_days": {written}}}"#);
            let settings: Settings = serde_json::from_str(&json).unwrap();
            assert_eq!(settings.warn_days, read, "{written}");
        }
    }
}
