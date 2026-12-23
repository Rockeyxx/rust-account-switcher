//! Reads, writes, copies, finds and removes files.
//!
//! Copying and removing do not follow links, because a link can lead out of the launcher's folder.
//! A link in the folders above a path is fine, for example when the user has moved a launcher.

use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write as _};
use std::path::{MAIN_SEPARATOR_STR, Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use crate::error::{Cause, Error, Result};
use crate::paths;

const WINDOWS: bool = cfg!(windows);

/// How long another program may have a file open.
const LOCKED_AT_MOST: Duration = Duration::from_secs(5);

#[cfg(all(feature = "step-in", not(debug_assertions)))]
compile_error!("`step-in` is only for tests. A released program must always wait for the disk.");

#[cfg(feature = "step-in")]
mod step_in {
    use super::*;
    use std::cell::RefCell;
    use std::sync::atomic::{AtomicBool, Ordering};

    type Step = Box<dyn FnMut(&Path) -> io::Result<()>>;

    thread_local! {
        static BEFORE_CHANGE: RefCell<Option<Step>> = const { RefCell::new(None) };
    }

    /// Calls `step` before each change that this thread makes to a file or folder from now on. An
    /// error of it takes the place of the change.
    pub fn before_change(step: Option<Step>) {
        BEFORE_CHANGE.set(step);
    }

    static WAITS_FOR_DISK: AtomicBool = AtomicBool::new(true);

    /// From now on, a written file can still be on its way to the disk. That matters only if the PC
    /// loses its power, and no test can try that. The tests of the recipes wait there many thousand
    /// times otherwise.
    pub fn do_not_wait_for_disk() {
        WAITS_FOR_DISK.store(false, Ordering::Relaxed);
    }

    pub(crate) fn sync(file: &File) -> io::Result<()> {
        match WAITS_FOR_DISK.load(Ordering::Relaxed) {
            true => file.sync_all(),
            false => Ok(()),
        }
    }

    pub(super) fn step(path: &Path) -> io::Result<()> {
        // What the step itself changes does not count.
        let Some(mut step) = BEFORE_CHANGE.take() else {
            return Ok(());
        };
        let result = step(path);
        BEFORE_CHANGE.set(Some(step));
        result
    }
}

#[cfg(feature = "step-in")]
use step_in::step;
#[cfg(feature = "step-in")]
pub(crate) use step_in::sync;
#[cfg(feature = "step-in")]
pub use step_in::{before_change, do_not_wait_for_disk};

#[cfg(not(feature = "step-in"))]
fn step(_path: &Path) -> io::Result<()> {
    Ok(())
}

/// Waits until the file is on the disk.
#[cfg(not(feature = "step-in"))]
pub(crate) fn sync(file: &File) -> io::Result<()> {
    file.sync_all()
}

/// Does something with a file, and tries again for 5 seconds while another program has it open. A
/// virus scanner or a sync program often does that for a moment.
pub fn retry<T>(operation: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    retry_for(LOCKED_AT_MOST, is_temporary, operation)
}

fn retry_for<T>(
    at_most: Duration,
    can_go_away: impl Fn(&io::Error) -> bool,
    mut operation: impl FnMut() -> io::Result<T>,
) -> io::Result<T> {
    const LONGEST_PAUSE: Duration = Duration::from_millis(100);
    let end = Instant::now() + at_most;
    let mut pause = Duration::from_millis(10);
    loop {
        match operation() {
            Err(error) if can_go_away(&error) && Instant::now() < end => thread::sleep(pause),
            result => return result,
        }
        pause = LONGEST_PAUSE.min(pause * 2);
    }
}

/// Whether the error can go away by itself. Windows also denies access while it replaces or deletes
/// a file that another program has open. On Linux, a program does not lock its files.
pub fn is_temporary(error: &io::Error) -> bool {
    WINDOWS && matches!(Cause::of(error), Cause::Locked | Cause::AccessDenied)
}

pub fn read(path: &Path) -> Result<Vec<u8>> {
    retry(|| {
        refuse_folder(path)?;
        fs::read(path)
    })
    .map_err(Error::system(|| format!("read {}", path.display())))
}

/// Replaces a file, or creates it together with its folder. The new version is on the disk
/// completely before it takes the place of the old one.
pub fn write(path: &Path, data: &[u8]) -> Result<()> {
    replace(path, |file| file.write_all(data))
        .map_err(Error::system(|| format!("write {}", path.display())))
}

/// Like [`write()`], but fails at once if another program has the old file open.
pub fn write_now(path: &Path, data: &[u8]) -> Result<()> {
    replace_within(Duration::ZERO, path, |file| file.write_all(data))
        .map_err(Error::system(|| format!("write {}", path.display())))
}

/// Like [`write()`], and gives the file the time of an earlier change.
pub fn write_at(path: &Path, data: &[u8], changed: SystemTime) -> Result<()> {
    replace(path, |file| {
        file.write_all(data)?;
        file.set_modified(changed)
    })
    .map_err(Error::system(|| format!("write {}", path.display())))
}

/// When a file was changed for the last time.
pub fn changed(path: &Path) -> Result<SystemTime> {
    fs::metadata(path)
        .and_then(|found| found.modified())
        .map_err(Error::system(|| format!("look at {}", path.display())))
}

fn replace(path: &Path, fill: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<()> {
    replace_within(LOCKED_AT_MOST, path, fill)
}

fn replace_within(
    at_most: Duration,
    path: &Path,
    fill: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    step(path)?;
    let folder = folder_of(path);
    fs::create_dir_all(folder)?;
    refuse_folder(path)?;
    let (mut file, new) = create_next_to(path)?;
    let result = fill(&mut file).and_then(|()| sync(&file)).and_then(|()| {
        drop(file);
        step(path)?;
        retry_for(at_most, is_temporary, || fs::rename(&new, path))
    });
    if result.is_err() {
        // The first error is the one that counts.
        let _ = fs::remove_file(&new);
    } else if let Ok(folder) = File::open(folder) {
        // Linux writes the new name to the disk with this. Windows cannot open a folder so.
        let _ = sync(&folder);
    }
    result
}

fn folder_of(path: &Path) -> &Path {
    match path.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder,
        _ => Path::new("."),
    }
}

const UNFINISHED: (&str, &str) = (".raswitcher-", ".tmp");

/// Whether this is the name of a file that [`write()`] or [`copy_file`] was just filling when the app
/// was ended, or of a folder from [`unfinished_next_to`].
pub fn is_unfinished(name: &OsStr) -> bool {
    let (start, end) = UNFINISHED;
    let number = name
        .to_str()
        .and_then(|name| name.strip_prefix(start)?.strip_suffix(end));
    number.is_some_and(|number| number.bytes().all(|b| b.is_ascii_digit() || b == b'-'))
}

/// A free name next to this path for a folder that is not finished yet.
pub fn unfinished_next_to(path: &Path) -> PathBuf {
    let mut names = (0..).map(|number| path.with_file_name(unfinished_name(number)));
    let is_free = |name: &PathBuf| fs::symlink_metadata(name).is_err();
    names.find(is_free).expect("there is always a next number")
}

fn unfinished_name(number: u32) -> String {
    let (start, end) = UNFINISHED;
    format!("{start}{}-{number}{end}", std::process::id())
}

/// A new file in the same folder. On Linux, only the user can read it.
fn create_next_to(path: &Path) -> io::Result<(File, PathBuf)> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut number = 0;
    loop {
        let new = path.with_file_name(unfinished_name(number));
        match options.open(&new) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => number += 1,
            result => return result.map(|file| (file, new)),
        }
    }
}

