//! What the app needs from Windows itself, besides the system layer of `core`. `other.rs` takes its
//! place on Linux.
//!
//! Slint does the rest: it moves and resizes the window, and it leaves out all animations if they
//! are turned off in Windows.

use std::sync::Arc;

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

#[cfg(not(windows))]
pub use other::{Held, Listening, Pipe, choose, round_corners, to_front};
#[cfg(windows)]
pub use {
    dialog::choose,
    frame::{round_corners, to_front},
    pipe::{Held, Listening, Pipe},
};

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
