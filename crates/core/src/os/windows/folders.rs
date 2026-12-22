//! The user's folders, as Windows names them.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};

use ::windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use ::windows::Win32::System::Com::CoTaskMemFree;
use ::windows::Win32::UI::Shell::{
    FOLDERID_CommonStartMenu, FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_LocalAppData,
    FOLDERID_Profile, FOLDERID_ProgramData, FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86,
    FOLDERID_PublicDesktop, FOLDERID_RoamingAppData, FOLDERID_StartMenu, KF_FLAG_DEFAULT,
    SHGetKnownFolderPath,
};

use super::{Wide, Windows, failed};
use crate::error::{Error, Result};
use crate::os::{Folder, Folders};

impl Folders for Windows {
    fn folder(&self, folder: Folder) -> Option<PathBuf> {
        let id = match folder {
            Folder::Home => FOLDERID_Profile,
            Folder::Roaming => FOLDERID_RoamingAppData,
            Folder::Local => FOLDERID_LocalAppData,
            Folder::ProgramData => FOLDERID_ProgramData,
            Folder::ProgramFiles => FOLDERID_ProgramFiles,
            Folder::ProgramFilesX86 => FOLDERID_ProgramFilesX86,
            Folder::Documents => FOLDERID_Documents,
            Folder::Desktop => FOLDERID_Desktop,
            Folder::PublicDesktop => FOLDERID_PublicDesktop,
            Folder::StartMenu => FOLDERID_StartMenu,
            Folder::CommonStartMenu => FOLDERID_CommonStartMenu,
        };
        // SAFETY: the function returns a text with a zero at its end, which the app has to free. It
        // is copied before that.
        unsafe {
            let text = SHGetKnownFolderPath(&id, KF_FLAG_DEFAULT, None).ok()?;
            let path = OsString::from_wide(text.as_wide());
            CoTaskMemFree(Some(text.0.cast()));
            Some(path.into())
        }
    }

    fn variable(&self, name: &str) -> Option<String> {
        // The function of the standard library panics with such a name.
        if name.is_empty() || name.contains(['=', '\0']) {
            return None;
        }
        std::env::var(name).ok()
    }

    fn free_space(&self, path: &Path) -> Result<u64> {
        // The folder itself may not exist yet.
        let folder = path
            .ancestors()
            .find(|folder| folder.is_dir())
            .ok_or_else(|| Error::unexpected("no folder on this disk exists"))?;
        let folder = Wide::new(folder)?;
        let mut free = 0;
        // SAFETY: the text lives until after the call, and the function writes one number.
        unsafe { GetDiskFreeSpaceExW(folder.ptr(), Some(&mut free), None, None) }
            .map_err(failed("GetDiskFreeSpace"))?;
        Ok(free)
    }
}
