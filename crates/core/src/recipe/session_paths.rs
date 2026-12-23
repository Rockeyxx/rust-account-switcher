//! Moves folders of a launcher aside while a login is replaced, such as the browser files of the
//! Epic Games Launcher, and moves them back if that goes wrong.
//!
//! These folders are whole parts of the user's files. So every path is checked again before each
//! step, and a folder that is not as expected stays where it is.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::catalog::Recipe;
use crate::error::{Error, Result};
use crate::fsutil;
use crate::os::Folders;
use crate::paths::{self, Context};
use crate::safe_delete::{self, is_in};

/// The folder that holds a moved one. It stands beside it, so that moving copies nothing.
const HOLDER: &str = ".raswitcher-session-reset-";
const MOVED: &str = "data";

/// Where a folder belongs, and where it is while it is aside.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Aside {
    pub path: PathBuf,
    pub backup: PathBuf,
}

pub struct SessionFolders<'a> {
    pub folders: &'a dyn Folders,
    pub context: Context<'a>,
}

impl SessionFolders<'_> {
    /// Makes an empty holder for each folder that the recipe clears and that exists. A folder in
    /// `protected` is left out.
    pub fn prepare(&self, recipe: &Recipe, protected: &[&str]) -> Result<Vec<Aside>> {
        let mut existing = Vec::new();
        for path in self.configured(recipe, protected)? {
            if exists(Path::new(&path))? {
                existing.push(PathBuf::from(path));
            }
        }
        let mut asides = Vec::new();
        for path in existing {
            match new_holder(&path) {
                Ok(holder) => asides.push(Aside {
                    backup: holder.join(MOVED),
                    path,
                }),
                Err(error) => {
                    // The first error says more than one from cleaning up.
                    let _ = self.discard(&asides);
                    return Err(error);
                }
            }
        }
        Ok(asides)
    }

    /// What an earlier job has left aside, the oldest first.
    pub fn left_aside(&self, recipe: &Recipe, protected: &[&str]) -> Result<Vec<Aside>> {
        let mut found = Vec::new();
        for path in self.configured(recipe, protected)?.iter().map(Path::new) {
            let parent = path.parent().unwrap_or(path);
            let names = fsutil::names_in(parent).unwrap_or_default();
            let mut holders: Vec<(u32, _)> = names
                .iter()
                .filter_map(|name| {
                    let number = name.to_str()?.strip_prefix(HOLDER)?.parse().ok()?;
                    Some((number, parent.join(name).join(MOVED)))
                })
                .collect();
            holders.sort();
            found.extend(holders.into_iter().map(|(_, backup)| Aside {
                path: path.to_owned(),
                backup,
            }));
        }
        Ok(found)
    }

    /// The folders that the recipe clears. Each one also has to be a cache folder of the recipe.
    fn configured(&self, recipe: &Recipe, protected: &[&str]) -> Result<Vec<String>> {
        let mut found: Vec<String> = Vec::new();
        for raw in &recipe.path_list_to_clear {
            let raw = raw.trim();
            if raw.is_empty() {
                continue;
            }
            check_text(raw)?;
            let path = self.resolve(raw)?;
            self.check_name(Path::new(&path))?;
            if protected.iter().any(|safe| is_same(&path, safe)) {
                continue;
            }
            if protected.iter().any(|safe| overlap(&path, safe)) {
                return Err(refused(
                    "session reset path overlaps protected session data",
                    &path,
                ));
            }
            let mut caches = recipe.extras.cache_paths.iter();
            let is_cache = caches.any(|cache| {
                self.resolve(cache)
                    .is_ok_and(|cache| is_same(&path, &cache))
            });
            if !is_cache {
                return Err(refused(
                    "session reset directory is not declared as a platform cache",
                    &path,
                ));
            }
            if let Some(other) = found.iter().find(|other| overlap(&path, other)) {
                return Err(refused(
                    "session reset directories overlap",
                    &format!("{path} and {other}"),
                ));
            }
            found.push(path);
        }
        Ok(found)
    }

    fn resolve(&self, raw: &str) -> Result<String> {
        safe_delete::resolve(raw, self.folders, &self.context).map(Option::unwrap_or_default)
    }

    /// Moves all folders into their holders. Fails before the first one if a path is not right.
    pub fn move_aside(&self, asides: &[Aside]) -> Result<()> {
        for aside in asides {
            self.check_free(aside)?;
        }
        for aside in asides {
            self.check_free(aside)?;
            if exists(&aside.path)? {
                rename(
                    &aside.path,
                    &aside.backup,
                    "back up session reset directory",
                    aside,
                )?;
            }
        }
        Ok(())
    }

    fn check_free(&self, aside: &Aside) -> Result<()> {
        self.check(aside)?;
        if exists(&aside.backup)? {
            let backup = aside.backup.to_string_lossy();
            return Err(refused("session reset backup already exists", &backup));
        }
        Ok(())
    }

    /// Moves the folders back, and returns those that were. If one cannot be moved, the others still
    /// are, and the first error is returned with them. A folder that the launcher has made in the
    /// meantime stays, and the old one stays aside.
    pub fn restore(&self, asides: &[Aside]) -> (Vec<Aside>, Result<()>) {
        let mut restored = Vec::new();
        let result = for_all(asides.iter().rev(), |aside| {
            self.check(aside)?;
            if !exists(&aside.backup)? {
                return Ok(());
            }
            if exists(&aside.path)? {
                return Err(refused(
                    "current session directory exists; backup retained at",
                    &aside.backup.to_string_lossy(),
                ));
            }
            rename(
                &aside.backup,
                &aside.path,
                "restore session reset directory",
                aside,
            )?;
            restored.push(aside.clone());
            Ok(())
        });
        (restored, result)
    }

    /// Moves restored folders aside again, because the step after that has failed.
    pub fn revert(&self, restored: &[Aside]) -> Result<()> {
        for aside in restored {
            self.check(aside)?;
        }
        for_all(restored, |aside| {
            self.check(aside)?;
            if exists(&aside.backup)? || !exists(&aside.path)? {
                return Ok(());
            }
            rename(
                &aside.path,
                &aside.backup,
                "retain restored session directory",
                aside,
            )
        })
    }

    /// Deletes the holders with the folders in them. A holder with anything else in it stays.
    pub fn discard(&self, asides: &[Aside]) -> Result<()> {
        for_all(asides, |aside| {
            self.check(aside)?;
            let holder = aside.backup.parent().unwrap_or(&aside.backup);
            let names = match names_in(holder) {
                Err(Error::System { source, .. }) if source.kind() == ErrorKind::NotFound => {
                    return Ok(());
                }
                names => names?,
            };
            if names.iter().any(|name| name != MOVED) {
                let holder = holder.to_string_lossy();
                return Err(refused(
                    "unexpected content in session backup holder",
                    &holder,
                ));
            }
            check_tree(holder)?;
            fsutil::remove(holder)
        })
    }

    fn check(&self, aside: &Aside) -> Result<()> {
        let is_right = is_holder_beside(aside).unwrap_or(false);
        if !is_right {
            return Err(Error::unexpected("invalid session backup paths"));
        }
        for path in [&aside.path, &aside.backup] {
            self.check_name(path)?;
            exists(path)?;
        }
        Ok(())
    }

    fn check_name(&self, path: &Path) -> Result<()> {
        let text = path.to_string_lossy();
        if !path.is_absolute() || fsutil::has_pattern(&text) || text.contains('\0') {
            return Err(refused("invalid session directory", &text));
        }
        safe_delete::check(&text, self.folders, self.context.launcher_folder)
    }
}

