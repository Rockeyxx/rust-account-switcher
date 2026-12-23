//! What the app needs from Windows itself, besides the system layer of `core`. `other.rs` takes its
//! place on Linux.
//!
//! Slint does the rest: it moves and resizes the window, and it leaves out all animations if they
//! are turned off in Windows.

use std::{borrow::Cow, collections::BTreeMap, sync::Arc};

use raswitcher_core::{
    error::Result,
    jobs::Jobs,
    launcher::{KEYS, Launcher},
    log::Detail,
    microsoft::{Store, Xbox},
    os::System,
    recipe::{RecipeLauncher, install::Search},
    settings::Settings,
    steam::Steam,
};

use crate::real::{Launchers, STEAM};

pub mod autostart;
#[cfg(windows)]
#[allow(unsafe_code)]
mod dialog;
#[cfg(windows)]
#[allow(unsafe_code)]
mod frame;
#[cfg(windows)]
#[allow(unsafe_code)]
mod hold;
#[cfg(not(windows))]
mod other;
#[cfg(windows)]
#[allow(unsafe_code)]
mod pipe;
pub mod task;
pub mod toast;

#[cfg(not(windows))]
pub use other::{
    Held, Listening, Pipe, choose, hold, remove_daily_task, round_corners, show_toast,
    sync_daily_task, to_front,
};
#[cfg(windows)]
pub use {
    dialog::choose,
    frame::{round_corners, to_front},
    hold::hold,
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
    #[cfg(windows)]
    return Some(Arc::new(raswitcher_core::os::windows::Windows));
    #[cfg(not(windows))]
    None
}

/// All launchers that `core` can switch, in the order of the window: Steam and then the others by
/// their names, with the two of Microsoft at the end. One that cannot be made is left out.
pub fn launchers(system: &Arc<dyn System>, jobs: &Jobs, settings: &Settings) -> Launchers {
    let chosen = settings.launchers.iter();
    let chosen: BTreeMap<_, _> = chosen
        .filter_map(|(key, launcher)| Some((key.clone(), launcher.program.clone()?)))
        .collect();
    let of_steam = chosen.get(STEAM).cloned();
    let search = Arc::new(Search::new(chosen));
    let make = |key: &'static str| -> Result<Box<dyn Launcher>> {
        let system = Arc::clone(system);
        Ok(match key {
            STEAM => Box::new(Steam::new(system, jobs.folder(), of_steam.clone())),
            "Xbox" => Box::new(Xbox::new(system)),
            "Microsoft Store" => Box::new(Store::new(system, jobs.folder())),
            _ => {
                let vault = jobs.vault.clone();
                Box::new(RecipeLauncher::new(
                    key,
                    system,
                    vault,
                    Arc::clone(&search),
                    jobs.pictures.clone(),
                )?)
            }
        })
    };
    let others = KEYS.into_iter().filter(|key| *key != STEAM);
    let made = [STEAM].into_iter().chain(others).filter_map(|key| {
        make(key)
            .inspect_err(|error| {
                let details = [("launcher", Detail::launcher(key)), ("code", error.into())];
                jobs.log.write(system.now(), "left_out", &details);
            })
            .ok()
    });
    made.collect()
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
