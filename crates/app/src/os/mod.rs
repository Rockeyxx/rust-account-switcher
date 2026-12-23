//! What the app needs from Windows itself, besides the system layer of `core`. `other.rs` takes its
//! place on Linux.
//!
//! Slint does the rest: it moves and resizes the window, and it leaves out all animations if they
//! are turned off in Windows.

use std::{borrow::Cow, sync::Arc};

use raswitcher_core::{jobs::Jobs, os::System, settings::Settings};

use crate::real::Launchers;

pub mod autostart;
#[cfg(windows)]
#[allow(unsafe_code)]
mod dialog;
#[cfg(windows)]
#[allow(unsafe_code)]
mod frame;
#[cfg(not(windows))]
mod other;
#[cfg(windows)]
#[allow(unsafe_code)]
mod pipe;
pub mod task;
pub mod toast;

#[cfg(not(windows))]
pub use other::{
    Held, Listening, Pipe, choose, remove_daily_task, round_corners, show_toast, sync_daily_task,
    to_front,
};
#[cfg(windows)]
pub use {
    dialog::choose,
    frame::{round_corners, to_front},
    pipe::{Held, Listening, Pipe},
    task::{remove_daily_task, sync_daily_task},
    toast::show_toast,
};

/// Removes Windows' extended-length (`\\?\`) prefix while keeping UNC shares as `\\server\share`.
pub(super) fn strip_verbatim_prefix(path: &str) -> Cow<'_, str> {
    if let Some(rest) = path.strip_prefix(r"\\?\UNC\") {
        Cow::Owned(format!(r"\\{rest}"))
    } else if let Some(rest) = path.strip_prefix(r"\\?\") {
        Cow::Borrowed(rest)
    } else {
        Cow::Borrowed(path)
    }
}

/// The system layer of `core`, or nothing if this system has none yet.
pub fn system() -> Option<Arc<dyn System>> {
    None
}

/// All launchers that `core` can switch on this system, in the order of the window.
pub fn launchers(_: &Arc<dyn System>, _: &Jobs, _: &Settings) -> Launchers {
    vec![]
}

/// What the user looks for in a dialog of Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wanted {
    Picture,
    /// The `.exe` file of a launcher.
    Program,
    Folder,
}

/// Use it as `.map_err(failed("CreateFile"))`. The number is the one of `winerror.h`, such as 5.
#[cfg(windows)]
fn failed(
    tried: &'static str,
) -> impl FnOnce(windows::core::Error) -> raswitcher_core::error::Error {
    move |error| {
        let number = match error.code().0 as u32 {
            packed @ 0x8007_0000..=0x8007_ffff => (packed & 0xffff) as i32,
            _ => error.code().0,
        };
        raswitcher_core::error::Error::System {
            tried: tried.into(),
            source: std::io::Error::from_raw_os_error(number),
        }
    }
}

#[cfg(all(test, windows))]
#[allow(unsafe_code)]
pub(super) fn is_wine() -> bool {
    use windows::{
        Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress},
        core::{s, w},
    };
    // SAFETY: Queries whether ntdll exports Wine's version marker.
    unsafe {
        GetModuleHandleW(w!("ntdll.dll"))
            .ok()
            .and_then(|module| GetProcAddress(module, s!("wine_get_version")))
            .is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::strip_verbatim_prefix;

    #[test]
    fn strips_windows_verbatim_and_unc_prefixes() {
        assert_eq!(
            strip_verbatim_prefix(r"\\?\C:\Apps\a.exe"),
            r"C:\Apps\a.exe"
        );
        assert_eq!(
            strip_verbatim_prefix(r"\\?\UNC\server\share\a.exe"),
            r"\\server\share\a.exe"
        );
        assert_eq!(
            strip_verbatim_prefix(r"\\server\share\a.exe"),
            r"\\server\share\a.exe"
        );
        assert_eq!(strip_verbatim_prefix(r"C:\Apps\a.exe"), r"C:\Apps\a.exe");
    }
}