/// Whether the folder exists. Fails if it, or a folder above it, is a file or a link.
fn exists(path: &Path) -> Result<bool> {
    let parts: Vec<_> = path.ancestors().collect();
    for part in parts.into_iter().rev() {
        let kind = match fs::symlink_metadata(part) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(false),
            kind => kind.map_err(Error::system(|| "look at a session directory"))?,
        };
        if !kind.is_dir() {
            let part = part.to_string_lossy();
            return Err(refused("session path is not a regular directory", &part));
        }
        if fsutil::is_link(part)? {
            let part = part.to_string_lossy();
            return Err(refused("session path contains a reparse point", &part));
        }
    }
    Ok(true)
}

fn refused(why: &str, what: &str) -> Error {
    let separator = if why.ends_with("at") { "" } else { ":" };
    Error::unexpected(format!("{why}{separator} {what}"))
}

/// Does the step for all of them, and returns the first error.
fn for_all<T>(items: impl IntoIterator<Item = T>, step: impl FnMut(T) -> Result<()>) -> Result<()> {
    let results: Vec<_> = items.into_iter().map(step).collect();
    results.into_iter().collect()
}

fn check_text(raw: &str) -> Result<()> {
    if raw.split(['/', '\\']).any(|part| part == "..") {
        return Err(refused("session reset path contains traversal", raw));
    }
    let upper = raw.to_uppercase();
    let is_other = ["REG:", "JSON_", "LEVELDB:"]
        .iter()
        .any(|start| upper.starts_with(start));
    if is_other || fsutil::has_pattern(raw) {
        return Err(refused(
            "session reset requires an exact directory path",
            raw,
        ));
    }
    Ok(())
}

