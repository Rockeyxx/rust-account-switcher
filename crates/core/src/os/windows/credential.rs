//! Reads and writes entries of the Windows Credential Manager. The secrets never reach a log or an
//! error.

use ::windows::Win32::Foundation::ERROR_NOT_FOUND;
use ::windows::Win32::Security::Credentials::{
    CRED_PERSIST, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW, CredWriteW,
};
use ::windows::core::PWSTR;

use super::{Wide, Windows, failed, number};
use crate::error::{Error, Result};
use crate::os::{Credential, Credentials};

/// Epic Games and others also use a target with this in front of it.
const OLDER: &str = "LegacyGeneric:target=";

impl Credentials for Windows {
    fn credentials(&self, target: &str) -> Result<Vec<Credential>> {
        let mut found: Vec<Credential> = Vec::new();
        for target in [target.to_owned(), format!("{OLDER}{target}")] {
            if let Some(credential) = read(&target)?
                // Windows can answer both questions with the same entry.
                && !found.iter().any(|c| same(&c.target, &credential.target))
            {
                found.push(credential);
            }
        }
        Ok(found)
    }

    fn write_credential(&self, credential: &Credential) -> Result<()> {
        let mut target = Wide::new(&credential.target)?;
        let mut user = Wide::new(&credential.user)?;
        let mut alias = Wide::new(&credential.alias)?;
        let mut comment = Wide::new(&credential.comment)?;
        let secret = &credential.secret;
        let size = secret.len().try_into();
        let entry = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: target.ptr_mut(),
            Comment: comment.ptr_mut_or_null(),
            CredentialBlobSize: size.map_err(|_| Error::unexpected("the secret is too long"))?,
            CredentialBlob: secret.as_ptr().cast_mut(),
            Persist: CRED_PERSIST(credential.persist),
            TargetAlias: alias.ptr_mut_or_null(),
            UserName: user.ptr_mut_or_null(),
            ..Default::default()
        };
        // SAFETY: all texts and the secret live until after the call. The function only reads them,
        // also where its type says that it could write.
        unsafe { CredWriteW(&entry, 0) }.map_err(failed("CredWrite"))
    }

    fn delete_credential(&self, target: &str) -> Result<()> {
        let target = Wide::new(target)?;
        // SAFETY: the text lives until after the call.
        let result = unsafe { CredDeleteW(target.ptr(), CRED_TYPE_GENERIC, None) };
        unless_missing(result, "CredDelete").map(drop)
    }
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

fn unless_missing(result: ::windows::core::Result<()>, tried: &'static str) -> Result<Option<()>> {
    match result {
        Ok(()) => Ok(Some(())),
        Err(error) if number(error.code()) == ERROR_NOT_FOUND.0 as i32 => Ok(None),
        Err(error) => Err(failed(tried)(error)),
    }
}

fn read(target: &str) -> Result<Option<Credential>> {
    let target = Wide::new(target)?;
    let mut entry: *mut CREDENTIALW = std::ptr::null_mut();
    // SAFETY: the text lives until after the call, and the function writes one address.
    let result = unsafe { CredReadW(target.ptr(), CRED_TYPE_GENERIC, None, &mut entry) };
    if unless_missing(result, "CredRead")?.is_none() {
        return Ok(None);
    }
    let entry = Entry(entry);
    // SAFETY: after a success, the address names one entry, which stays until it is freed.
    unsafe { entry.copy() }.map(Some)
}

/// An entry in the memory of Windows.
struct Entry(*mut CREDENTIALW);

impl Entry {
    /// # Safety
    ///
    /// The address has to come from `CredReadW`.
    unsafe fn copy(&self) -> Result<Credential> {
        // SAFETY: the caller says that the address is good, and Windows fills in all fields. A text
        // that is not there has no address.
        unsafe {
            let entry = &*self.0;
            let text = |text: PWSTR| match text.is_null() {
                true => Ok(String::new()),
                false => text
                    .to_string()
                    .map_err(|_| Error::unexpected("a credential has a text that is not valid")),
            };
            Ok(Credential {
                target: text(entry.TargetName)?,
                user: text(entry.UserName)?,
                alias: text(entry.TargetAlias)?,
                comment: text(entry.Comment)?,
                persist: entry.Persist.0,
                secret: match entry.CredentialBlob.is_null() {
                    true => Vec::new(),
                    false => std::slice::from_raw_parts(
                        entry.CredentialBlob,
                        entry.CredentialBlobSize as usize,
                    )
                    .to_vec(),
                },
            })
        }
    }
}

impl Drop for Entry {
    fn drop(&mut self) {
        // SAFETY: the entry came from `CredReadW`, and nobody else frees it.
        unsafe { CredFree(self.0.cast()) };
    }
}