/// Copies a file with the time of its last change. The copy replaces an older file only when it is
/// complete. Its folder is created if it is missing.
pub fn copy_file(from: &Path, to: &Path) -> Result<()> {
    retry(|| {
        refuse_link(from)?;
        refuse_link(to)?;
        refuse_folder(from)?;
        let mut source = File::open(from)?;
        let changed = source.metadata()?.modified()?;
        replace(to, |file| {
            io::copy(&mut source, file)?;
            file.set_modified(changed)
        })
    })
    .map_err(Error::system(|| {
        format!("copy {} to {}", from.display(), to.display())
    }))
}

/// Gives a file or folder another name on the same drive.
pub fn rename(from: &Path, to: &Path) -> Result<()> {
    step(from)
        .and_then(|()| retry(|| fs::rename(from, to)))
        .map_err(Error::system(|| format!("rename {}", from.display())))
}

/// Creates a folder together with those above it, if it is missing.
pub fn create_folder(path: &Path) -> Result<()> {
    if path.is_dir() {
        return Ok(());
    }
    step(path)
        .and_then(|()| fs::create_dir_all(path))
        .map_err(Error::system(|| format!("create {}", path.display())))
}

/// Copies a file into a folder and keeps its name.
pub fn copy_file_into(from: &Path, folder: &Path) -> Result<()> {
    copy_file(from, &folder.join(from.file_name().unwrap_or_default()))
}