pub fn is_same(a: &str, b: &str) -> bool {
    is_in(a, b) && is_in(b, a)
}

/// Whether one of them is in the other one, or both are the same.
pub fn overlap(a: &str, b: &str) -> bool {
    is_in(a, b) || is_in(b, a)
}

/// Whether the backup is in a holder of this app that stands beside the folder.
fn is_holder_beside(aside: &Aside) -> Option<bool> {
    let (path, backup) = (aside.path.to_str()?, aside.backup.to_str()?);
    let holder = aside.backup.parent()?;
    let number = holder.file_name()?.to_str()?.strip_prefix(HOLDER)?;
    let beside = (aside.path.parent()?.to_str()?, holder.parent()?.to_str()?);
    Some(
        paths::clean(path) == path
            && paths::clean(backup) == backup
            && aside.backup.file_name()? == MOVED
            && !number.is_empty()
            && is_same(beside.0, beside.1)
            && !overlap(path, holder.to_str()?),
    )
}

fn new_holder(path: &Path) -> Result<PathBuf> {
    let parent = path.parent().unwrap_or(path);
    for number in 0.. {
        let holder = parent.join(format!("{HOLDER}{number}"));
        match fs::create_dir(&holder) {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            result => {
                return result
                    .map(|()| holder)
                    .map_err(Error::system(|| "prepare session reset backup"));
            }
        }
    }
    unreachable!("there is always a next number")
}

fn rename(from: &Path, to: &Path, step: &str, aside: &Aside) -> Result<()> {
    fsutil::rename(from, to).map_err(|error| match error {
        Error::System { source, .. } => Error::System {
            tried: format!("{step} {}", aside.path.display()),
            source,
        },
        error => error,
    })
}

fn names_in(folder: &Path) -> Result<Vec<std::ffi::OsString>> {
    let failed = || "look into a session backup";
    fs::read_dir(folder)
        .and_then(|entries| entries.map(|entry| Ok(entry?.file_name())).collect())
        .map_err(Error::system(failed))
}

