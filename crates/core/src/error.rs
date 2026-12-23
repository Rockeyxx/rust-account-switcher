//! What can go wrong in a job: a problem that the display explains, or an error of the system.

use std::collections::BTreeSet;
use std::fmt;
use std::io;

use serde::{Deserialize, Serialize};

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug)]
pub enum Error {
    /// The job stops, and the display shows the title, sentence and buttons of this problem.
    Problem(Problem),
    /// The user has pressed Cancel.
    Cancelled,
    /// Windows or Linux refused something. The text says what was tried and can contain a path, so
    /// it never goes into the log.
    System { tried: String, source: io::Error },
    /// Something was read, but it is not what was expected. The text never goes into the log either.
    Unexpected(String),
}

/// What stops a job. `texts.rs` of the app holds the title, the sentence and the buttons of each.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Problem {
    GameRuns,
    /// The launcher has started this program, and it has a window open.
    ProgramOpen(String),
    FullScreen,
    /// A game runs, and Discord or Spotify is closed with keys that the game could notice.
    GameNoticesKeys,
    XboxGameRuns,
    /// These programs of the launcher still run. File names, such as `steam.exe`.
    DidNotClose(Vec<String>),
    /// A job for the Microsoft Store closes the Xbox app too, and these programs of it still run.
    XboxDidNotClose(Vec<String>),
    RunsAsAdministrator,
    /// A Windows service does not stop, or Windows does not let the app change files.
    NeedsAdministrator,
    /// The user said no when Windows asked for administrator rights.
    AdministratorRefused,
    /// The Windows account itself has no administrator rights.
    NotAnAdministrator,
    LauncherNotFound,
    LoginUnusable,
    /// Steam only: the user wants friends to see another status, and the app cannot set it.
    StatusNotSet,
    /// Windows does not know the Microsoft account any more.
    AccountUnknownToWindows,
    /// A file of the launcher and its backup cannot be read.
    AccountListUnreadable,
    DiskFull {
        /// Such as `C`.
        drive: String,
        needed: u64,
    },
    SwitchFailed,
    PreviousNotPutBack,
    DidNotStart,
    ServiceDidNotStart,
    /// The app was ended during the last job, and the launcher may have been used since.
    Interrupted,
    /// The same, but the launcher already shows the account from before that job. This is no failure,
    /// and nothing was changed.
    AlreadySignedIn,
    /// All Windows users share the login files, and another one has the launcher open.
    OpenForOtherUser,
    /// RASwitcher does a job for another Windows user.
    BusyForOtherUser,
    /// Somebody is signed in, but the app cannot read who it is.
    SignedInUnreadable,
    TcnoNotFound,
    TcnoEncrypted,
    UpdateNotDownloaded,
    /// It was downloaded and is genuine, but could not be written or started.
    UpdateNotInstalled,
    UpdateNotGenuine,
    PictureUnusable,
    /// `accounts.json` is damaged, and there is no good copy of it.
    AccountListLost,
    /// `settings.json` or `accounts.json` comes from a newer version of the app.
    DataFromNewerVersion,
}

impl Problem {
    /// Each name counts once, because an app can have many programs of the same name.
    pub fn did_not_close(programs: impl IntoIterator<Item = String>) -> Self {
        let names: BTreeSet<String> = programs.into_iter().collect();
        Self::DidNotClose(names.into_iter().collect())
    }

    /// The word for the log. It leaves out the name of a program.
    pub fn code(&self) -> &'static str {
        match self {
            Self::GameRuns => "GameRuns",
            Self::ProgramOpen(_) => "ProgramOpen",
            Self::FullScreen => "FullScreen",
            Self::GameNoticesKeys => "GameNoticesKeys",
            Self::XboxGameRuns => "XboxGameRuns",
            Self::DidNotClose(_) => "DidNotClose",
            Self::XboxDidNotClose(_) => "XboxDidNotClose",
            Self::RunsAsAdministrator => "RunsAsAdministrator",
            Self::NeedsAdministrator => "NeedsAdministrator",
            Self::AdministratorRefused => "AdministratorRefused",
            Self::NotAnAdministrator => "NotAnAdministrator",
            Self::LauncherNotFound => "LauncherNotFound",
            Self::LoginUnusable => "LoginUnusable",
            Self::StatusNotSet => "StatusNotSet",
            Self::AccountUnknownToWindows => "AccountUnknownToWindows",
            Self::AccountListUnreadable => "AccountListUnreadable",
            Self::DiskFull { .. } => "DiskFull",
            Self::SwitchFailed => "SwitchFailed",
            Self::PreviousNotPutBack => "PreviousNotPutBack",
            Self::DidNotStart => "DidNotStart",
            Self::ServiceDidNotStart => "ServiceDidNotStart",
            Self::Interrupted => "Interrupted",
            Self::AlreadySignedIn => "AlreadySignedIn",
            Self::OpenForOtherUser => "OpenForOtherUser",
            Self::BusyForOtherUser => "BusyForOtherUser",
            Self::SignedInUnreadable => "SignedInUnreadable",
            Self::TcnoNotFound => "TcnoNotFound",
            Self::TcnoEncrypted => "TcnoEncrypted",
            Self::UpdateNotDownloaded => "UpdateNotDownloaded",
            Self::UpdateNotInstalled => "UpdateNotInstalled",
            Self::UpdateNotGenuine => "UpdateNotGenuine",
            Self::PictureUnusable => "PictureUnusable",
            Self::AccountListLost => "AccountListLost",
            Self::DataFromNewerVersion => "DataFromNewerVersion",
        }
    }
}

