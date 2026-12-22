//! Everything in RASwitcher that works without a window: the launchers, the saved accounts, the
//! settings and the system layer.

pub mod accounts;
pub mod dates;
pub mod error;
pub mod fsutil;
pub mod games;
pub mod import;
pub mod jobs;
pub mod journal;
pub mod launcher;
pub mod lnk;
pub mod log;
pub mod microsoft;
pub mod os;
pub mod paths;
pub mod picture;
pub mod recipe;
pub mod registry;
pub mod safe_delete;
pub mod settings;
pub mod steam;
pub mod switch;
pub mod vault;

/// The name that users see. The app's own folder has it too.
pub const APP_NAME: &str = "RASwitcher";
