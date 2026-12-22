//! Older versions of TcNo saved a Riot login in another layout, and under an ID that they made up.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use crate::error::{Error, Result};
use crate::fsutil;
use crate::recipe::select::{YamlSelector, is_yaml_select};
use crate::safe_delete::without_case;

/// The folder that has the name of a file. In it is a copy of Riot's whole folder `Data`.
const OLD_DATA: &str = "RiotClientPrivateSettings.yaml";

/// Where a file of the login is now, and where it can be in an older login. The first one counts.
const FILES: [(&str, &[&str]); 5] = [
    (
        "Data/RiotGamesPrivateSettings.yaml",
        &["RiotClientPrivateSettings.yaml/RiotGamesPrivateSettings.yaml"],
    ),
    (
        "Data/RiotClientPrivateSettings.yaml",
        &["RiotClientPrivateSettings.yaml/RiotClientPrivateSettings.yaml"],
    ),
    (
        "Data/Cookies",
        &["Cookies", "RiotClientPrivateSettings.yaml/Cookies"],
    ),
    (
        "Data/Sessions",
        &["Sessions", "RiotClientPrivateSettings.yaml/Sessions"],
    ),
    (
        "Config/RiotClientSettings.yaml",
        &["RiotClientSettings.yaml/RiotClientSettings.yaml"],
    ),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Login {
    /// It can be used as it is.
    Current,
    /// The files are fine, but this is the ID of the account.
    OtherId(String),
    /// This is the ID, and the new files are in the folder `into`.
    Converted(String),
}

/// Converts the saved login of an account with this ID. The new files go to the empty folder `into`,
/// and the saved ones stay as they are.
///
/// `known` has the accounts of TcNo's list. `unique_id_file` is the one of the recipe.
pub fn convert(
    saved: &Path,
    id: &str,
    known: &BTreeMap<String, String>,
    unique_id_file: &str,
    into: &Path,
) -> Result<Login> {
    if !is_yaml_select(unique_id_file) {
        return Ok(Login::Current);
    }
    let selector = YamlSelector::parse(unique_id_file)?;
    let is_old = saved.join(OLD_DATA).is_dir();
    let data = saved.join(if is_old { OLD_DATA } else { "Data" });
    let file = selector.file.rsplit(['\\', '/']).next().unwrap_or_default();
    let new_id = match selector.select(&data.join(file).to_string_lossy()) {
        Ok(id) => id,
        Err(_) if !data.is_dir() => return Ok(Login::Current),
        Err(error) => {
            let problem = format!("no signed-in session in the saved files: {error}");
            return Err(Error::unexpected(problem));
        }
    };
    if without_case(&new_id) == without_case(id) {
        return Ok(Login::Current);
    }
    if known.contains_key(&new_id) {
        let problem = "this Riot account is already saved under a newer entry";
        return Err(Error::unexpected(problem));
    }
    if !is_old {
        return Ok(Login::OtherId(new_id));
    }

    let mut copied = false;
    for (now, before) in FILES {
        let places = [now].into_iter().chain(before.iter().copied());
        if let Some(from) = places.map(|p| saved.join(p)).find(|from| from.exists()) {
            copy(&from, &into.join(now))?;
            copied = true;
        }
    }
    if !copied {
        return Err(Error::unexpected("no session files found"));
    }
    Ok(Login::Converted(new_id))
}

fn copy(from: &Path, to: &Path) -> Result<()> {
    if from.is_dir() {
        return fsutil::copy_folder(from, to);
    }
    if let Some(folder) = to.parent() {
        let tried = || format!("create {}", folder.display());
        fs::create_dir_all(folder).map_err(Error::system(tried))?;
    }
    fsutil::copy_file(from, to)
}
