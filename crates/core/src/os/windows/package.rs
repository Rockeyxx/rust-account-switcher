//! Store packages: whether one is installed, which programs belong to it, and opening its app.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

use ::windows::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
use ::windows::Win32::Storage::Packaging::Appx::{
    _PACKAGE_INFO_REFERENCE, ClosePackageInfo, GetPackageApplicationIds, GetPackageFamilyName,
    GetPackagePathByFullName, GetPackagesByPackageFamily, OpenPackageInfoByFullName,
};
use ::windows::Win32::System::Threading::PROCESS_QUERY_LIMITED_INFORMATION;
use ::windows::core::{PCWSTR, PWSTR, WIN32_ERROR};

use super::process::open;
use super::{Handle, Wide, Windows, failed};
use crate::error::{Error, Result};
use crate::os::{Folders, Packages, Programs, Start};

impl Packages for Windows {
    fn package_folder(&self, family: &str) -> Option<PathBuf> {
        let mut names = full_names(family).ok()?.into_iter();
        names.find_map(|name| folder_of(&name))
    }

    fn package_of(&self, program: u32) -> Option<String> {
        family_of(&open(program, PROCESS_QUERY_LIMITED_INFORMATION).ok()??)
    }

    fn end_packages(&self, families: &[&str]) -> Result<()> {
        super::process::end(|program| {
            let family = family_of(program);
            family.is_some_and(|family| families.iter().any(|f| f.eq_ignore_ascii_case(&family)))
        })
    }

    /// The desktop opens it, so it gets the user's normal rights.
    fn open_package(&self, family: &str) -> Result<()> {
        let names = full_names(family)?;
        let name = names.first().ok_or_else(|| Error::System {
            tried: "open a Store package".into(),
            source: std::io::ErrorKind::NotFound.into(),
        })?;
        let app = first_app(name)?;
        let windows = self.variable("SystemRoot").map(PathBuf::from);
        let windows = windows.ok_or_else(|| Error::unexpected("the folder of Windows"))?;
        self.start(&Start {
            program: windows.join("explorer.exe"),
            args: vec![format!(r"shell:AppsFolder\{app}")],
            hidden: false,
        })
    }
}

fn family_of(program: &Handle) -> Option<String> {
    // SAFETY: `filled` passes a buffer with its length, and the handle is open.
    let family = filled("GetPackageFamilyName", |length, buffer| unsafe {
        GetPackageFamilyName(program.0, length, buffer)
    });
    String::from_utf16(first(&family.ok()?)).ok()
}

/// Calls a function twice: it first says how much it wants to write.
fn filled(
    tried: &'static str,
    mut call: impl FnMut(*mut u32, Option<PWSTR>) -> WIN32_ERROR,
) -> Result<Vec<u16>> {
    let mut length = 0;
    match call(&mut length, None) {
        ERROR_INSUFFICIENT_BUFFER => {}
        // It has nothing to write.
        result => return result.ok().map_err(failed(tried)).map(|()| Vec::new()),
    }
    let mut buffer = vec![0_u16; length as usize];
    let pointer = PWSTR(buffer.as_mut_ptr());
    call(&mut length, Some(pointer))
        .ok()
        .map_err(failed(tried))?;
    Ok(buffer)
}

/// The text up to the first zero.
fn first(units: &[u16]) -> &[u16] {
    units.split(|unit| *unit == 0).next().unwrap_or_default()
}

/// The installed packages of a family. Their names also have the version.
fn full_names(family: &str) -> Result<Vec<Wide>> {
    let family = Wide::new(family)?;
    let (mut count, mut length) = (0, 0);
    // SAFETY: without buffers, the function only says how many names there are and how long.
    let result =
        unsafe { GetPackagesByPackageFamily(family.ptr(), &mut count, None, &mut length, None) };
    if result != ERROR_INSUFFICIENT_BUFFER {
        // No error means that there are none.
        return result
            .ok()
            .map_err(failed("GetPackagesByPackageFamily"))
            .map(|()| Vec::new());
    }
    let mut names = vec![PWSTR::null(); count as usize];
    let mut buffer = vec![0_u16; length as usize];
    // SAFETY: both buffers have the length that the function has asked for.
    unsafe {
        GetPackagesByPackageFamily(
            family.ptr(),
            &mut count,
            Some(names.as_mut_ptr()),
            &mut length,
            Some(PWSTR(buffer.as_mut_ptr())),
        )
    }
    .ok()
    .map_err(failed("GetPackagesByPackageFamily"))?;
    let names = buffer
        .split(|unit| *unit == 0)
        .filter(|name| !name.is_empty());
    let names = names.map(|name| Wide::new(OsString::from_wide(name)));
    names.collect()
}

fn folder_of(full_name: &Wide) -> Option<PathBuf> {
    // SAFETY: `filled` passes a buffer with its length, and the name lives until after the call.
    let path = filled("GetPackagePathByFullName", |length, buffer| unsafe {
        GetPackagePathByFullName(full_name.ptr(), length, buffer)
    });
    let path = PathBuf::from(OsString::from_wide(first(&path.ok()?)));
    path.is_dir().then_some(path)
}

/// The ID with which Windows opens the first app of a package, such as `Family_id!App`.
fn first_app(full_name: &Wide) -> Result<String> {
    /// Closes the package when it is dropped.
    struct Info(*mut _PACKAGE_INFO_REFERENCE);
    impl Drop for Info {
        fn drop(&mut self) {
            // SAFETY: the package was opened for this value, and nobody else closes it.
            let _ = unsafe { ClosePackageInfo(self.0) };
        }
    }
    let mut info = std::ptr::null_mut();
    // SAFETY: the name lives until after the call, and the function writes one address.
    unsafe { OpenPackageInfoByFullName(full_name.ptr(), None, &mut info) }
        .ok()
        .map_err(failed("OpenPackageInfoByFullName"))?;
    let info = Info(info);
    let (mut length, mut count) = (0, 0);
    // SAFETY: without a buffer, the function only says how many bytes it wants to write.
    let _ = unsafe { GetPackageApplicationIds(info.0, &mut length, None, Some(&mut count)) };
    // Numbers of 8 bytes, because the answer begins with addresses.
    let mut buffer = vec![0_u64; (length as usize).div_ceil(8)];
    let pointer = buffer.as_mut_ptr().cast();
    // SAFETY: the buffer has the length that the function has asked for.
    unsafe { GetPackageApplicationIds(info.0, &mut length, Some(pointer), Some(&mut count)) }
        .ok()
        .map_err(failed("GetPackageApplicationIds"))?;
    if count == 0 || buffer.is_empty() {
        return Err(Error::unexpected("this Store package has no app"));
    }
    // SAFETY: the answer begins with `count` addresses of texts in the same buffer.
    let app = unsafe { buffer.as_ptr().cast::<PCWSTR>().read().to_string() };
    app.map_err(|_| Error::unexpected("the ID of an app is not valid text"))
}
