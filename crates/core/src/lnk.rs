//! Reads Windows shortcuts. Microsoft describes their format in the document MS-SHLLINK.

use std::path::Path;

use crate::error::{Error, Result};
use crate::{fsutil, paths};

/// What a shortcut starts. The parts are empty if the shortcut does not have them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shortcut {
    pub target: String,
    pub arguments: String,
    pub folder: String,
    /// The file with the icon, and sometimes its number, such as `launcher.exe,0`.
    pub icon: String,
}

pub fn read(file: &Path) -> Result<Shortcut> {
    parse(&fsutil::read(file)?)
}

pub fn parse(data: &[u8]) -> Result<Shortcut> {
    const HEADER: usize = 76;
    const HAS_ID_LIST: u32 = 1;
    const HAS_LINK_INFO: u32 = 1 << 1;
    const HAS_NAME: u32 = 1 << 2;
    const HAS_RELATIVE_PATH: u32 = 1 << 3;
    const HAS_FOLDER: u32 = 1 << 4;
    const HAS_ARGUMENTS: u32 = 1 << 5;
    const HAS_ICON: u32 = 1 << 6;
    const IS_UNICODE: u32 = 1 << 7;

    if data.len() < HEADER {
        return Err(Error::unexpected("lnk: file too short"));
    }
    let header = number(data, 0);
    let flags = number(data, 20) as u32;
    let has = |flag| flags & flag != 0;
    if header < HEADER || header > data.len() {
        return Err(Error::unexpected(format!(
            "lnk: invalid HeaderSize {header}"
        )));
    }
    let mut rest = &data[header..];

    if has(HAS_ID_LIST) {
        let size = take_size(&mut rest, "lnk: truncated LinkTargetIDList")?;
        take(&mut rest, size, "lnk: invalid LinkTargetIDList size")?;
    }
    let mut link_info: &[u8] = &[];
    if has(HAS_LINK_INFO) {
        if rest.len() < 4 {
            return Err(Error::unexpected("lnk: truncated LinkInfo"));
        }
        const INVALID: &str = "lnk: invalid LinkInfo size";
        // The size counts itself.
        let size = Some(number(rest, 0)).filter(|size| *size >= 4);
        let size = size.ok_or_else(|| Error::unexpected(INVALID))?;
        link_info = take(&mut rest, size, INVALID)?;
    }
    let mut text = |flag| {
        if has(flag) {
            take_text(&mut rest, has(IS_UNICODE))
        } else {
            Ok(String::new())
        }
    };
    text(HAS_NAME)?;
    let relative_path = text(HAS_RELATIVE_PATH)?;
    let folder = text(HAS_FOLDER)?.trim().to_owned();
    let arguments = text(HAS_ARGUMENTS)?.trim().to_owned();
    let icon = text(HAS_ICON)?.trim().to_owned();

    let mut target = String::new();
    if !link_info.is_empty() {
        target = target_in(link_info);
    }
    if target.is_empty() && !relative_path.is_empty() {
        let path = relative_path.trim();
        target = if Path::new(path).is_absolute() || folder.is_empty() {
            paths::clean(path)
        } else {
            paths::join(&folder, path)
        };
    }
    Ok(Shortcut {
        target: target.trim().to_owned(),
        arguments,
        folder,
        icon,
    })
}

fn take<'a>(rest: &mut &'a [u8], size: usize, problem: &str) -> Result<&'a [u8]> {
    let (taken, left) = rest
        .split_at_checked(size)
        .ok_or_else(|| Error::unexpected(problem))?;
    *rest = left;
    Ok(taken)
}

fn take_size(rest: &mut &[u8], problem: &str) -> Result<usize> {
    let bytes = take(rest, 2, problem)?;
    Ok(usize::from(bytes[0]) | usize::from(bytes[1]) << 8)
}

fn take_text(rest: &mut &[u8], is_unicode: bool) -> Result<String> {
    let chars = take_size(rest, "unexpected EOF")?;
    if is_unicode {
        let text = take(rest, chars * 2, "lnk: unicode string out of bounds")?;
        Ok(String::from_utf16_lossy(&units(text)))
    } else {
        let text = take(rest, chars, "lnk: ansi string out of bounds")?;
        Ok(decode_ansi(text).trim_end_matches('\0').to_owned())
    }
}

fn units(text: &[u8]) -> Vec<u16> {
    let (units, _) = text.as_chunks();
    units.iter().map(|unit| u16::from_le_bytes(*unit)).collect()
}

/// Four bytes at this place, which has to exist.
fn number(data: &[u8], at: usize) -> usize {
    let bytes = [data[at], data[at + 1], data[at + 2], data[at + 3]];
    u32::from_le_bytes(bytes) as usize
}

/// The target in the part `LinkInfo` of a shortcut, or `.` if it names none.
pub fn target_in(link_info: &[u8]) -> String {
    const HAS_LOCAL_PATH: usize = 1;
    if link_info.len() < 28 {
        return String::new();
    }
    let info = &link_info[..number(link_info, 0).min(link_info.len())];
    let header = number(link_info, 4);
    if header < 28 || header > info.len() {
        return String::new();
    }
    let place = |field| Some(number(link_info, field)).filter(|at| *at != 0 && *at < info.len());
    let ansi = |field| place(field).map(|at| ansi_at(info, at)).unwrap_or_default();
    let unicode = |field| {
        place(field)
            .filter(|_| header >= 36)
            .map(|at| unicode_at(info, at))
            .filter(|text| !text.is_empty())
    };
    let base = unicode(28).unwrap_or_else(|| match number(link_info, 8) & HAS_LOCAL_PATH {
        0 => String::new(),
        _ => ansi(16),
    });
    let suffix = unicode(32).unwrap_or_else(|| ansi(24));
    match (base.trim(), suffix.trim()) {
        ("", suffix) => paths::clean(suffix),
        (base, "") => paths::clean(base),
        (base, suffix) => paths::join(base, suffix),
    }
}

/// The text up to the next zero.
pub fn ansi_at(data: &[u8], at: usize) -> String {
    let text = data.get(at..).unwrap_or_default();
    decode_ansi(text.split(|byte| *byte == 0).next().unwrap_or_default())
}

/// The text up to the next zero.
pub fn unicode_at(data: &[u8], at: usize) -> String {
    let units = units(data.get(at..).unwrap_or_default());
    String::from_utf16_lossy(units.split(|unit| *unit == 0).next().unwrap_or_default())
}

/// Old text without Unicode. Windows uses the code page of the user here. This takes UTF-8 if it
/// fits, and otherwise the page of Western Europe.
pub fn decode_ansi(text: &[u8]) -> String {
    let text = text.strip_suffix(&[0]).unwrap_or(text);
    match std::str::from_utf8(text) {
        Ok(text) => text.to_owned(),
        Err(_) => text.iter().map(|byte| windows_1252(*byte)).collect(),
    }
}

fn windows_1252(byte: u8) -> char {
    const FROM_0X80: [char; 32] = [
        '€', '\u{fffd}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{fffd}', 'Ž',
        '\u{fffd}', '\u{fffd}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ',
        '\u{fffd}', 'ž', 'Ÿ',
    ];
    match byte {
        0x80..=0x9f => FROM_0X80[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}
