//! The system layer for Windows. Only this folder of `core` contains `unsafe` code.
//!
//! Errors keep the number of Windows, and their texts name only the function that failed, never a
//! path, an account or a value.
#![allow(unsafe_code)]

mod clock;
mod credential;
mod electron;
mod folders;
mod http;
mod launch;
mod package;
mod process;
mod protect;
mod registry;
mod restart;
mod service;
mod session;

use std::io;

use ::windows::Win32::Foundation::{CloseHandle, HANDLE};
use ::windows::core::{HRESULT, PCWSTR, PWSTR};

use crate::error::{Error, Result};

pub use restart::wait_for_end;

/// The real Windows. It keeps nothing, so every part of the app can have its own.
#[derive(Debug, Clone, Copy, Default)]
pub struct Windows;

/// Closes the handle when it is dropped.
struct Handle(HANDLE);

// SAFETY: a handle is a number that counts for the whole process, not for one thread.
unsafe impl Send for Handle {}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle was opened for this value, and nobody else closes it.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Use it as `.map_err(failed("OpenProcess"))`.
fn failed(tried: &'static str) -> impl FnOnce(::windows::core::Error) -> Error {
    move |error| Error::System {
        tried: tried.into(),
        source: io::Error::from_raw_os_error(number(error.code())),
    }
}

/// The number as `winerror.h` has it, such as 5. `windows` packs it into an `HRESULT`.
fn number(code: HRESULT) -> i32 {
    match code.0 as u32 {
        packed @ 0x8007_0000..=0x8007_ffff => (packed & 0xffff) as i32,
        _ => code.0,
    }
}

/// A text for Windows, with the zero at its end.
struct Wide(Vec<u16>);

impl Wide {
    /// Windows would cut the text at a zero in the middle, and then mean another key or file.
    fn new(text: impl AsRef<std::ffi::OsStr>) -> Result<Self> {
        use std::os::windows::ffi::OsStrExt;
        let mut wide: Vec<u16> = text.as_ref().encode_wide().collect();
        if wide.contains(&0) {
            return Err(Error::unexpected("a text for Windows with a zero in it"));
        }
        wide.push(0);
        Ok(Self(wide))
    }

    /// The pointer is good as long as this value lives.
    fn ptr(&self) -> PCWSTR {
        PCWSTR(self.0.as_ptr())
    }

    /// For the functions that may write into their input.
    fn ptr_mut(&mut self) -> PWSTR {
        PWSTR(self.0.as_mut_ptr())
    }

    /// An empty text counts as none.
    fn ptr_mut_or_null(&mut self) -> PWSTR {
        match self.0.len() {
            1 => PWSTR::null(),
            _ => self.ptr_mut(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_error_has_the_number_from_winerror_h() {
        assert_eq!(number(HRESULT(0x8007_0005_u32 as i32)), 5);
        assert_eq!(number(HRESULT(0x8007_02e4_u32 as i32)), 740);
        assert_eq!(
            number(HRESULT(0x8000_4005_u32 as i32)),
            0x8000_4005_u32 as i32
        );
    }

    #[test]
    fn a_zero_in_the_middle_is_refused() {
        assert!(Wide::new("Software\0\\Valve").is_err());
        assert_eq!(Wide::new("ab").unwrap().0, [97, 98, 0]);
    }
}
