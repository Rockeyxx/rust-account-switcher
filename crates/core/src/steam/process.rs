//! Closing and starting Steam.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::Duration;

use time::OffsetDateTime;

use super::root;
use crate::error::{Cause, Error, Problem, Result};
use crate::launcher::{Found, Progress, Step};
use crate::os::{Close, CloseMethod, Owner, Program, Start, System, running};
use crate::recipe::catalog::split_args;

/// Steam's Windows service is not among them. It needs administrator rights to stop, and it does
/// not touch the account list.
const NAMES: [&str; 3] = ["steam.exe", WINDOWS, "GameOverlayUI.exe"];
/// Draws Steam's windows.
const WINDOWS: &str = "steamwebhelper.exe";

/// A new Steam that hands over to the earlier one can be gone before anybody sees it.
const STARTS_AGAIN_AFTER: Duration = Duration::from_secs(5);
const APPEARS_WITHIN: Duration = Duration::from_secs(15);
const WATCHED_FOR: Duration = Duration::from_secs(15);
pub const PAUSE: Duration = Duration::from_millis(500);
/// How often in a row no Steam is found before it counts as gone. After its own update, Steam can
/// be away for a moment.
const GONE_AFTER: u32 = 2;
/// The same while Steam replaces its own files. It then starts itself again.
const GONE_IN_UPDATE_AFTER: u32 = 11;

pub fn names() -> Vec<String> {
    NAMES.map(Into::into).into()
}

/// The option that makes a running Steam close itself.
pub fn quit_args() -> Vec<String> {
    split_args(&root::recipe().extras.quit_args)
}

/// Steam's running programs, for all Windows users.
pub fn programs(system: &dyn System, steam: &Found) -> Result<Vec<Program>> {
    running(system, &names(), &steam.folder)
}

pub fn is_open(system: &dyn System, steam: &Found) -> Result<bool> {
    let programs = programs(system, steam)?;
    Ok(programs.iter().any(|program| program.owner == Owner::User))
}

/// Whether the Steam that was just started stays. One that hands over to an earlier Steam ends before
/// it draws a window.
pub fn has_windows(system: &dyn System, steam: &Found) -> Result<bool> {
    let programs = running(system, &[WINDOWS.into()], &steam.folder)?;
    Ok(programs.iter().any(|program| program.owner == Owner::User))
}

/// Tells the running Steam to start a game.
pub fn start_game(system: &dyn System, steam: &Found, number: u32) -> Result<()> {
    system.start(&Start {
        program: steam.program.clone(),
        args: vec![format!("steam://rungameid/{number}")],
        hidden: false,
    })
}

/// Closes Steam with its own command. After a normal close message it would only go to the tray.
pub fn close(system: &dyn System, steam: &Found, progress: &dyn Progress) -> Result<()> {
    if is_open(system, steam)? {
        wait_for_update(system, steam, progress)?;
    }
    // Another Windows user can have started it during a long update.
    let programs = programs(system, steam)?;
    if programs.iter().any(|p| p.owner == Owner::OtherUser) {
        return Err(Problem::OpenForOtherUser.into());
    }
    if programs.is_empty() {
        return Ok(());
    }
    let quit = Start {
        program: steam.program.clone(),
        args: quit_args(),
        hidden: true,
    };
    system.close(&Close {
        names: names(),
        folder: steam.folder.clone(),
        method: CloseMethod::Ask { quit: Some(quit) },
    })
}

/// Steam could be damaged if it is ended while it replaces its own files.
fn wait_for_update(system: &dyn System, steam: &Found, progress: &dyn Progress) -> Result<()> {
    let whole_log = UpdateLog::new(&steam.folder);
    if !whole_log.update_runs()? {
        return Ok(());
    }
    progress.step(Step::WaitingForUpdate);
    let mut missed = 0;
    loop {
        if progress.cancelled() {
            return Err(Error::Cancelled);
        }
        missed = if is_open(system, steam)? {
            0
        } else {
            missed + 1
        };
        if missed >= GONE_IN_UPDATE_AFTER || !whole_log.update_runs()? {
            break;
        }
        system.sleep(PAUSE);
    }
    progress.step(Step::Closing);
    Ok(())
}

/// What Steam writes about its own updates from some point on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateLog {
    path: PathBuf,
    from: u64,
}

impl UpdateLog {
    pub fn new(folder: &Path) -> Self {
        Self {
            path: folder.join("logs").join("bootstrap_log.txt"),
            from: 0,
        }
    }

    /// Only what Steam writes after this moment.
    pub fn from_now(folder: &Path) -> Result<Self> {
        let mut log = Self::new(folder);
        log.from = log.read()?.len() as u64;
        Ok(log)
    }

    /// Whether an update has begun and not ended.
    pub fn update_runs(&self) -> Result<bool> {
        let text = self.read()?;
        let last = String::from_utf8_lossy(&text)
            .lines()
            .rev()
            .find_map(|line| {
                if line.contains("Downloading update") {
                    Some(true)
                } else if line.contains("Update complete, launching") || line.contains("Shutdown") {
                    Some(false)
                } else {
                    None
                }
            });
        Ok(last.unwrap_or(false))
    }

    fn read(&self) -> Result<Vec<u8>> {
        let read = || {
            let mut file = File::open(&self.path)?;
            // A shorter file is a new one.
            if file.metadata()?.len() >= self.from {
                file.seek(SeekFrom::Start(self.from))?;
            }
            let mut text = Vec::new();
            file.read_to_end(&mut text).map(|_| text)
        };
        match read().map_err(Error::system(|| "read Steam's update log")) {
            Err(error) if error.cause() == Some(Cause::NotFound) => Ok(Vec::new()),
            text => text,
        }
    }
}

/// Starts Steam and waits until it runs.
pub fn start(system: &dyn System, steam: &Found, quietly: bool) -> Result<Watch> {
    let start = Start {
        program: steam.program.clone(),
        args: if quietly {
            vec!["-silent".into()]
        } else {
            vec![]
        },
        hidden: false,
    };
    system.start(&start)?;
    let started = system.now();
    let mut again = false;
    while !is_open(system, steam)? {
        let waited = system.now() - started;
        if waited >= APPEARS_WITHIN {
            return Err(Problem::DidNotStart.into());
        }
        if !again && waited >= STARTS_AGAIN_AFTER {
            again = true;
            system.start(&start)?;
        }
        system.sleep(PAUSE);
    }
    Ok(Watch::new(start, system.now() + WATCHED_FOR))
}

/// Looks after a Steam that was just started. If the earlier Steam has not ended completely, the
/// new one hands over to it and ends as well. A second start works then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Watch {
    start: Start,
    until: OffsetDateTime,
    /// How often in a row no Steam was found.
    missed: u32,
}

impl Watch {
    pub fn new(start: Start, until: OffsetDateTime) -> Self {
        Self {
            start,
            until,
            missed: 0,
        }
    }

    pub fn is_over(&self, now: OffsetDateTime) -> bool {
        now > self.until || self.missed >= GONE_AFTER
    }

    /// Starts Steam again if it is gone. After that the watch is over.
    pub fn look(&mut self, system: &dyn System, runs: bool) -> Result<()> {
        if self.is_over(system.now()) {
            return Ok(());
        }
        self.missed = if runs { 0 } else { self.missed + 1 };
        if self.missed >= GONE_AFTER {
            system.start(&self.start)?;
        }
        Ok(())
    }
}
