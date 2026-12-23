use std::{
    fs::{File, OpenOptions},
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    path::{Path, PathBuf},
};

use raswitcher_core::{
    error::{Error, Result},
    fsutil::retry,
};
use windows::Win32::{
    Foundation::HANDLE,
    Storage::FileSystem::{FILE_NAME_NORMALIZED, FILE_SHARE_READ, GetFinalPathNameByHandleW},
};

/// Opens a file so that nobody can write, move or delete it as long as it is open. This fails if
/// another program has it open for that already. Windows does not rename the folders above an open
/// file either.
///
/// The path in the answer comes from the open file itself and has no links in it. In the path that
/// the caller knows, a folder could be a link that leads somewhere else a moment later.
pub fn hold(path: &Path) -> Result<(File, PathBuf)> {
    let mut options = OpenOptions::new();
    options.read(true).share_mode(FILE_SHARE_READ.0);
    let file = retry(|| options.open(path)).map_err(Error::system(|| "hold a file"))?;
    let place = place_of(&file)?;
    Ok((file, place))
}

fn place_of(file: &File) -> Result<PathBuf> {
    let mut text = vec![0; 1024];
    loop {
        // SAFETY: the file is open, and Windows writes at most as many characters as the buffer has.
        let length = unsafe {
            GetFinalPathNameByHandleW(
                HANDLE(file.as_raw_handle()),
                &mut text,
                FILE_NAME_NORMALIZED,
            )
        } as usize;
        match length {
            0 => {
                let error = std::io::Error::last_os_error();
                return Err(Error::system(|| "ask for the place of a file")(error));
            }
            length if length < text.len() => {
                text.truncate(length);
                break;
            }
            // It did not fit, and this is the length that it needs.
            length => text.resize(length + 1, 0),
        }
    }
    let text = String::from_utf16(&text).ok();
    // Such as `\\?\C:\Users`. A program does not start well with `\\?\` in front, and the app's
    // folder is never on another PC, where the name would begin with `\\?\UNC\`.
    let place = text.as_deref().and_then(|text| text.strip_prefix(r"\\?\"));
    let place = place.filter(|place| place.as_bytes().get(1..3) == Some(br":\"));
    let place = place.ok_or_else(|| Error::unexpected("the place of a file"))?;
    Ok(place.into())
}
