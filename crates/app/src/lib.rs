//! The window of RASwitcher and everything around it.

#[cfg(feature = "demo")]
pub mod demo;
pub mod pictures;
pub mod texts;
pub mod views;
pub mod window;

/// The code that Slint makes from the files in `ui/`.
#[allow(clippy::all, unsafe_code)]
pub mod ui {
    slint::include_modules!();
}
