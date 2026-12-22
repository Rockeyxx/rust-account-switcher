use std::path::PathBuf;

use raswitcher_core::error::Result;

use super::Wanted;
use crate::{copies::Copies, start::Message};

/// Only Windows 11 rounds the corners of a window without a title bar.
pub fn round_corners(_: &slint::Window) -> bool {
    false
}

pub fn to_front(_: &slint::Window) {}

pub fn choose(_: Wanted) -> Option<PathBuf> {
    None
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
}

pub struct Held;

impl Held {
    pub fn listen(self, _: impl Fn(Message) -> bool + Send + 'static) -> Result<Listening> {
        Ok(Listening)
    }
}

pub struct Listening;