/// Copies a folder with everything in it, except for files that this app did not finish. Other files
/// in the target stay. Fails at the first file that cannot be copied, also at a link.
pub fn copy_folder(from: &Path, to: &Path) -> Result<()> {
    let tried = || format!("copy {} to {}", from.display(), to.display());
    let kind = fs::symlink_metadata(from).map_err(Error::system(tried))?;
    if !kind.is_dir() {
        return copy_file(from, to);
    }
    // Before the target exists, because it can be inside of this folder.
    let names = names_in(from).map_err(Error::system(tried))?;
    refuse_link(to)
        .and_then(|()| fs::create_dir_all(to))
        .map_err(Error::system(tried))?;
    for name in names.iter().filter(|name| !is_unfinished(name)) {
        copy_folder(&from.join(name), &to.join(name))?;
    }
    Ok(())
}

/// Removes a file, or a folder with everything in it. It is no error if it does not exist. Of a
/// link, only the link itself is removed.
pub fn remove(path: &Path) -> Result<()> {
    // A program can still write into the folder, or have a file open that is already deleted.
    let can_go_away =
        |error: &io::Error| is_temporary(error) || error.kind() == io::ErrorKind::DirectoryNotEmpty;
    retry_for(LOCKED_AT_MOST, can_go_away, || {
        let kind = match fs::symlink_metadata(path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            kind => kind?.file_type(),
        };
        step(path)?;
        if kind.is_dir() {
            fs::remove_dir_all(path)
        } else if is_link_to_folder(kind) {
            fs::remove_dir(path)
        } else {
            fs::remove_file(path)
        }
    })
    .map_err(Error::system(|| format!("remove {}", path.display())))
}

/// Linux makes no difference between links to files and to folders.
#[cfg(not(windows))]
fn is_link_to_folder(_kind: fs::FileType) -> bool {
    false
}

#[cfg(windows)]
fn is_link_to_folder(kind: fs::FileType) -> bool {
    std::os::windows::fs::FileTypeExt::is_symlink_dir(&kind)
}

/// Whether this is a link to another place, and not a file or folder itself.
pub fn is_link(path: &Path) -> Result<bool> {
    fs::symlink_metadata(path)
        .map(|kind| kind.is_symlink())
        .map_err(Error::system(|| format!("look at {}", path.display())))
}

fn refuse_link(path: &Path) -> io::Result<()> {
    if fs::symlink_metadata(path).is_ok_and(|kind| kind.is_symlink()) {
        return Err(io::Error::other("it is a link"));
    }
    Ok(())
}

/// Windows says "access denied" for a folder, and then it would look as if rights were missing.
fn refuse_folder(path: &Path) -> io::Result<()> {
    if path.is_dir() {
        return Err(io::ErrorKind::IsADirectory.into());
    }
    Ok(())
}

