//! Starts the app again as administrator.

use std::time::Duration;

use ::windows::Win32::Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT};
use ::windows::Win32::System::Threading::{
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, WaitForSingleObject,
};
use ::windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use super::launch::{command_line, open_with_windows};
use super::process::{file_of, open};
use super::{Wide, Windows};
use crate::error::{Error, Problem, Result};
use crate::os::Session;

/// Returns after Windows has started the new copy. The caller then ends the app, and the new copy
/// waits for that with [`wait_for_end`].
pub(super) fn restart_as_administrator(args: &[String]) -> Result<()> {
    if !Windows.can_elevate() {
        return Err(Problem::NotAnAdministrator.into());
    }
    let program = std::env::current_exe().map_err(Error::system(|| "find the app's own file"))?;
    let folder = program
        .parent()
        .ok_or_else(|| Error::unexpected("the app's own file has no folder"))?;
    open_with_windows(
        "runas",
        &Wide::new(&program)?,
        &Wide::new(command_line(args))?,
        &Wide::new(folder)?,
        SW_SHOWNORMAL,
    )
}

/// Waits until the old copy of the app has ended. Says whether that happened in time.
///
/// If the ID belongs to another program by now, the old copy has ended before.
pub fn wait_for_end(id: u32, at_most: Duration) -> Result<bool> {
    let Some(old) = open(id, PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION)? else {
        return Ok(true);
    };
    let own = std::env::current_exe().map_err(Error::system(|| "find the app's own file"))?;
    if file_of(&old).is_some_and(|file| file.file_name() != own.file_name()) {
        return Ok(true);
    }
    let time = at_most.as_millis().try_into().unwrap_or(u32::MAX - 1);
    // SAFETY: the handle is open and was opened with the right to wait.
    match unsafe { WaitForSingleObject(old.0, time) } {
        WAIT_OBJECT_0 => Ok(true),
        WAIT_TIMEOUT => Ok(false),
        _ => Err(Error::system(|| "wait for the old copy")(
            std::io::Error::last_os_error(),
        )),
    }
}
