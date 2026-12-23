//! The system layer: programs, registry, services, credentials, protected data, Store packages, the
//! Windows session, folders, network and time.
//!
//! Every other part of `core` reaches the system only through [`System`]. Files are the exception:
//! the launchers' files are read and written with `std::fs`, in the folders that [`Folders`] names.
//! In tests, [`fake::Fake`] takes the place of Windows and the folders are temporary ones.

pub mod fake;
#[cfg(windows)]
pub mod windows;

use std::path::{Path, PathBuf};
use std::time::Duration;

use time::{OffsetDateTime, PrimitiveDateTime};

use crate::error::Result;

/// Everything that the app asks of the system.
pub trait System:
    Programs
    + Registry
    + Services
    + Credentials
    + Protection
    + Packages
    + Session
    + Folders
    + Network
    + Clock
    + Send
    + Sync
{
}

impl<T> System for T where
    T: Programs
        + Registry
        + Services
        + Credentials
        + Protection
        + Packages
        + Session
        + Folders
        + Network
        + Clock
        + Send
        + Sync
{
}

// Programs

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub id: u32,
    /// The program that started this one.
    pub parent: u32,
    /// File name, such as `steam.exe`.
    pub name: String,
    pub owner: Owner,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    /// It runs in the Windows session of the user.
    User,
    OtherUser,
    /// It is a Windows service, or part of Windows.
    System,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Start {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub hidden: bool,
}

/// How the programs of a launcher are ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CloseMethod {
    /// The launcher's own quit command if it has one, otherwise Windows' normal close message. The
    /// visible windows get it first. What still runs after that is ended.
    Ask { quit: Option<Start> },
    /// Ended at once, without a message.
    End,
    /// Discord and Spotify. `open` brings their window up, also from the tray, then they get
    /// Alt+F4. What still runs after 35 seconds is ended.
    AltF4 { open: Start },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Close {
    /// File names, such as `steam.exe`.
    pub names: Vec<String>,
    /// The folder of the launcher. See [`belongs_to`].
    pub folder: PathBuf,
    pub method: CloseMethod,
}

/// Other programs have these names too. They count only if their file is below the folder that
/// contains the launcher's own folder. The last two are in both Epic Games Launchers, and a PC can
/// have the old and the new one.
pub const GENERAL_NAMES: [&str; 5] = [
    "Launcher.exe",
    "Client.exe",
    "Fixer.exe",
    "EpicGamesLauncher.exe",
    "EpicWebHelper.exe",
];

pub trait Programs {
    fn programs(&self) -> Result<Vec<Program>>;
    /// The program's file. Nothing if the program has ended or Windows does not say.
    fn program_file(&self, id: u32) -> Option<PathBuf>;
    /// The title of a window of its own, also of a minimized one.
    fn window_title(&self, id: u32) -> Option<String>;
    /// Whether the app would need administrator rights to end this program.
    fn needs_administrator_to_end(&self, id: u32) -> bool;
    /// Ends these programs and what they have started, for this Windows user only. It is no error
    /// if none of them runs.
    ///
    /// Fails with `DidNotClose` or `RunsAsAdministrator`.
    fn close(&self, close: &Close) -> Result<()>;
    /// Starts a program with the user's normal rights, also when the app itself runs as
    /// administrator. If the program needs administrator rights, Windows asks the user.
    fn start(&self, start: &Start) -> Result<()>;
}

/// Whether a running program is one of the launcher's.
///
/// `file` is asked only for the names that other programs have too.
pub fn belongs_to(
    program: &Program,
    names: &[String],
    folder: &Path,
    file: impl FnOnce() -> Option<PathBuf>,
) -> bool {
    if !names.iter().any(|n| n.eq_ignore_ascii_case(&program.name)) {
        return false;
    }
    let general = GENERAL_NAMES
        .iter()
        .any(|n| n.eq_ignore_ascii_case(&program.name));
    if !general {
        return true;
    }
    let around = folder.parent().unwrap_or(folder);
    file().is_some_and(|file| is_below(&file, around))
}

/// Whether `path` is inside `folder`. Windows ignores the case of letters, so this does as well.
fn is_below(path: &Path, folder: &Path) -> bool {
    let parts = |p: &Path| -> Vec<String> {
        p.components()
            .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
            .collect()
    };
    let (path, folder) = (parts(path), parts(folder));
    path.len() > folder.len() && path.starts_with(&folder)
}

/// The running programs of a launcher, for all Windows users.
pub fn running(
    system: &(impl Programs + ?Sized),
    names: &[String],
    folder: &Path,
) -> Result<Vec<Program>> {
    let mut programs = system.programs()?;
    programs.retain(|p| belongs_to(p, names, folder, || system.program_file(p.id)));
    Ok(programs)
}

// Registry

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Hive {
    ClassesRoot,
    CurrentConfig,
    CurrentUser,
    LocalMachine,
    Users,
}