/// The names of everything in a folder, in a fixed order.
pub fn names_in(folder: &Path) -> io::Result<Vec<OsString>> {
    let mut names = fs::read_dir(folder)?
        .map(|entry| entry.map(|entry| entry.file_name()))
        .collect::<io::Result<Vec<_>>>()?;
    names.sort();
    Ok(names)
}

// Patterns

/// What makes a path of a recipe stand for several files. `[` is not one of them, because folders can
/// have it in their names.
pub(crate) const WILDCARDS: [char; 2] = ['*', '?'];

/// Whether a path of a recipe stands for several files.
pub fn has_pattern(path: &str) -> bool {
    path.contains(WILDCARDS)
}

/// The folder that the files of a pattern are restored to.
pub fn pattern_folder(path: &str) -> String {
    let path = path.trim();
    let before = path.find(WILDCARDS).map_or(path, |at| &path[..at]);
    // Not `is_separator`: both count on Linux too, as in TcNo.
    if before.len() < path.len() && before.ends_with(['/', '\\']) {
        paths::clean(before)
    } else {
        paths::split(before).0
    }
}

/// The folder that the files of a pattern are saved in. `saved_as` comes from the recipe, such as
/// `Cache\`, and `account` is the folder of the saved account.
pub fn saved_pattern_folder(account: &str, saved_as: &str) -> String {
    let saved_as = saved_as.trim();
    let path = paths::join(account, &saved_as.replace('/', MAIN_SEPARATOR_STR));
    if saved_as.ends_with(['/', '\\']) {
        path
    } else {
        paths::split(&path).0
    }
}

/// The files and folders that fit a pattern, in a fixed order. `*` stands for any text and `?`
/// for one character. The case of letters counts. On Linux, `\` takes the meaning away from the
/// character behind it, as in TcNo.
///
/// Folders that cannot be read are left out, and so are folders that a pattern finds and that are
/// only links. Fails if there is nothing behind such a `\`.
pub fn find(pattern: &str) -> Result<Vec<PathBuf>> {
    let is_plain = |path: &str| {
        let path = &path[paths::volume_len(path)..];
        !has_pattern(path) && (WINDOWS || !path.contains('\\'))
    };
    if is_plain(pattern) {
        let path = PathBuf::from(pattern);
        let exists = fs::symlink_metadata(&path).is_ok();
        return Ok(if exists { vec![path] } else { Vec::new() });
    }
    let (folder, name) = paths::split(pattern);
    let name = NamePattern::parse(name)
        .ok_or_else(|| Error::unexpected(format!("not a valid pattern: {pattern}")))?;
    let folders = if is_plain(&folder) {
        vec![PathBuf::from(folder)]
    } else {
        let mut folders = find(&folder)?;
        folders.retain(|folder| refuse_link(folder).is_ok());
        folders
    };
    let mut found = Vec::new();
    for folder in folders {
        let names = names_in(&folder).unwrap_or_default();
        let fitting = names.iter().filter(|n| name.fits(&n.to_string_lossy()));
        found.extend(fitting.map(|name| {
            // `./a` is `a`.
            folder.strip_prefix(".").unwrap_or(&folder).join(name)
        }));
    }
    Ok(found)
}

/// Whether a name without separators fits a pattern, as in [`find`]. A pattern that is not valid fits
/// nothing.
pub fn name_fits(pattern: &str, name: &str) -> bool {
    NamePattern::parse(pattern).is_some_and(|pattern| pattern.fits(name))
}

struct NamePattern(Vec<Piece>);

enum Piece {
    Char(char),
    AnyChar,
    AnyText,
}

impl NamePattern {
    fn parse(pattern: &str) -> Option<Self> {
        let mut chars = pattern.chars();
        let mut pieces = Vec::new();
        while let Some(c) = chars.next() {
            pieces.push(match c {
                '*' => Piece::AnyText,
                '?' => Piece::AnyChar,
                '\\' if !WINDOWS => Piece::Char(chars.next()?),
                c => Piece::Char(c),
            });
        }
        Some(Self(pieces))
    }

    fn fits(&self, name: &str) -> bool {
        fits(&self.0, &name.chars().collect::<Vec<_>>())
    }
}

