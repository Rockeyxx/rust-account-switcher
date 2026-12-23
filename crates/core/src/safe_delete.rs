//! Decides which paths of a recipe may be deleted.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::fsutil::{self, WILDCARDS, has_pattern};
use crate::os::{Folder, Folders};
use crate::paths::{self, Context, folder_placeholders};

/// Fills in the placeholders of a path that a recipe wants to delete. The result can still have a
/// pattern, see [`matches`]. Nothing if the text is empty.
///
/// Fails if a placeholder was not filled in, if the path leads out of the folder that its
/// placeholder names, or if [`check`] refuses it. For a pattern, the folder in front of it counts.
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
    if is_root(&path) || path == "." {
        return Err(unsafe_path("resolves to root", raw));
    }
    let named = placeholder_folders(raw, folders, context)?;
    let fixed = fixed_part(&path);
    if let Some(danger) = danger(fixed, folders, context.launcher_folder) {
        return Err(unsafe_path(danger, raw));
    }
    if !named.is_empty() && !named.iter().any(|folder| is_in(&path, folder)) {
        return Err(unsafe_path("leads out of its folder", raw));
    }
    if has_pattern(&path) && !has_pattern(raw) {
        return Err(unsafe_path("got a pattern from a placeholder", raw));
    }
    Ok(Some(path))
}

/// The files and folders that a path from [`resolve`] stands for. A path without a pattern is
/// returned even if it does not exist.
pub fn matches(path: &str) -> Result<Vec<PathBuf>> {
    let path = path.trim();
    if path.is_empty() {
        return Ok(Vec::new());
    }
    if !has_pattern(path) {
        return Ok(vec![paths::clean(path).into()]);
    }
    fsutil::find(path)
}

/// Checks a path without a placeholder, such as one from the registry, before it is deleted.
///
/// Fails if it is no full path, a drive, a folder of the user or the system such as Documents, or
/// if such a folder or the one of the launcher is inside of it. This also looks through links and
/// short names such as `C:\PROGRA~1`. A link counts as itself, but with a separator at the end it
/// counts as its target, because deleting that path empties the target.
pub fn check(path: &str, folders: &dyn Folders, launcher_folder: &str) -> Result<()> {
    match danger(path.trim(), folders, launcher_folder) {
        Some(danger) => Err(Error::unexpected(format!("unsafe delete target {danger}"))),
        None => Ok(()),
    }
}

/// Why nothing may be deleted at this path, or everything in it if a separator is at the end.
fn danger(path: &str, folders: &dyn Folders, launcher_folder: &str) -> Option<&'static str> {
    let clean = paths::clean(path);
    if clean == "." || is_root(&clean) {
        return Some("resolves to root");
    }
    if !Path::new(&clean).is_absolute() {
        return Some("is not a full path");
    }
    if cfg!(windows) && has_other_name(&clean) {
        return Some("is written in a way that hides what it is");
    }
    let is_folder_of_pattern = path.ends_with(paths::is_separator);
    // Nothing can be inside of a file. To look through the links of all protected folders for each file
    // took a fifth of the time of a switch.
    let real = real_path(Path::new(&clean), is_folder_of_pattern)
        .filter(|real| !Path::new(real).is_file())
        .map(|real| parts(&real));
    let named = parts(&clean);
    let is_inside = |folder: &String| {
        let is_in_real = |real: &Vec<String>| {
            let folder = real_path(Path::new(folder), true);
            folder.is_some_and(|folder| parts(&folder).starts_with(real))
        };
        parts(folder).starts_with(&named) || real.as_ref().is_some_and(is_in_real)
    };
    let mut protected = protected_folders(folders, launcher_folder).into_iter();
    protected
        .any(|folder| is_inside(&folder))
        .then_some("resolves to placeholder base")
}