/// Such as `HKEY_CURRENT_USER` and `Software\Valve\Steam`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    pub hive: Hive,
    pub path: String,
}

impl Key {
    pub fn new(hive: Hive, path: impl Into<String>) -> Self {
        Self {
            hive,
            path: path.into(),
        }
    }
}

/// A registry value with its type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Text(String),
    /// Text with placeholders such as `%AppData%`.
    ExpandText(String),
    Texts(Vec<String>),
    Binary(Vec<u8>),
    Dword(u32),
    Qword(u64),
    /// A type that no launcher uses so far, kept as it is.
    Other {
        kind: u32,
        data: Vec<u8>,
    },
}

/// Keys and names are found whatever the case of their letters. The empty name is the default
/// value of a key.
pub trait Registry {
    fn value(&self, key: &Key, name: &str) -> Result<Option<Value>>;
    /// All values of a key, or nothing if the key does not exist.
    fn values(&self, key: &Key) -> Result<Option<Vec<(String, Value)>>>;
    /// The names of the keys directly below this one. None if the key does not exist.
    fn keys_below(&self, key: &Key) -> Result<Vec<String>>;
    /// Creates the key if it is missing.
    fn set_value(&self, key: &Key, name: &str, value: &Value) -> Result<()>;
    /// It is no error if the value does not exist.
    fn delete_value(&self, key: &Key, name: &str) -> Result<()>;
    /// Deletes the key with everything below it. It is no error if the key does not exist.
    fn delete_key(&self, key: &Key) -> Result<()>;
}

// Services

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceState {
    Missing,
    Stopped,
    /// It is starting or stopping.
    Changing,
    Running,
}

pub trait Services {
    fn service(&self, name: &str) -> Result<ServiceState>;
    /// Asks the service to stop. It does not wait for that.
    fn stop_service(&self, name: &str) -> Result<()>;
    /// Asks the service to start. It does not wait for that.
    fn start_service(&self, name: &str) -> Result<()>;
}

// Credentials and protected data

/// An entry of the Windows Credential Manager.
#[derive(Clone, PartialEq, Eq)]
pub struct Credential {
    pub target: String,
    pub user: String,
    pub alias: String,
    pub comment: String,
    /// How long Windows keeps it, from 1 to 3.
    pub persist: u32,
    pub secret: Vec<u8>,
}

impl std::fmt::Debug for Credential {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Credential(hidden)")
    }
}

pub trait Credentials {
    /// The credentials of this target. There can be a second one with the older form of the name.
    fn credentials(&self, target: &str) -> Result<Vec<Credential>>;
    fn write_credential(&self, credential: &Credential) -> Result<()>;
    /// It is no error if the credential does not exist.
    fn delete_credential(&self, target: &str) -> Result<()>;
}

/// Data that only the same Windows user on the same PC can open again.
pub trait Protection {
    fn protect(&self, plain: &[u8]) -> Result<Vec<u8>>;
    fn unprotect(&self, protected: &[u8]) -> Result<Vec<u8>>;
}

// Store packages

pub trait Packages {
    /// The folder of an installed Store package, by its family name, such as
    /// `Microsoft.GamingApp_8wekyb3d8bbwe`.
    fn package_folder(&self, family: &str) -> Option<PathBuf>;
    /// The family name of the Store package that a running program belongs to.
    fn package_of(&self, program: u32) -> Option<String>;
    /// Ends every program of these packages and what they have started, for this Windows user only.
    /// A program of another package stays, also if it has the same name.
    ///
    /// Fails with `DidNotClose` or `RunsAsAdministrator`.
    fn end_packages(&self, families: &[&str]) -> Result<()>;
    /// Opens an app of an installed package.
    fn open_package(&self, family: &str) -> Result<()>;
}

// Session

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Normal,
    /// A program fills the whole screen.
    Full,
    Locked,
}

pub trait Session {
    fn screen(&self) -> Screen;
    /// The time since the last key press or mouse movement.
    fn idle_for(&self) -> Duration;
    /// The ID of the Windows user.
    fn user_id(&self) -> Result<String>;
    /// Whether the app itself runs with administrator rights.
    fn is_elevated(&self) -> bool;
    /// Whether this Windows account could get administrator rights.
    fn can_elevate(&self) -> bool;
    /// Starts the app again with administrator rights and with these start options. Fails with
    /// `AdministratorRefused` or `NotAnAdministrator`.
    fn restart_as_administrator(&self, args: &[String]) -> Result<()>;
    /// Takes the lock that only one copy on the whole PC can hold. The PC also stays awake until the
    /// guard is dropped. Nothing means that another copy holds the lock.
    fn begin_job(&self) -> Result<Option<Box<dyn JobGuard>>>;
}

/// The lock for the time of one job. Dropping it gives the lock back.
pub trait JobGuard: Send {}

