//! Finds the saved accounts of TcNo Account Switcher, version 4 or the older C# version. Nothing
//! here writes to its folder.
//!
//! `program_folder` is the folder of TcNo's program. A portable copy has its data in there.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::fsutil;
use crate::os::Folders;
use crate::paths::{clean, join};
use crate::safe_delete::without_case;

pub mod accounts;
pub mod index;
pub mod pictures;
pub mod riot;
pub mod saved;
pub mod steam;

const DATA_FOLDER: &str = "TcNo Account Switcher";
const SETTINGS: &str = "TcNo-Acc-Switcher.settings.json";

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Settings {
    user_data_path: String,
}

/// TcNo's folder with the saved accounts, if there is one.
pub fn find(program_folder: Option<&str>, folders: &dyn Folders) -> Option<String> {
    let settings: Settings = settings_file(program_folder, folders)
        .and_then(|file| fsutil::read(&file).ok())
        .and_then(|text| serde_json::from_slice(&text).ok())
        .unwrap_or_default();
    data_folder(program_folder, &settings.user_data_path, folders)
        .filter(|folder| Path::new(folder).join(index::LOGINS).is_dir())
}

/// The same in a folder that the user names. That can be the one with TcNo's program, the one with its
/// data, or `LoginCache` itself.
pub fn find_in(chosen: &Path, folders: &dyn Folders) -> Option<String> {
    let is_logins = chosen
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case(index::LOGINS));
    let above = chosen.parent().filter(|_| is_logins);
    let mut data = above.into_iter().chain([chosen]);
    data.find(|folder| folder.join(index::LOGINS).is_dir())
        .map(|folder| folder.to_str().map(str::to_owned))
        .unwrap_or_else(|| find(chosen.to_str(), folders))
}

/// The folder that the user has chosen in TcNo, the one of a portable copy, or the usual one.
pub fn data_folder(
    program_folder: Option<&str>,
    chosen: &str,
    folders: &dyn Folders,
) -> Option<String> {
    let chosen = chosen.trim();
    if !chosen.is_empty() {
        return Some(clean(chosen));
    }
    program_folder
        .map(portable_folder)
        .filter(|folder| Path::new(folder).is_dir())
        .or_else(|| usual_folder(folders))
}

/// TcNo's settings. They can also be next to the program.
pub fn settings_file(program_folder: Option<&str>, folders: &dyn Folders) -> Option<PathBuf> {
    search_folders(program_folder, folders)
        .into_iter()
        .chain(program_folder.map(str::to_owned))
        .find_map(|folder| settings_in(&folder))
}

pub fn settings_in(folder: &str) -> Option<PathBuf> {
    let file = PathBuf::from(join(folder, SETTINGS));
    file.metadata()
        .is_ok_and(|kind| !kind.is_dir())
        .then_some(file)
}

/// The two folders where TcNo keeps its data unless the user has chosen another one.
pub fn search_folders(program_folder: Option<&str>, folders: &dyn Folders) -> Vec<String> {
    program_folder
        .map(portable_folder)
        .into_iter()
        .chain(usual_folder(folders))
        .collect()
}

pub fn is_search_folder(folder: &str, program_folder: Option<&str>, folders: &dyn Folders) -> bool {
    let folder = without_case(&clean(folder.trim()));
    search_folders(program_folder, folders)
        .iter()
        .any(|known| without_case(known) == folder)
}

pub fn portable_folder(program_folder: &str) -> String {
    join(program_folder, DATA_FOLDER)
}

pub fn usual_folder(folders: &dyn Folders) -> Option<String> {
    let variable = |name| folders.variable(name).filter(|value| !value.is_empty());
    let settings = if cfg!(windows) {
        variable("AppData")?
    } else if let Some(folder) = variable("XDG_CONFIG_HOME") {
        Some(folder).filter(|folder| Path::new(folder).is_absolute())?
    } else {
        join(&variable("HOME")?, ".config")
    };
    Some(join(&settings, DATA_FOLDER))
}
