//! Windows' protection of data for one user on one PC.

use ::windows::Win32::Foundation::{HLOCAL, LocalFree};
use ::windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use ::windows::core::PCWSTR;

use super::{Windows, failed};
use crate::error::{Error, Result};
use crate::os::Protection;

impl Protection for Windows {
    fn protect(&self, plain: &[u8]) -> Result<Vec<u8>> {
        let input = blob(plain)?;
        let mut output = Output::default();
        // SAFETY: the function reads as many bytes as `plain` has, and writes one address with its
        // length, which `Output` frees.
        unsafe {
            CryptProtectData(
                &input,
                PCWSTR::null(),
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output.0,
            )
        }
        .map_err(failed("CryptProtectData"))?;
        Ok(output.copy())
    }

    fn unprotect(&self, protected: &[u8]) -> Result<Vec<u8>> {
        let input = blob(protected)?;
        let mut output = Output::default();
        // SAFETY: as above.
        unsafe {
            CryptUnprotectData(
                &input,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output.0,
            )
        }
        .map_err(failed("CryptUnprotectData"))?;
        Ok(output.copy())
    }
}

/// The functions only read from it, although its type would let them write.
fn blob(data: &[u8]) -> Result<CRYPT_INTEGER_BLOB> {
    let size = data.len().try_into();
    Ok(CRYPT_INTEGER_BLOB {
        cbData: size.map_err(|_| Error::unexpected("too much data to protect"))?,
        pbData: data.as_ptr().cast_mut(),
    })
}

/// Data in the memory of Windows. It is overwritten before it is freed, because it can be a key.
#[derive(Default)]
struct Output(CRYPT_INTEGER_BLOB);

impl Output {
    fn copy(&self) -> Vec<u8> {
        if self.0.pbData.is_null() {
            return Vec::new();
        }
        // SAFETY: Windows has written the address and the length together.
        unsafe { std::slice::from_raw_parts(self.0.pbData, self.0.cbData as usize) }.to_vec()
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        if self.0.pbData.is_null() {
            return;
        }
        // SAFETY: as in `copy`. Nobody uses or frees the data after this.
        unsafe {
            for at in 0..self.0.cbData as usize {
                self.0.pbData.add(at).write_volatile(0);
            }
            LocalFree(Some(HLOCAL(self.0.pbData.cast())));
        }
    }
}
