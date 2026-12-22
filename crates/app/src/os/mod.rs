//! What the window needs from Windows itself. `other.rs` takes its place on Linux.
//!
//! Slint does the rest: it moves and resizes the window, and it leaves out all animations if they
//! are turned off in Windows.

#[cfg(windows)]
#[allow(unsafe_code)]
mod frame;
#[cfg(not(windows))]
mod other;

#[cfg(windows)]
pub use frame::round_corners;
#[cfg(not(windows))]
pub use other::round_corners;