/// Such as `\\?\C:\Users`, or `C:\Users::$INDEX_ALLOCATION`.
fn has_other_name(path: &str) -> bool {
    path.starts_with(r"\\?\")
        || path.starts_with(r"\\.\")
        || path.starts_with(r"\??\")
        || path[paths::volume_len(path)..].contains(':')
}

/// The path without links and short names. Nothing if it does not exist.
///
/// Deleting a link leaves its target alone, so the link itself stays in the path if it is not to be
/// followed.
fn real_path(path: &Path, follow: bool) -> Option<String> {
    let real = if !follow && fsutil::is_link(path).unwrap_or_default() {
        fs::canonicalize(path.parent()?)
            .ok()?
            .join(path.file_name()?)
    } else {
        fs::canonicalize(path).ok()?
    };
    Some(real.to_string_lossy().into_owned())
}

fn protected_folders(folders: &dyn Folders, launcher_folder: &str) -> BTreeSet<String> {
    let known = [
        Folder::Home,
        Folder::Roaming,
        Folder::Local,
        Folder::ProgramData,
        Folder::ProgramFiles,
        Folder::ProgramFilesX86,
        Folder::Documents,
        Folder::Desktop,
        Folder::PublicDesktop,
        Folder::StartMenu,
        Folder::CommonStartMenu,
    ];
    let known = known
        .into_iter()
        .filter_map(|folder| folders.folder(folder));
    let known = known.map(|folder| folder.to_string_lossy().into_owned());
    let named = folder_placeholders(folders).map(|(_, folder)| folder);
    let home = paths::home(folders);
    let in_home =
        ["AppData/LocalLow", "Downloads", "Saved Games"].map(|name| paths::join(&home, name));
    let system = folders.variable("SystemRoot").unwrap_or_default();
    known
        .chain(named)
        .chain(in_home)
        .chain([system, launcher_folder.to_owned()])
        .map(|folder| paths::clean(folder.trim()))
        .filter(|folder| Path::new(folder).is_absolute())
        .collect()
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
        if is_root(&folder) || !Path::new(&folder).is_absolute() {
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

/// Whether there can be a placeholder that was not filled in. A single `%` is fine.
pub fn has_placeholder(path: &str) -> bool {
    path.matches('%').nth(1).is_some()
}

/// The folder in front of a pattern, or the whole path without one.
pub fn fixed_part(path: &str) -> &str {
    let Some(pattern) = path.find(WILDCARDS) else {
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

/// Whether the path is the folder itself or somewhere below it.
pub fn is_in(path: &str, folder: &str) -> bool {
    parts(path).starts_with(&parts(folder))
}

/// The names in a path, as Windows compares them: the case of letters does not count, and neither
/// do dots and spaces at the end.
fn parts(path: &str) -> Vec<String> {
    paths::clean(path)
        .split(paths::is_separator)
        .map(|name| name.trim_end_matches(['.', ' ']))
        .filter(|name| !name.is_empty())
        .map(without_case)
        .collect()
}

/// The same text for all texts that differ only in the case of their letters.
pub(crate) fn without_case(text: &str) -> String {
    let fold = |c: char| {
        let upper = single(c.to_uppercase()).unwrap_or(c);
        single(upper.to_lowercase()).unwrap_or(upper)
    };
    text.chars().map(fold).collect()
}

/// Some letters become several, such as `ß`, and Windows leaves those as they are.
fn single(mut chars: impl Iterator<Item = char>) -> Option<char> {
    chars.next().filter(|_| chars.next().is_none())
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;
    use crate::os::fake::Fake;
    use crate::recipe::catalog::CATALOG;

    struct Pc {
        root: TempDir,
        system: Fake,
    }

    impl Pc {
        fn new() -> Self {
            let root = tempfile::tempdir().unwrap();
            let system = Fake::new(root.path());
            system.set_variable("SystemRoot", root.path().join("Windows").to_string_lossy());
            let pc = Self { root, system };
            for (_, folder) in folder_placeholders(&pc.system) {
                fs::create_dir_all(folder).unwrap();
            }
            for folder in [
                "Launchers/Example",
                "Windows",
                "Users/test/AppData/Roaming/Example/Cache",
            ] {
                fs::create_dir_all(pc.path(folder)).unwrap();
            }
            pc
        }

        fn path(&self, below: &str) -> String {
            let path = self.root.path().to_str().unwrap();
            below.split('/').fold(path.to_owned(), |path, name| {
                format!("{path}{}{name}", std::path::MAIN_SEPARATOR)
            })
        }

        fn context<'a>(&self, launcher_folder: &'a str, unique_id: &'a str) -> Context<'a> {
            Context {
                launcher_folder,
                unique_id,
                ..Context::default()
            }
        }

        fn resolve(&self, raw: &str, unique_id: &str) -> Result<Option<String>> {
            let launcher = self.path("Launchers/Example");
            resolve(raw, &self.system, &self.context(&launcher, unique_id))
        }

        fn check(&self, path: &str) -> Result<()> {
            check(path, &self.system, &self.path("Launchers/Example"))
        }

        /// The path must be refused in every way in which it can get here.
        fn refuses(&self, path: &str) {
            assert!(self.check(path).is_err(), "check: {path}");
            for raw in [path.to_owned(), format!("{path}/*"), format!("{path}/a?/b")] {
                assert!(self.resolve(&raw, "").is_err(), "resolve: {raw}");
            }
        }
    }

    fn link(to: &str, at: &str) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(to, at).unwrap();
        #[cfg(windows)]
        std::os::windows::fs::symlink_dir(to, at).unwrap();
    }

    #[test]
    fn folders_of_the_user_and_the_system_stay() {
        let pc = Pc::new();
        for folder in [
            "",
            "Users",
            "Users/test",
            "Users/test/AppData",
            "Users/test/AppData/Local",
            "Users/test/AppData/LocalLow",
            "Users/test/AppData/Roaming",
            "Users/test/AppData/Roaming/Microsoft",
            "Users/test/AppData/Roaming/Microsoft/Windows/Start Menu",
            "Users/test/Documents",
            "Users/test/Desktop",
            "Users/test/Downloads",
            "Users/test/Pictures",
            "Users/Public",
            "ProgramData",
            "Program Files",
            "Program Files (x86)",
            "Windows",
            "Launchers",
            "Launchers/Example",
        ] {
            let path = pc.path(folder);
            pc.refuses(&path);
            pc.refuses(&path.to_uppercase());
            pc.refuses(&format!("{path}/."));
            pc.refuses(&format!("{path}/x/.."));
            pc.refuses(&format!("{path}. ."));
        }
        for placeholder in folder_placeholders(&pc.system).map(|(name, _)| name) {
            for end in ["", "/", "/.", "/..", "/../..", "/x/..", "/*", "/a*", "/?/x"] {
                let raw = format!("{placeholder}{end}");
                assert!(pc.resolve(&raw, "").is_err(), "{raw}");
            }
        }
    }

    #[test]
    fn a_path_has_to_be_complete() {
        let pc = Pc::new();
        assert_eq!(pc.resolve("", "").unwrap(), None);
        assert_eq!(pc.resolve("  ", "").unwrap(), None);
        for path in [
            "", " ", ".", "..", "/", "\\", "//", "C:", "C:x", "C:\\", "x", "x/y", "../x", "*", "~",
            "~/x",
        ] {
            assert!(pc.check(path).is_err(), "{path}");
        }
        for raw in [
            ".",
            "..",
            "/",
            "\\",
            "C:",
            "C:\\",
            "x",
            "*",
            "%Unknown%/x",
            "%AppData%/%UniqueId%/x",
            "%AppData%/%FileName%",
            "%appdata%/x",
            "C:/%x%/y",
        ] {
            assert!(pc.resolve(raw, "").is_err(), "{raw}");
        }
    }

    #[test]
    fn an_id_cannot_lead_somewhere_else() {
        let pc = Pc::new();
        let raw = "%AppData%/Example/%UniqueId%";
        let example = pc.path("Users/test/AppData/Roaming/Example");
        assert_eq!(
            pc.resolve(raw, "player-1").unwrap(),
            Some(paths::join(&example, "player-1"))
        );
        for id in [
            "..",
            "../..",
            "../../Local/Other",
            "../../../Documents/x",
            "*",
            "a?",
            "../*",
        ] {
            assert!(pc.resolve(raw, id).is_err(), "{id}");
        }
    }

    #[test]
    fn a_link_does_not_hide_a_folder() {
        let pc = Pc::new();
        let example = pc.path("Users/test/AppData/Roaming/Example");
        let to_users = pc.path("Users/test/AppData/Roaming/Example/users");
        link(&pc.path("Users"), &to_users);
        for below in ["test", "test/AppData", "test/Documents"] {
            pc.refuses(&format!("{to_users}/{below}"));
        }
        assert!(pc.resolve("%AppData%/Example/users/*", "").is_err());
        // This only deletes the link itself.
        pc.check(&to_users).unwrap();
        pc.resolve("%AppData%/Example/users", "").unwrap();
        pc.check(&example).unwrap();

        // The user has moved Documents to another disk.
        let moved = pc.path("Disk/My documents");
        fs::create_dir_all(&moved).unwrap();
        fs::remove_dir(pc.path("Users/test/Documents")).unwrap();
        link(&moved, &pc.path("Users/test/Documents"));
        pc.refuses(&moved);
        pc.refuses(&pc.path("Disk"));
        pc.refuses(&pc.path("Users/test/Documents"));
        pc.check(&pc.path("Disk/My documents/Example")).unwrap();
    }

    #[test]
    fn a_link_to_a_file_is_only_a_file_and_one_to_a_folder_is_not() {
        let pc = Pc::new();
        let example = pc.path("Users/test/AppData/Roaming/Example");
        let file = pc.path("Windows/file");
        fs::write(&file, "").unwrap();
        let to_file = format!("{example}/to a file");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&file, &to_file).unwrap();
        #[cfg(windows)]
        std::os::windows::fs::symlink_file(&file, &to_file).unwrap();
        for file in [&file, &to_file] {
            pc.check(file).unwrap();
        }

        let to_all = format!("{example}/to everything");
        link(pc.root.path().to_str().unwrap(), &to_all);
        pc.check(&format!("{to_all}/Windows/file")).unwrap();
        for folder in ["Windows", "Users", "Launchers", "Launchers/Example"] {
            pc.refuses(&format!("{to_all}/{folder}"));
        }
        assert!(pc.check(&format!("{to_all}/")).is_err());
        assert!(pc.resolve("%AppData%/Example/to everything/*", "").is_err());
    }

    #[cfg(windows)]
    #[test]
    fn other_ways_to_write_a_folder_do_not_hide_it() {
        let pc = Pc::new();
        let home = pc.path("Users/test");
        for path in [
            format!(r"\\?\{home}"),
            format!(r"\\.\{home}"),
            format!(r"\??\{home}"),
            format!("//?/{home}"),
            format!("{home}::$INDEX_ALLOCATION"),
            format!("{home}:x"),
            home.replace('\\', "/"),
        ] {
            pc.refuses(&path);
        }
        for path in [
            r"\\server\share",
            r"\\server\share\",
            r"\\server",
            r"C:\",
            "C:",
            "C:x",
            r"\x",
        ] {
            assert!(pc.check(path).is_err(), "{path}");
        }
        pc.check(r"\\server\share\Example").unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn a_short_name_does_not_hide_a_folder() {
        let pc = Pc::new();
        pc.system.set_variable("ProgramFiles", r"C:\Program Files");
        pc.system
            .set_variable("ProgramFiles(x86)", r"C:\Program Files (x86)");
        // Windows can be told not to make short names.
        let short = [r"C:\PROGRA~1", r"C:\PROGRA~2"];
        for path in short.into_iter().filter(|path| Path::new(path).exists()) {
            println!("{path} exists");
            pc.refuses(path);
        }
    }

    #[test]
    fn a_pattern_finds_what_is_there() {
        let pc = Pc::new();
        for name in ["data_0", "data_1", "index"] {
            fs::write(
                pc.path(&format!("Users/test/AppData/Roaming/Example/Cache/{name}")),
                "",
            )
            .unwrap();
        }
        let found = |raw| matches(&pc.resolve(raw, "").unwrap().unwrap()).unwrap();
        assert_eq!(found("%AppData%/Example/Cache/data_*").len(), 2);
        assert_eq!(found("%AppData%/Example/*/index").len(), 1);
        assert_eq!(found("%AppData%/Example/missing*").len(), 0);
        assert_eq!(found("%AppData%/Example/missing").len(), 1);
        // Only on Linux, `\` belongs to the character behind it, and here there is none.
        assert_eq!(matches(&pc.path(r"*\")).is_err(), cfg!(not(windows)));
    }

    #[test]
    fn square_brackets_are_no_pattern() {
        let pc = Pc::new();
        let launcher = pc.path("[Games]/Example");
        // In Go, `[Games]` also stands for `G`.
        for folder in ["[Games]/Example/logs", "G/Example/logs"] {
            for name in ["log_1", "[7]_1", "7_1"] {
                let folder = pc.path(folder);
                fs::create_dir_all(&folder).unwrap();
                fs::write(Path::new(&folder).join(name), "").unwrap();
            }
        }
        let resolve = |raw, id| resolve(raw, &pc.system, &pc.context(&launcher, id));
        let found = |raw, id| matches(&resolve(raw, id).unwrap().unwrap()).unwrap();
        let file = |name: &str| PathBuf::from(pc.path(&format!("[Games]/Example/logs/{name}")));
        assert_eq!(found("%Platform_Folder%/logs/log_*", ""), [file("log_1")]);
        assert_eq!(
            found("%Platform_Folder%/logs/%UniqueId%_*", "[7]"),
            [file("[7]_1")]
        );
        assert_eq!(
            found("%Platform_Folder%/logs/%UniqueId%_1", "[7]"),
            [file("[7]_1")]
        );

        for id in ["[*]", "[?]", "*", "?"] {
            assert!(
                resolve("%Platform_Folder%/logs/%UniqueId%", id).is_err(),
                "{id}"
            );
        }
        for raw in [
            "%Platform_Folder%",
            "%Platform_Folder%/*",
            "%Platform_Folder%/../*",
        ] {
            assert!(resolve(raw, "").is_err(), "{raw}");
        }
    }

    /// Every file that a recipe deletes or replaces.
    #[test]
    fn all_recipes_can_be_cleared() {
        let pc = Pc::new();
        let mut checked = 0;
        for name in CATALOG.names() {
            let recipe = CATALOG.recipe(name).unwrap();
            // On Linux, a place such as `C:\Games` is no full path.
            let folder = recipe
                .usual_program(&pc.system)
                .map(|program| paths::split(&program).0)
                .filter(|folder| folder.starts_with(&pc.path("")))
                .unwrap_or_else(|| pc.path("Launchers/Example"));
            fs::create_dir_all(&folder).unwrap();
            let all = recipe
                .path_list_to_clear
                .iter()
                .chain(&recipe.add_new_files_to_clear)
                .chain(recipe.login_files.keys());
            for raw in all.filter(|raw| raw.starts_with('%')) {
                let path = resolve(raw, &pc.system, &pc.context(&folder, "player-1"));
                assert!(path.is_ok(), "{name}: {path:?}");
                checked += 1;
            }
        }
        assert!(checked > 60, "{checked}");
    }
}
