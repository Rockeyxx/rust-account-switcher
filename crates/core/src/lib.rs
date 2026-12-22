//! Everything in RASwitcher that works without a window: the launchers, the saved accounts, the
//! settings and the system layer.

pub mod accounts;
pub mod dates;
pub mod error;
pub mod fsutil;
pub mod games;
pub mod journal;
pub mod launcher;
pub mod log;
pub mod os;
pub mod paths;
pub mod picture;
pub mod recipe;

/// The name that users see. The app's own folder has it too.
pub const APP_NAME: &str = "RASwitcher";