// Folders

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Folder {
    Home,
    /// `%AppData%`
    Roaming,
    /// `%LocalAppData%`
    Local,
    ProgramData,
    ProgramFiles,
    ProgramFilesX86,
    Documents,
    Desktop,
    PublicDesktop,
    StartMenu,
    /// The Start menu entries that all users see.
    CommonStartMenu,
}

pub trait Folders {
    /// Where the system says that this folder is, also when OneDrive or the user has moved it.
    fn folder(&self, folder: Folder) -> Option<PathBuf>;
    /// A variable of the environment, such as `SystemRoot`.
    fn variable(&self, name: &str) -> Option<String>;
    /// Free bytes on the disk that holds this path.
    fn free_space(&self, path: &Path) -> Result<u64>;
}

// Network

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request<'a> {
    pub url: &'a str,
    /// The servers that may answer, also after a redirect. `*.` at the beginning stands for one or
    /// more parts of a name.
    pub hosts: &'a [&'a str],
    pub max_bytes: u64,
    pub max_time: Duration,
}

pub trait Network {
    fn is_online(&self) -> bool;
    /// Loads a file over https. Any answer but success is an error.
    fn get(&self, request: &Request<'_>) -> Result<Vec<u8>>;
    /// Asks a program on this PC over https at `127.0.0.1`, such as the Riot Client. Its certificate
    /// is not checked, and no proxy or redirect is used.
    fn get_local(
        &self,
        port: u16,
        path: &str,
        user: &str,
        password: &str,
        max_time: Duration,
    ) -> Result<Vec<u8>>;
}

// Time

pub trait Clock {
    /// The time in UTC.
    fn now(&self) -> OffsetDateTime;
    /// Turns a local time from a log into UTC, with the time zone that counted at that moment.
    fn local_to_utc(&self, local: PrimitiveDateTime) -> OffsetDateTime;
    /// The other way round, for "Today" and "Yesterday".
    fn utc_to_local(&self, utc: OffsetDateTime) -> PrimitiveDateTime;
    fn sleep(&self, time: Duration);
}

/// Asks again and again until something has happened or the time is over.
pub fn wait_until(
    clock: &(impl Clock + ?Sized),
    at_most: Duration,
    mut happened: impl FnMut() -> Result<bool>,
) -> Result<bool> {
    const PAUSE: Duration = Duration::from_millis(100);
    let end = clock.now() + at_most;
    loop {
        if happened()? {
            return Ok(true);
        }
        if clock.now() >= end {
            return Ok(false);
        }
        clock.sleep(PAUSE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(name: &str) -> Program {
        Program {
            id: 1,
            parent: 0,
            name: name.into(),
            owner: Owner::User,
        }
    }

    #[test]
    fn a_name_of_its_own_is_enough() {
        let names = ["steam.exe".to_string()];
        let found = belongs_to(&program("Steam.exe"), &names, Path::new("/steam"), || {
            panic!("the file is not needed")
        });
        assert!(found);
        assert!(!belongs_to(
            &program("other.exe"),
            &names,
            Path::new("/steam"),
            || None
        ));
    }

    #[test]
    fn a_general_name_needs_the_right_folder() {
        let names = ["Launcher.exe".to_string()];
        let folder = Path::new("/apps/Rockstar Games/Launcher");
        let at = |file: &str| {
            let file = PathBuf::from(file);
            belongs_to(&program("Launcher.exe"), &names, folder, || Some(file))
        };
        assert!(at("/apps/Rockstar Games/Launcher/Launcher.exe"));
        assert!(at("/apps/rockstar games/Social Club/Launcher.exe"));
        assert!(!at("/apps/Rockstar Games Tools/Launcher.exe"));
        assert!(!at("/apps/Other/Launcher.exe"));
        assert!(!belongs_to(
            &program("Launcher.exe"),
            &names,
            folder,
            || { None }
        ));
    }

    #[test]
    fn the_two_epic_launchers_are_not_taken_for_each_other() {
        let names = ["EpicGamesLauncher.exe".to_string()];
        let new = Path::new("/user/Epic Games/Launcher");
        let old = Path::new("/programs/Epic Games/Launcher/Portal/Binaries/Win32");
        for (running, other) in [(new, old), (old, new)] {
            let file = || Some(running.join("EpicGamesLauncher.exe"));
            let program = program("EpicGamesLauncher.exe");
            assert!(belongs_to(&program, &names, running, file));
            assert!(!belongs_to(&program, &names, other, file));
        }
    }

    #[test]
    fn waiting_ends_when_it_happened_or_when_the_time_is_over() {
        let clock = fake::Fake::new("/unused");
        let start = clock.now();
        let mut asked = 0;
        let happened = wait_until(&clock, Duration::from_secs(5), || {
            asked += 1;
            Ok(asked == 3)
        });
        assert!(happened.unwrap());
        assert_eq!(clock.now() - start, Duration::from_millis(200));

        let start = clock.now();
        assert!(!wait_until(&clock, Duration::from_secs(5), || Ok(false)).unwrap());
        assert_eq!(clock.now() - start, Duration::from_secs(5));
    }
}