/// Fails if there is a link, because deleting could reach through it.
fn check_tree(folder: &Path) -> Result<()> {
    for name in names_in(folder)? {
        let child = folder.join(name);
        let kind =
            fs::symlink_metadata(&child).map_err(Error::system(|| "look into a session backup"))?;
        if fsutil::is_link(&child)? || !kind.is_dir() && !kind.is_file() {
            let child = child.to_string_lossy();
            return Err(refused("nonregular entry in session backup", &child));
        }
        if kind.is_dir() {
            check_tree(&child)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::fake::Fake;

    const CACHE: &str = "%LocalAppData%/Launcher/Cache";

    struct Test {
        folder: tempfile::TempDir,
        system: Fake,
    }

    impl Test {
        fn new() -> Self {
            let folder = tempfile::tempdir().unwrap();
            let system = Fake::new(folder.path());
            let test = Self { folder, system };
            for (name, folder) in [("LocalAppData", "local"), ("SystemRoot", "windows")] {
                let folder = test.folder.path().join(folder);
                test.system.set_variable(name, folder.to_str().unwrap());
            }
            fs::create_dir_all(test.cache()).unwrap();
            fs::write(test.cache().join("data_1"), "login").unwrap();
            test
        }

        fn local(&self) -> PathBuf {
            self.folder.path().join("local")
        }

        fn cache(&self) -> PathBuf {
            self.local().join("Launcher").join("Cache")
        }

        fn session(&self) -> SessionFolders<'_> {
            SessionFolders {
                folders: &self.system,
                context: Context::default(),
            }
        }
    }

    fn recipe(path: &str) -> Recipe {
        let mut recipe = Recipe {
            path_list_to_clear: vec![path.into()],
            ..Recipe::default()
        };
        recipe.extras.cache_paths = vec![path.into()];
        recipe
    }

    #[test]
    fn folders_of_the_user_and_the_system_are_never_moved() {
        let test = Test::new();
        fs::create_dir(test.folder.path().join("windows")).unwrap();
        let windows = test.folder.path().join("windows");
        for path in [
            "%LocalAppData%",
            windows.to_str().unwrap(),
            test.folder.path().to_str().unwrap(),
            "Launcher/Cache",
        ] {
            let error = test.session().prepare(&recipe(path), &[]).unwrap_err();
            assert!(
                error.to_string().starts_with("unsafe cache path"),
                "{error}"
            );
        }
        let aside = Aside {
            backup: test.folder.path().join(format!("{HOLDER}0")).join(MOVED),
            path: windows.clone(),
        };
        test.session().move_aside(&[aside]).unwrap_err();
        assert!(windows.exists());
    }

    #[cfg(unix)]
    #[test]
    fn links_are_neither_moved_nor_deleted_through() {
        let test = Test::new();
        let session = test.session();
        let outside = test.folder.path().join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("file"), "stays").unwrap();

        let link = test.local().join("Launcher").join("Link");
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        let error = session.prepare(&recipe("%LocalAppData%/Launcher/Link"), &[]);
        let error = error.unwrap_err().to_string();
        assert!(error.contains("not a regular directory"), "{error}");

        std::os::unix::fs::symlink(&outside, test.cache().join("link")).unwrap();
        let asides = session.prepare(&recipe(CACHE), &[]).unwrap();
        session.move_aside(&asides).unwrap();
        let error = session.discard(&asides).unwrap_err().to_string();
        assert!(error.contains("nonregular entry"), "{error}");
        assert!(asides[0].backup.join("data_1").exists());
        assert!(outside.join("file").exists());
    }

    #[test]
    fn a_folder_may_have_square_brackets_in_its_name() {
        let test = Test::new();
        let cache = test.local().join("[Games]").join("Cache");
        fs::create_dir_all(&cache).unwrap();
        let recipe = recipe("%LocalAppData%/[Games]/Cache");
        let asides = test.session().prepare(&recipe, &[]).unwrap();
        test.session().move_aside(&asides).unwrap();
        assert!(!cache.exists());
    }

    #[test]
    fn a_holder_that_is_left_from_before_is_not_used_again() {
        let test = Test::new();
        let session = test.session();
        let first = session.prepare(&recipe(CACHE), &[]).unwrap();
        session.move_aside(&first).unwrap();
        fs::create_dir(test.cache()).unwrap();
        let second = session.prepare(&recipe(CACHE), &[]).unwrap();
        assert_ne!(first[0].backup, second[0].backup);
        session.move_aside(&second).unwrap();
        session.discard(&second).unwrap();
        session.restore(&first).1.unwrap();
        assert_eq!(fs::read(test.cache().join("data_1")).unwrap(), b"login");
    }
}
