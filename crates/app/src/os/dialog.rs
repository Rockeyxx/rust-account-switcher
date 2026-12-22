use std::path::PathBuf;

use raswitcher_core::error::Result;
use windows::{
    Win32::{
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoTaskMemFree, CoUninitialize,
        },
        UI::{
            Input::KeyboardAndMouse::GetActiveWindow,
            Shell::{
                Common::COMDLG_FILTERSPEC, FOS_DONTADDTORECENT, FOS_FILEMUSTEXIST,
                FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS,
                FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH,
            },
        },
    },
    core::HSTRING,
};

use super::{Wanted, failed};
use crate::texts;

/// Opens the dialog of Windows above the window and waits for it. Only the thread of the window may
/// call this. Nothing means that the user chose nothing.
pub fn choose(wanted: Wanted) -> Option<PathBuf> {
    let _com = Com::begin()?;
    let filter = match wanted {
        Wanted::Picture => Some((texts::PICTURES, "*.png;*.jpg;*.jpeg;*.webp;*.bmp;*.gif")),
        Wanted::Program => Some((texts::PROGRAMS, "*.exe")),
        Wanted::Folder => None,
    };
    show(filter).ok()
}

fn show(filter: Option<(&str, &str)>) -> Result<PathBuf> {
    // SAFETY: this thread has begun with COM. The texts of the filter live until after the call that
    // reads them, and the path belongs to this function until it is freed.
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)
            .map_err(failed("CoCreateInstance"))?;
        let mut options =
            FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_NOCHANGEDIR | FOS_DONTADDTORECENT;
        match filter {
            Some((name, endings)) => {
                options |= FOS_FILEMUSTEXIST;
                let (name, endings) = (HSTRING::from(name), HSTRING::from(endings));
                let filter = COMDLG_FILTERSPEC {
                    pszName: windows::core::PCWSTR(name.as_ptr()),
                    pszSpec: windows::core::PCWSTR(endings.as_ptr()),
                };
                dialog
                    .SetFileTypes(&[filter])
                    .map_err(failed("SetFileTypes"))?;
            }
            None => options |= FOS_PICKFOLDERS,
        }
        dialog.SetOptions(options).map_err(failed("SetOptions"))?;
        dialog
            .Show(Some(GetActiveWindow()))
            .map_err(failed("Show"))?;
        let chosen = dialog.GetResult().map_err(failed("GetResult"))?;
        let path = chosen
            .GetDisplayName(SIGDN_FILESYSPATH)
            .map_err(failed("GetDisplayName"))?;
        let file = PathBuf::from(HSTRING::from_wide(path.as_wide()).to_os_string());
        CoTaskMemFree(Some(path.0.cast_const().cast()));
        Ok(file)
    }
}

/// The dialogs belong to COM, which every thread has to begin with. Dropping it ends that.
struct Com;

impl Com {
    fn begin() -> Option<Self> {
        // SAFETY: nothing has to be alive, and each success is ended once.
        let begun = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        begun.is_ok().then_some(Self)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: it belongs to the successful call in `begin`.
        unsafe { CoUninitialize() };
    }
}
