use std::{
    fs::File,
    path::{Path, PathBuf},
    time::Duration,
};

use raswitcher_core::error::{Error, Result};

use super::{
    Wanted,
    task::TaskError,
    toast::{Toast, ToastError},
};
use crate::{copies::Copies, start::Message};

/// Only Windows 11 rounds the corners of a window without a title bar.
pub fn round_corners(_: &slint::Window) -> bool {
    false
}

pub fn to_front(_: &slint::Window) {}

pub fn choose(_: Wanted) -> Option<PathBuf> {
    None
}

/// Notifications are shown only on Windows.
pub fn show_toast(_: &Toast<'_>) -> Result<(), ToastError> {
    Ok(())
}

/// The daily check task exists only on Windows.
pub fn sync_daily_task(_: bool) -> Result<(), TaskError> {
    Ok(())
}

/// The daily check task exists only on Windows.
pub fn remove_daily_task() -> Result<(), TaskError> {
    Ok(())
}

/// Opens a file and returns its path without links. Linux cannot keep other programs away from it.
pub fn hold(path: &Path) -> Result<(File, PathBuf)> {
    File::open(path)
        .and_then(|file| Ok((file, path.canonicalize()?)))
        .map_err(Error::system(|| "hold a file"))
}

/// Every copy is the only one here.
pub struct Pipe;

impl Pipe {
    pub fn of(_: &str) -> Self {
        Self
    }
}

impl Copies for Pipe {
    type Place = Held;

    fn take(&self) -> Result<Option<Held>> {
        Ok(Some(Held))
    }

    fn tell(&self, _: &Message) -> Result<()> {
        Ok(())
    }

    fn wait_for_end(&self, _: u32, _: Duration) -> Result<bool> {
        Ok(true)
    }
}

pub struct Held;

impl Held {
    pub fn listen(self, _: impl Fn(Message) -> bool + Send + 'static) -> Result<Listening> {
        Ok(Listening)
    }
}

pub struct Listening;
