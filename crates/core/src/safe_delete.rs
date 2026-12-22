//! Decides which paths of a recipe may be deleted.

use std::fs;
use std::path::PathBuf;

use crate::error::{Error, Result};
use crate::fsutil;
use crate::os::Folders;
use crate::paths::{self, Context, folder_placeholders};

/// Fills in the placeholders of a path that a recipe wants to delete. The result can still have a
/// pattern, see [`matches`]. Nothing if the text is empty.
///
/// Fails if the path is a drive, the folder of a placeholder itself or everything in it, or if a
/// placeholder was not filled in.
pub fn resolve(raw: &str, folders: &dyn Folders, context: &Context<'_>) -> Result<Option<String>> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(None);
    }
    let path = paths::expand_with(raw, folders, context).unwrap_or_default();
    if has_placeholder(&path) {
        return Err(unsafe_path("has unresolved placeholder", raw));
    }
    let path = paths::clean(path.trim());
    if path == "." || is_root(&path) {
        return Err(unsafe_path("resolves to root", raw));
    }
    let fixed = fixed_part(&path);
    for base in placeholder_folders(raw, folders, context)? {
        if same_path(fixed, &base) {
            return Err(unsafe_path("resolves to placeholder base", raw));
        }
    }
    Ok(Some(path))
}

/// The files and folders that a path from [`resolve`] stands for. A path without a pattern is
/// returned even if it does not exist.
pub fn matches(path: &str) -> Vec<PathBuf> {
    let path = path.trim();
    if path.is_empty() {
        return Vec::new();
    }
    if !has_pattern(path) {
        return vec![paths::clean(path).into()];
    }
    fsutil::find(path).unwrap_or_default()
}

/// Fails if this is a drive or no path at all. The last check before something is deleted.
pub fn check(path: &str) -> Result<()> {
    let path = paths::clean(path.trim());
    if path == "." || is_root(&path) {
        return Err(Error::unexpected("unsafe delete target resolves to root"));
    }
    Ok(())
}

/// The folders of the placeholders that the text names. Fails if one of them does not exist.
pub fn placeholder_folders(
    raw: &str,
    folders: &dyn Folders,
    context: &Context<'_>,
) -> Result<Vec<String>> {
    let launcher = ("%Platform_Folder%", context.launcher_folder.to_owned());
    let mut found = Vec::new();
    for (name, folder) in folder_placeholders(folders).into_iter().chain([launcher]) {
        if !raw.contains(name) {
            continue;
        }
        let folder = paths::clean(folder.trim());
        // Without %AppData%, the Start menu below it is a path without a beginning.
        let is_start_menu = name.starts_with("%StartMenu")
            && !folder.starts_with(paths::is_separator)
            && paths::volume_len(&folder) == 0;
        if folder == "." || is_root(&folder) || is_start_menu {
            let problem = format!("unsafe cache placeholder has invalid base: {name}");
            return Err(Error::unexpected(problem));
        }
        match fs::metadata(&folder) {
            Ok(kind) if kind.is_dir() => found.push(folder),
            Ok(_) => {
                let problem = format!("cache placeholder base is not a folder: {name}");
                return Err(Error::unexpected(problem));
            }
            Err(_) => {
                let problem = format!("cache placeholder base not found: {name}");
                return Err(Error::unexpected(problem));
            }
        }
    }
    Ok(found)
}

fn unsafe_path(why: &str, raw: &str) -> Error {
    Error::unexpected(format!("unsafe cache path {why}: {raw}"))
}

/// Paths to delete have no `[a-z]`, unlike other patterns.
pub fn has_pattern(path: &str) -> bool {
    path.contains(['*', '?'])
}

/// Whether there can be a placeholder that was not filled in. A single `%` is fine.
pub fn has_placeholder(path: &str) -> bool {
    path.matches('%').nth(1).is_some()
}

/// The folder in front of a pattern, or the whole path without one.
pub fn fixed_part(path: &str) -> &str {
    let Some(pattern) = path.find(['*', '?']) else {
        return path;
    };
    match path[..pattern].rfind(['\\', '/']) {
        Some(separator) => &path[..=separator],
        None => ".",
    }
}

/// Whether this is a whole drive or share. The path has to be clean.
pub fn is_root(path: &str) -> bool {
    let (volume, rest) = path.split_at(paths::volume_len(path));
    let is_separator = rest.chars().eq([std::path::MAIN_SEPARATOR]);
    is_separator || !volume.is_empty() && rest.is_empty()
}

/// Whether two paths are the same on Windows, where the case of letters does not count.
pub fn same_path(a: &str, b: &str) -> bool {
    let [a, b] = [a, b].map(paths::clean);
    a.chars().map(without_case).eq(b.chars().map(without_case))
}

fn without_case(c: char) -> char {
    let upper = single(c.to_uppercase()).unwrap_or(c);
    single(upper.to_lowercase()).unwrap_or(upper)
}

/// Some letters become several, such as `ß`, and Windows leaves those as they are.
fn single(mut chars: impl Iterator<Item = char>) -> Option<char> {
    chars.next().filter(|_| chars.next().is_none())
}
