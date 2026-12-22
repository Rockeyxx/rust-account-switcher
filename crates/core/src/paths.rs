//! The placeholders in the paths and expressions of the recipes, and safe file names.
//!
//! These paths are text, as in the recipes. Some of them are web addresses.

use regex::Regex;
use unicode_properties::{GeneralCategory, GeneralCategoryGroup, UnicodeGeneralCategory as _};

use crate::os::{Folder, Folders};

const WINDOWS: bool = cfg!(windows);
const SEPARATOR: &str = if WINDOWS { "\\" } else { "/" };

/// What a recipe can name besides the folders of the system. Empty means unknown, and the
/// placeholder stays in the text.
#[derive(Debug, Clone, Copy, Default)]
pub struct Context<'a> {
    /// `%Platform_Folder%`, the folder of the launcher
    pub launcher_folder: &'a str,
    /// `%UniqueId%`
    pub unique_id: &'a str,
    /// `%FileName%`
    pub file_name: &'a str,
    /// `%LARGEST%`, the name of the file without its extension
    pub largest: &'a str,
}

/// Fills in placeholders such as `%AppData%` and cleans the path. Web addresses are not cleaned.
///
/// Nothing if the text is empty or if this system has no such folder.
pub fn expand(text: &str, folders: &dyn Folders) -> Option<String> {
    if text.is_empty() {
        return None;
    }
    let mut path = text.trim().to_owned();
    for (name, folder) in folder_placeholders(folders) {
        if path.contains(name) {
            if folder.is_empty() {
                return None;
            }
            path = path.replace(name, &folder);
        }
    }
    if is_web_address(&path) {
        return Some(path);
    }
    if !WINDOWS {
        path = path.replace('\\', "/");
    }
    Some(clean(&path))
}

/// Like [`expand`], and then fills in what the context knows.
pub fn expand_with(text: &str, folders: &dyn Folders, context: &Context<'_>) -> Option<String> {
    let mut path = expand(text, folders)?;
    for (name, value) in [
        ("%Platform_Folder%", context.launcher_folder),
        ("%UniqueId%", context.unique_id),
        ("%FileName%", context.file_name),
        ("%LARGEST%", context.largest),
    ] {
        if !value.is_empty() {
            path = path.replace(name, value);
        }
    }
    Some(path)
}

/// The user's folder. Empty if the system does not name one.
pub fn home(folders: &dyn Folders) -> String {
    let profile = folders.variable("USERPROFILE").unwrap_or_default();
    match profile.trim() {
        "" => folders
            .folder(Folder::Home)
            .map(|home| home.to_string_lossy().into_owned())
            .unwrap_or_default(),
        profile => profile.to_owned(),
    }
}

/// The placeholders that stand for folders of the system, in the order in which they are filled in.
/// The value is empty if there is no such folder.
pub fn folder_placeholders(folders: &dyn Folders) -> [(&'static str, String); 14] {
    const START_MENU: &str = r"Microsoft\Windows\Start Menu\Programs";
    let variable = |name| folders.variable(name).unwrap_or_default();
    let home = home(folders);
    let in_home = |name| {
        if home.is_empty() {
            String::new()
        } else {
            join(&home, name)
        }
    };
    // TcNo always takes the one in the user's folder, and misses it when OneDrive has moved it.
    let documents = folders.folder(Folder::Documents).map_or_else(
        || in_home("Documents"),
        |documents| documents.to_string_lossy().into_owned(),
    );
    [
        ("%ProgramFiles(x86)%", variable("ProgramFiles(x86)")),
        ("%ProgramFiles%", variable("ProgramFiles")),
        ("%LocalAppData%", variable("LocalAppData")),
        ("%AppData%", variable("AppData")),
        ("%ProgramData%", variable("ProgramData")),
        ("%StartMenuAppData%", join(&variable("AppData"), START_MENU)),
        (
            "%StartMenuProgramData%",
            join(&variable("ProgramData"), START_MENU),
        ),
        ("%UserProfile%", home.clone()),
        ("%USERPROFILE%", home.clone()),
        ("%Desktop%", in_home("Desktop")),
        ("%Documents%", documents),
        ("%Music%", in_home("Music")),
        ("%Pictures%", in_home("Pictures")),
        ("%Videos%", in_home("Videos")),
    ]
}

/// The expression of a recipe, which may also be the name of a common one. Nothing if it is empty.
pub fn recipe_regex(name_or_pattern: &str) -> Result<Option<Regex>, regex::Error> {
    let pattern = match name_or_pattern.trim() {
        "" => return Ok(None),
        "EMAIL_REGEX" => r"[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}",
        "WIN_FILEPATH_REGEX" => r#"(?:[a-zA-Z]:\\|\\\\)[^:*?"<>|\r\n]+"#,
        pattern => pattern,
    };
    Regex::new(&with_ascii_classes(pattern)).map(Some)
}

/// The recipes are written for Go, where `\d`, `\w` and `\s` mean only ASCII characters.
fn with_ascii_classes(pattern: &str) -> String {
    let mut result = String::with_capacity(pattern.len());
    let mut chars = pattern.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            result.push(c);
            continue;
        }
        match chars.next() {
            Some('d') => result.push_str("[0-9]"),
            Some('D') => result.push_str("[^0-9]"),
            Some('w') => result.push_str("[0-9A-Za-z_]"),
            Some('W') => result.push_str("[^0-9A-Za-z_]"),
            Some('s') => result.push_str(r"[\t\n\f\r ]"),
            Some('S') => result.push_str(r"[^\t\n\f\r ]"),
            Some('b') => result.push_str(r"(?-u:\b)"),
            escaped => {
                result.push(c);
                result.extend(escaped);
            }
        }
    }
    result
}