fn fits(pieces: &[Piece], name: &[char]) -> bool {
    let Some((piece, pieces)) = pieces.split_first() else {
        return name.is_empty();
    };
    if matches!(piece, Piece::AnyText) {
        return (0..=name.len()).any(|skipped| fits(pieces, &name[skipped..]));
    }
    let Some((&c, name)) = name.split_first() else {
        return false;
    };
    let fits_here = match piece {
        Piece::Char(wanted) => c == *wanted,
        Piece::AnyChar | Piece::AnyText => true,
    };
    fits_here && fits(pieces, name)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file that was changed on 2001-09-09.
    fn old_file(path: &Path, text: &str) -> SystemTime {
        let time = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        write(path, text.as_bytes()).unwrap();
        let file = OpenOptions::new().write(true).open(path).unwrap();
        file.set_modified(time).unwrap();
        time
    }

    fn changed(path: &Path) -> SystemTime {
        path.metadata().unwrap().modified().unwrap()
    }

    fn link(to: &Path, at: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(to, at).unwrap();
        #[cfg(windows)]
        if to.is_dir() {
            std::os::windows::fs::symlink_dir(to, at).unwrap();
        } else {
            std::os::windows::fs::symlink_file(to, at).unwrap();
        }
    }

    #[test]
    fn a_copy_keeps_the_time_of_the_file() {
        let folder = tempfile::tempdir().unwrap();
        let [saved, live] = ["saved", "live"].map(|name| folder.path().join(name));
        let time = old_file(&saved.join("a/login"), "old login");
        write(&live.join("a/login"), b"new login").unwrap();

        copy_folder(&saved, &live).unwrap();
        assert_eq!(read(&live.join("a/login")).unwrap(), b"old login");
        assert_eq!(changed(&live.join("a/login")), time);

        copy_file_into(&saved.join("a/login"), &live).unwrap();
        assert_eq!(changed(&live.join("login")), time);
    }

    #[test]
    fn a_failed_copy_changes_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let live = folder.path().join("login");
        write(&live, b"login").unwrap();
        for source in [folder.path().to_path_buf(), folder.path().join("missing")] {
            copy_file(&source, &live).unwrap_err();
        }
        assert_eq!(read(&live).unwrap(), b"login");

        replace(&live, |file| {
            file.write_all(b"half")?;
            Err(io::ErrorKind::StorageFull.into())
        })
        .unwrap_err();
        assert_eq!(names_in(folder.path()).unwrap(), ["login"]);
        assert_eq!(read(&live).unwrap(), b"login");

        // It cannot take the place of a folder. That does not count as missing rights.
        copy_file(&live, &folder.path().join("new/file")).unwrap();
        fs::create_dir(folder.path().join("new/folder")).unwrap();
        let taken = folder.path().join("new/folder");
        for result in [copy_file(&live, &taken), write(&taken, b"login")] {
            assert_eq!(result.unwrap_err().cause(), Some(Cause::Other));
        }
        assert_eq!(
            names_in(&folder.path().join("new")).unwrap(),
            ["file", "folder"]
        );
    }

    #[test]
    fn links_are_not_copied_and_not_written_through() {
        let folder = tempfile::tempdir().unwrap();
        let path = |name: &str| folder.path().join(name);
        write(&path("outside/file"), b"outside").unwrap();
        write(&path("saved/sub/file"), b"saved").unwrap();
        fs::create_dir(path("live")).unwrap();
        fs::create_dir(path("live2")).unwrap();
        link(&path("outside"), &path("live/sub"));
        link(&path("outside/file"), &path("live2/file"));

        assert!(is_link(&path("live/sub")).unwrap() && is_link(&path("live2/file")).unwrap());
        assert!(!is_link(&path("outside")).unwrap() && !is_link(&path("outside/file")).unwrap());
        copy_folder(&path("saved"), &path("live")).unwrap_err();
        copy_file(&path("saved/sub/file"), &path("live2/file")).unwrap_err();
        copy_folder(&path("live"), &path("copy")).unwrap_err();
        copy_folder(&path("live2"), &path("copy")).unwrap_err();
        assert_eq!(read(&path("outside/file")).unwrap(), b"outside");
        assert!(names_in(&path("copy")).unwrap().is_empty());
    }

    #[test]
    fn a_link_above_the_file_is_fine() {
        let folder = tempfile::tempdir().unwrap();
        let path = |name: &str| folder.path().join(name);
        write(&path("other disk/login"), b"login").unwrap();
        link(&path("other disk"), &path("launcher"));
        copy_file(&path("launcher/login"), &path("saved")).unwrap();
        copy_file(&path("saved"), &path("launcher/again")).unwrap();
        assert_eq!(read(&path("other disk/again")).unwrap(), b"login");
        let pattern = path("launcher").join("log*");
        assert_eq!(find(pattern.to_str().unwrap()).unwrap().len(), 1);
    }

    #[test]
    fn removing_a_link_leaves_its_target() {
        let folder = tempfile::tempdir().unwrap();
        let path = |name: &str| folder.path().join(name);
        write(&path("outside/file"), b"outside").unwrap();
        fs::create_dir(path("live")).unwrap();
        link(&path("outside"), &path("live/folder"));
        link(&path("outside/file"), &path("live/file"));
        link(&path("outside"), &path("alone"));
        link(&path("outside/file"), &path("alone too"));

        for name in ["live", "alone", "alone too"] {
            remove(&path(name)).unwrap();
        }
        assert_eq!(names_in(folder.path()).unwrap(), ["outside"]);
        assert_eq!(read(&path("outside/file")).unwrap(), b"outside");
    }

    #[test]
    fn a_pattern_does_not_lead_through_a_link() {
        let folder = tempfile::tempdir().unwrap();
        let path = |name: &str| folder.path().join(name);
        write(&path("outside/data_1"), b"").unwrap();
        write(&path("live/real/data_1"), b"").unwrap();
        link(&path("outside"), &path("live/link"));
        let pattern = path("live").join("*").join("data_*");
        let found = find(pattern.to_str().unwrap()).unwrap();
        assert_eq!(found, [path("live").join("real").join("data_1")]);
    }

    #[test]
    fn square_brackets_are_normal_characters() {
        assert!(!has_pattern(r"D:\[Games]\Steam"));
        assert_eq!(
            pattern_folder("/[Games]/Steam/*.vdf"),
            paths::clean("/[Games]/Steam")
        );

        let folder = tempfile::tempdir().unwrap();
        let path = |name: &str| {
            let names = name.split('/');
            names.fold(folder.path().to_owned(), |path, name| path.join(name))
        };
        // `G/a1` is what the first pattern finds in Go.
        for name in [
            "[Games]/a1",
            "[Games]/[a",
            "[Games]/b]",
            "[Games]/c",
            "G/a1",
        ] {
            write(&path(name), b"").unwrap();
        }
        for (pattern, expected) in [
            ("[Games]/a*", vec!["[Games]/a1"]),
            ("[Games]/[*", vec!["[Games]/[a"]),
            ("[Games]/?]", vec!["[Games]/b]"]),
            ("[Games]/[a-c]*", vec![]),
            ("[*]/c", vec!["[Games]/c"]),
            ("[Games]/[a", vec!["[Games]/[a"]),
        ] {
            let found = find(path(pattern).to_str().unwrap()).unwrap();
            let expected: Vec<_> = expected.into_iter().map(path).collect();
            assert_eq!(found, expected, "{pattern}");
        }
    }

    #[test]
    fn a_folder_that_is_not_finished_has_a_free_name() {
        let folder = tempfile::tempdir().unwrap();
        let database = folder.path().join("leveldb");
        let mut names = Vec::new();
        for _ in 0..3 {
            let new = unfinished_next_to(&database);
            assert!(is_unfinished(new.file_name().unwrap()));
            create_folder(&new).unwrap();
            names.push(new);
        }
        rename(&names[1], &database).unwrap();
        assert_eq!(unfinished_next_to(&database), names[1]);
        // The app's own files that are only aside have other names.
        assert!(!is_unfinished(".raswitcher-Cookies".as_ref()));
        assert!(!is_unfinished(".raswitcher-session-reset-0".as_ref()));
    }

    #[test]
    fn files_that_are_only_for_reading_are_removed_too() {
        let folder = tempfile::tempdir().unwrap();
        for name in ["a/b/file", "c"] {
            let path = folder.path().join(name);
            write(&path, b"").unwrap();
            let mut rights = path.metadata().unwrap().permissions();
            rights.set_readonly(true);
            fs::set_permissions(&path, rights).unwrap();
        }
        remove(&folder.path().join("a")).unwrap();
        remove(&folder.path().join("c")).unwrap();
        assert!(names_in(folder.path()).unwrap().is_empty());
    }

    #[test]
    fn a_short_lock_is_waited_for_and_a_long_one_is_not() {
        let locked = || io::Error::from(io::ErrorKind::ResourceBusy);
        let attempts = |at_most, needed| {
            let mut attempts = 0;
            let result = retry_for(
                at_most,
                |_| true,
                || {
                    attempts += 1;
                    if attempts < needed {
                        Err(locked())
                    } else {
                        Ok(())
                    }
                },
            );
            result.map(|()| attempts)
        };
        assert_eq!(attempts(Duration::from_secs(5), 7).unwrap(), 7);

        let start = Instant::now();
        attempts(Duration::from_millis(200), u32::MAX).unwrap_err();
        let waited = start.elapsed();
        assert!(waited >= Duration::from_millis(200) && waited < LOCKED_AT_MOST);
    }

    #[test]
    fn other_errors_are_not_repeated() {
        let mut attempts = 0;
        let result: io::Result<()> = retry(|| {
            attempts += 1;
            Err(io::ErrorKind::NotFound.into())
        });
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::NotFound);
        assert_eq!(attempts, 1);
    }

    #[cfg(unix)]
    #[test]
    fn only_the_user_can_read_a_new_file() {
        use std::os::unix::fs::PermissionsExt as _;
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("login");
        write(&file, b"login").unwrap();
        assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    }

    /// Opens a file like a program that lets nobody else in.
    #[cfg(windows)]
    fn lock(path: &Path) -> File {
        use std::os::windows::fs::OpenOptionsExt as _;
        OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(path)
            .unwrap()
    }

    #[cfg(windows)]
    #[test]
    fn a_file_that_another_program_has_open_is_tried_again() {
        type Step = fn(&Path, &Path) -> Result<()>;
        let steps: [(&str, Step); 4] = [
            ("read", |locked, _| read(locked).map(drop)),
            ("write", |locked, _| write(locked, b"new")),
            ("copy from", |locked, other| copy_file(locked, other)),
            ("copy to", |locked, other| copy_file(other, locked)),
        ];
        for (name, step) in steps {
            let folder = tempfile::tempdir().unwrap();
            let [locked, other] = ["locked", "other"].map(|name| folder.path().join(name));
            write(&locked, b"locked").unwrap();
            write(&other, b"other").unwrap();
            let lock = lock(&locked);
            let end = thread::spawn(move || {
                thread::sleep(Duration::from_millis(300));
                drop(lock);
            });
            let start = Instant::now();
            step(&locked, &other).unwrap_or_else(|error| panic!("{name}: {error}"));
            assert!(start.elapsed() >= Duration::from_millis(200), "{name}");
            end.join().unwrap();
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_folder_with_an_open_file_is_removed_later() {
        let folder = tempfile::tempdir().unwrap();
        let live = folder.path().join("live");
        write(&live.join("file"), b"").unwrap();
        let lock = lock(&live.join("file"));
        let end = thread::spawn(move || {
            thread::sleep(Duration::from_millis(300));
            drop(lock);
        });
        remove(&live).unwrap();
        assert!(!live.exists());
        end.join().unwrap();
    }
}
