//! The window of RASwitcher and everything around it.

pub mod clock;
#[cfg(feature = "demo")]
pub mod demo;
pub mod desk;
pub mod os;
pub mod pictures;
pub mod start;
pub mod texts;
pub mod views;
pub mod window;
pub mod worker;

/// The code that Slint makes from the files in `ui/`.
#[allow(clippy::all, unsafe_code)]
pub mod ui {
    slint::include_modules!();
}