/// What an error of the system means, whatever its text says. Windows writes its texts in the
/// language of the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    NotFound,
    /// Another program has the file open. It helps to try again.
    Locked,
    AccessDenied,
    /// The program that was started needs administrator rights.
    ElevationRequired,
    DiskFull,
    Other,
}

impl Error {
    /// Use it as `.map_err(Error::system(|| format!("read {path}")))`.
    pub fn system<T: Into<String>>(tried: impl FnOnce() -> T) -> impl FnOnce(io::Error) -> Self {
        |source| Self::System {
            tried: tried().into(),
            source,
        }
    }

    pub fn unexpected(what: impl Into<String>) -> Self {
        Self::Unexpected(what.into())
    }

    /// The number that the log gets. It is the one of the system, if there is one.
    pub fn os_code(&self) -> Option<i32> {
        match self {
            Self::System { source, .. } => source.raw_os_error(),
            Self::Problem(_) | Self::Cancelled | Self::Unexpected(_) => None,
        }
    }

    pub fn cause(&self) -> Option<Cause> {
        match self {
            Self::System { source, .. } => Some(Cause::of(source)),
            Self::Problem(_) | Self::Cancelled | Self::Unexpected(_) => None,
        }
    }

    /// The same error, or the question for administrator rights if they would help.
    pub fn or_needs_administrator(self) -> Self {
        match self.cause() {
            Some(Cause::AccessDenied | Cause::ElevationRequired) => {
                Problem::NeedsAdministrator.into()
            }
            _ => self,
        }
    }
}

impl Cause {
    pub fn of(error: &io::Error) -> Self {
        if let Some(code) = error.raw_os_error() {
            let cause = if cfg!(windows) {
                Self::of_windows(code)
            } else {
                Self::of_linux(code)
            };
            if cause != Self::Other {
                return cause;
            }
        }
        match error.kind() {
            io::ErrorKind::NotFound => Self::NotFound,
            io::ErrorKind::PermissionDenied => Self::AccessDenied,
            io::ErrorKind::ResourceBusy | io::ErrorKind::ExecutableFileBusy => Self::Locked,
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Self::DiskFull,
            _ => Self::Other,
        }
    }

    /// The numbers stand in `winerror.h`.
    fn of_windows(code: i32) -> Self {
        match code {
            // The last one is a service that does not exist.
            2 | 3 | 1060 => Self::NotFound,
            5 => Self::AccessDenied,
            32 | 33 => Self::Locked,
            39 | 112 => Self::DiskFull,
            740 => Self::ElevationRequired,
            _ => Self::Other,
        }
    }

    /// The numbers stand in `errno.h`.
    fn of_linux(code: i32) -> Self {
        match code {
            2 => Self::NotFound,
            1 | 13 => Self::AccessDenied,
            16 | 26 => Self::Locked,
            28 | 122 => Self::DiskFull,
            _ => Self::Other,
        }
    }
}

impl From<Problem> for Error {
    fn from(problem: Problem) -> Self {
        Self::Problem(problem)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Problem(problem) => write!(f, "{problem:?}"),
            Self::Cancelled => f.write_str("cancelled"),
            Self::System { tried, source } => write!(f, "{tried}: {source}"),
            Self::Unexpected(what) => f.write_str(what),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::System { source, .. } => Some(source),
            Self::Problem(_) | Self::Cancelled | Self::Unexpected(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_errors_are_known_by_number() {
        let causes = [2, 3, 1060, 5, 32, 33, 39, 112, 740, 87].map(Cause::of_windows);
        assert_eq!(
            causes,
            [
                Cause::NotFound,
                Cause::NotFound,
                Cause::NotFound,
                Cause::AccessDenied,
                Cause::Locked,
                Cause::Locked,
                Cause::DiskFull,
                Cause::DiskFull,
                Cause::ElevationRequired,
                Cause::Other,
            ]
        );
    }

    #[test]
    fn linux_errors_are_known_by_number() {
        let causes = [2, 1, 13, 16, 26, 28, 122, 22].map(Cause::of_linux);
        assert_eq!(
            causes,
            [
                Cause::NotFound,
                Cause::AccessDenied,
                Cause::AccessDenied,
                Cause::Locked,
                Cause::Locked,
                Cause::DiskFull,
                Cause::DiskFull,
                Cause::Other,
            ]
        );
    }

    #[test]
    fn a_real_error_of_the_system_has_a_cause_and_a_number() {
        let error = std::fs::read("/no such folder/file")
            .map_err(Error::system(|| "read the file"))
            .unwrap_err();
        assert_eq!(error.cause(), Some(Cause::NotFound));
        assert!(matches!(error.os_code(), Some(2 | 3)));
        assert!(error.to_string().starts_with("read the file: "));
    }

    #[test]
    fn only_missing_rights_ask_for_an_administrator() {
        let denied = |kind| Error::System {
            tried: "write".into(),
            source: io::Error::from(kind),
        };
        assert!(matches!(
            denied(io::ErrorKind::PermissionDenied).or_needs_administrator(),
            Error::Problem(Problem::NeedsAdministrator)
        ));
        assert!(matches!(
            denied(io::ErrorKind::NotFound).or_needs_administrator(),
            Error::System { .. }
        ));
        assert!(matches!(
            Error::from(Problem::DidNotStart).or_needs_administrator(),
            Error::Problem(Problem::DidNotStart)
        ));
    }
}