fn is_web_address(text: &str) -> bool {
    let text = text.trim().as_bytes();
    [&b"http://"[..], b"https://"].iter().any(|scheme| {
        text.get(..scheme.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(scheme))
    })
}

/// Puts a name behind a folder and cleans the path. `D:` stays relative to the drive's current
/// folder.
pub fn join(folder: &str, name: &str) -> String {
    let needs_separator =
        !(folder.is_empty() || folder.ends_with(is_separator) || WINDOWS && folder.ends_with(':'));
    let separator = if needs_separator { SEPARATOR } else { "" };
    clean(&format!("{folder}{separator}{name}"))
}

/// The folder that contains a path, cleaned, and the name in it. A path without a folder is in `.`.
pub fn split(path: &str) -> (String, &str) {
    let (volume, rest) = path.split_at(volume_len(path));
    let name_at = rest.rfind(is_separator).map_or(0, |at| at + 1);
    let folder = clean(&rest[..name_at]);
    let folder = if folder == "." && volume.len() > 2 {
        volume.to_owned()
    } else {
        volume.to_owned() + &folder
    };
    (folder, &rest[name_at..])
}

/// The shortest path with the same meaning: without `.`, `..` and double separators where that is
/// possible, and on Windows with `\` only. It does not look at the disk.
pub fn clean(path: &str) -> String {
    let (volume, rest) = path.split_at(volume_len(path));
    let with_system_separators = |path: &str| {
        if WINDOWS {
            path.replace('/', "\\")
        } else {
            path.to_owned()
        }
    };
    if rest.is_empty() {
        return if volume.len() > 1 && volume.chars().take(2).all(is_separator) {
            with_system_separators(volume)
        } else {
            format!("{volume}.")
        };
    }

    let root = if rest.starts_with(is_separator) {
        SEPARATOR
    } else {
        ""
    };
    let mut cleaned = root.to_owned();
    // `..` cannot go back further than this.
    let mut stop = cleaned.len();
    let mut rewritten = !rest.starts_with(root);
    for part in rest.split(is_separator) {
        match part {
            "" | "." => continue,
            ".." if cleaned.len() > stop => {
                let parent = cleaned[stop..].rfind(SEPARATOR).unwrap_or(0);
                cleaned.truncate(stop + parent);
                continue;
            }
            ".." if !root.is_empty() => continue,
            _ => {}
        }
        if cleaned.len() > root.len() {
            cleaned.push_str(SEPARATOR);
        }
        cleaned.push_str(part);
        if part == ".." {
            stop = cleaned.len();
        }
        rewritten |= !rest.starts_with(&cleaned);
    }
    if cleaned.is_empty() {
        cleaned.push('.');
    }
    // `a\..\C:\x` is a path below the current folder and must not become the absolute `C:\x`.
    if WINDOWS && volume.is_empty() && rewritten {
        let first = cleaned.split(is_separator).next().unwrap_or_default();
        if first.contains(':') {
            cleaned.insert_str(0, r".\");
        } else if cleaned.starts_with(r"\??") {
            cleaned.insert_str(0, r"\.");
        }
    }
    with_system_separators(volume) + &cleaned
}

pub(crate) fn is_separator(c: char) -> bool {
    c == '/' || WINDOWS && c == '\\'
}

/// The length of what stands before the path itself on Windows: `C:`, `\\server\share`, or a device
/// such as `\\.\pipe`. Always 0 on Linux.
pub(crate) fn volume_len(path: &str) -> usize {
    if !WINDOWS {
        return 0;
    }
    if path.as_bytes().get(1) == Some(&b':') {
        return 2;
    }
    let parts: Vec<&str> = path.split(is_separator).collect();
    let is_device = matches!(parts[..], ["", "", "." | "?", ..] | ["", "??", ..]);
    let count = match parts[..] {
        ["", "", "." | "?", kind, ..] if kind.eq_ignore_ascii_case("UNC") => 6,
        ["", "??", kind, ..] if kind.eq_ignore_ascii_case("UNC") => 5,
        ["", "", "." | "?", ..] => 4,
        ["", "??", ..] => 3,
        ["", "", _, ..] => 4,
        _ => return 0,
    };
    let volume = &parts[..parts.len().min(count)];
    if volume.contains(&"..") && !(is_device && volume.len() < 3) {
        return 0;
    }
    volume.iter().map(|part| part.len()).sum::<usize>() + volume.len() - 1
}

/// Turns any text into a name that Windows accepts for a file or a folder, without an extension.
///
/// Letters and numbers of all scripts stay. Other characters become underscores, except for a few
/// harmless ones. The result is empty if nothing usable is left.
pub fn windows_file_name(text: &str, max_chars: Option<usize>) -> String {
    let safe: String = text
        .trim()
        .chars()
        .filter(|c| c.general_category() != GeneralCategory::Format)
        .map(|c| if stays_in_file_name(c) { c } else { '_' })
        .collect();
    let name = finish_file_name(&safe);
    match max_chars.and_then(|max| name.char_indices().nth(max)) {
        Some((cut, _)) => finish_file_name(&name[..cut]),
        None => name,
    }
}

/// Whether Windows reserves this name for a device. The name must not have an extension.
pub fn is_reserved_name(stem: &str) -> bool {
    let stem = stem.trim();
    if let Some((device, number)) = stem.split_at_checked(3)
        && number.len() == 1
        && number.as_bytes()[0].is_ascii_digit()
    {
        return ["COM", "LPT"]
            .iter()
            .any(|name| name.eq_ignore_ascii_case(device));
    }
    ["CON", "PRN", "AUX", "NUL"]
        .iter()
        .any(|name| name.eq_ignore_ascii_case(stem))
}

fn stays_in_file_name(c: char) -> bool {
    matches!(
        c.general_category_group(),
        GeneralCategoryGroup::Letter | GeneralCategoryGroup::Mark | GeneralCategoryGroup::Number
    ) || " _-.(),'&+[]".contains(c)
}

fn finish_file_name(name: &str) -> String {
    let single = single_underscores(name.trim_end_matches([' ', '.']).trim());
    let name = single.trim_matches('.').trim_matches('_');
    if matches!(name, "." | "..") {
        String::new()
    } else if is_reserved_name(name) {
        format!("{name}_")
    } else {
        name.to_owned()
    }
}

/// Merges neighboring underscores and drops spaces next to an underscore.
fn single_underscores(name: &str) -> String {
    let mut result = String::with_capacity(name.len());
    let mut chars = name.chars().peekable();
    while let Some(c) = chars.next() {
        let after_underscore = result.ends_with('_');
        let dropped = match c {
            '_' => after_underscore,
            ' ' => after_underscore || chars.peek() == Some(&'_'),
            _ => false,
        };
        if !dropped {
            result.push(c);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::error::Result;

    struct MovedDocuments;

    impl Folders for MovedDocuments {
        fn folder(&self, folder: Folder) -> Option<PathBuf> {
            (folder == Folder::Documents).then(|| "/OneDrive/Documents".into())
        }

        fn variable(&self, name: &str) -> Option<String> {
            (name == "USERPROFILE").then(|| "/Users/test".into())
        }

        fn free_space(&self, _path: &Path) -> Result<u64> {
            unimplemented!()
        }
    }

    #[test]
    fn documents_are_where_the_system_says() {
        let expand = |text| expand(text, &MovedDocuments).unwrap();
        assert_eq!(
            expand(r"%Documents%\Game"),
            clean("/OneDrive/Documents/Game")
        );
        assert_eq!(expand(r"%Desktop%\Game"), clean("/Users/test/Desktop/Game"));
    }

    #[test]
    fn a_cleaned_path_stays_as_it_is() {
        for path in [
            "",
            ".",
            "a/../b",
            "/a//b/",
            "../../x",
            "C:/a/..",
            "//server/share/a",
        ] {
            let cleaned = clean(path);
            assert_eq!(clean(&cleaned), cleaned, "{path}");
        }
    }
}
