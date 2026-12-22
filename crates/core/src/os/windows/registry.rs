//! Reads and writes the registry.
//!
//! A value has to come back with exactly the bytes that it had, or a login could be lost. So data
//! that does not fit its type, such as a text without the zero at its end, is kept as
//! [`Value::Other`] with the number of its type.

use ::windows::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, ERROR_PATH_NOT_FOUND,
};
use ::windows::Win32::System::Registry::{
    HKEY, HKEY_CLASSES_ROOT, HKEY_CURRENT_CONFIG, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE,
    HKEY_USERS, KEY_ENUMERATE_SUB_KEYS, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE,
    REG_SAM_FLAGS, REG_VALUE_TYPE, RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW,
    RegEnumKeyExW, RegEnumValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use ::windows::core::{PCWSTR, PWSTR, WIN32_ERROR};

use super::{Wide, Windows, failed};
use crate::error::{Error, Result};
use crate::os::{Hive, Key, Registry, Value};
use crate::registry::{BINARY, DWORD, EXPAND_TEXT, QWORD, TEXT, TEXTS};

/// The longest names that Windows allows, with the zero at the end.
const LONGEST_VALUE_NAME: usize = 16384;
const LONGEST_KEY_NAME: usize = 256;

/// Closes the key when it is dropped.
struct Open(HKEY);

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: the key was opened for this value, and nobody else closes it.
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

fn check(result: WIN32_ERROR, tried: &'static str) -> Result<()> {
    result.ok().map_err(failed(tried))
}

/// Nothing if the key or the value does not exist.
fn unless_missing(result: WIN32_ERROR, tried: &'static str) -> Result<Option<()>> {
    match result {
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(None),
        result => check(result, tried).map(Some),
    }
}

fn hive(hive: Hive) -> HKEY {
    match hive {
        Hive::ClassesRoot => HKEY_CLASSES_ROOT,
        Hive::CurrentConfig => HKEY_CURRENT_CONFIG,
        Hive::CurrentUser => HKEY_CURRENT_USER,
        Hive::LocalMachine => HKEY_LOCAL_MACHINE,
        Hive::Users => HKEY_USERS,
    }
}

fn path(key: &Key) -> Result<Wide> {
    Wide::new(key.path.trim_matches('\\'))
}

fn open(key: &Key, rights: REG_SAM_FLAGS) -> Result<Option<Open>> {
    let path = path(key)?;
    let mut opened = HKEY::default();
    // SAFETY: the path lives until after the call, and the function writes one handle, which is
    // ours.
    let result = unsafe { RegOpenKeyExW(hive(key.hive), path.ptr(), None, rights, &mut opened) };
    Ok(unless_missing(result, "RegOpenKey")?.map(|()| Open(opened)))
}

fn create(key: &Key) -> Result<Open> {
    let path = path(key)?;
    let mut opened = HKEY::default();
    // SAFETY: as in `open`.
    let result = unsafe {
        RegCreateKeyExW(
            hive(key.hive),
            path.ptr(),
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut opened,
            None,
        )
    };
    check(result, "RegCreateKey")?;
    Ok(Open(opened))
}

impl Open {
    fn value(&self, name: &str) -> Result<Option<Value>> {
        let name = Wide::new(name)?;
        let mut data = vec![0_u8; 256];
        loop {
            let mut kind = REG_VALUE_TYPE::default();
            let mut size = data.len() as u32;
            // SAFETY: the function writes at most `size` bytes, which is the length of the buffer.
            let result = unsafe {
                RegQueryValueExW(
                    self.0,
                    name.ptr(),
                    None,
                    Some(&mut kind),
                    Some(data.as_mut_ptr()),
                    Some(&mut size),
                )
            };
            if result == ERROR_MORE_DATA {
                data = vec![0; larger(data.len(), size)];
                continue;
            }
            let found = unless_missing(result, "RegQueryValue")?;
            if found.is_some() && was_changed(kind.0, size, data.len()) {
                data = vec![0; size as usize];
                continue;
            }
            data.truncate(size as usize);
            return Ok(found.map(|()| decode(kind.0, data)));
        }
    }

    fn values(&self) -> Result<Vec<(String, Value)>> {
        let mut values = Vec::new();
        let mut data = vec![0_u8; 1024];
        let mut name = vec![0_u16; LONGEST_VALUE_NAME];
        loop {
            let mut length = name.len() as u32;
            let mut size = data.len() as u32;
            let mut kind = 0;
            // SAFETY: the function writes at most as much as both buffers hold.
            let result = unsafe {
                RegEnumValueW(
                    self.0,
                    values.len() as u32,
                    Some(PWSTR(name.as_mut_ptr())),
                    &mut length,
                    None,
                    Some(&mut kind),
                    Some(data.as_mut_ptr()),
                    Some(&mut size),
                )
            };
            match result {
                ERROR_NO_MORE_ITEMS => return Ok(values),
                ERROR_MORE_DATA => data = vec![0; larger(data.len(), size)],
                result => {
                    check(result, "RegEnumValue")?;
                    if was_changed(kind, size, data.len()) {
                        data = vec![0; size as usize];
                        continue;
                    }
                    let value = decode(kind, data[..size as usize].to_vec());
                    values.push((text(&name[..length as usize])?, value));
                }
            }
        }
    }

    fn keys_below(&self) -> Result<Vec<String>> {
        let mut keys = Vec::new();
        loop {
            let mut name = [0_u16; LONGEST_KEY_NAME];
            let mut length = name.len() as u32;
            // SAFETY: the function writes at most as much as the buffer holds.
            let result = unsafe {
                RegEnumKeyExW(
                    self.0,
                    keys.len() as u32,
                    Some(PWSTR(name.as_mut_ptr())),
                    &mut length,
                    None,
                    None,
                    None,
                    None,
                )
            };
            if result == ERROR_NO_MORE_ITEMS {
                return Ok(keys);
            }
            check(result, "RegEnumKey")?;
            keys.push(text(&name[..length as usize])?);
        }
    }
}

/// Windows writes a zero behind each text if the buffer has room for it. If the text has an odd number
/// of bytes, that zero replaces its last byte. A buffer without room gets the real bytes.
fn was_changed(kind: u32, size: u32, room: usize) -> bool {
    [TEXT, EXPAND_TEXT, TEXTS].contains(&kind) && size % 2 == 1 && room > size as usize
}

/// The value can grow between two calls, so the size that Windows names may be too small again.
fn larger(size: usize, needed: u32) -> usize {
    (needed as usize).max(size * 2)
}

/// A name that is changed on the way would later be written next to the real one.
fn text(units: &[u16]) -> Result<String> {
    String::from_utf16(units).map_err(|_| Error::unexpected("a registry name is not valid text"))
}

fn decode(kind: u32, data: Vec<u8>) -> Value {
    typed(kind, &data)
        // Only if writing it again gives the same bytes.
        .filter(|value| encode(value) == (kind, data.clone()))
        .unwrap_or(Value::Other { kind, data })
}

fn typed(kind: u32, data: &[u8]) -> Option<Value> {
    Some(match kind {
        TEXT => Value::Text(one_text(data)?),
        EXPAND_TEXT => Value::ExpandText(one_text(data)?),
        TEXTS => {
            let all = up_to_last_zero(data)?;
            let texts = all.split_terminator('\0').map(str::to_owned);
            Value::Texts(texts.collect())
        }
        BINARY => Value::Binary(data.to_vec()),
        DWORD => Value::Dword(u32::from_le_bytes(data.try_into().ok()?)),
        QWORD => Value::Qword(u64::from_le_bytes(data.try_into().ok()?)),
        _ => return None,
    })
}

/// A zero inside would surprise everybody who reads the text.
fn one_text(data: &[u8]) -> Option<String> {
    up_to_last_zero(data).filter(|text| !text.contains('\0'))
}

/// Everything in front of the zero at the end.
fn up_to_last_zero(data: &[u8]) -> Option<String> {
    let (units, []) = data.as_chunks::<2>() else {
        return None;
    };
    let units: Vec<u16> = units.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
    String::from_utf16(units.strip_suffix(&[0])?).ok()
}

fn encode(value: &Value) -> (u32, Vec<u8>) {
    let with_zero = |text: &str| -> Vec<u8> {
        let units = text.encode_utf16().chain([0]);
        units.flat_map(u16::to_le_bytes).collect()
    };
    match value {
        Value::Text(text) => (TEXT, with_zero(text)),
        Value::ExpandText(text) => (EXPAND_TEXT, with_zero(text)),
        Value::Texts(texts) => {
            let mut data: Vec<u8> = texts.iter().flat_map(|text| with_zero(text)).collect();
            data.extend(with_zero(""));
            (TEXTS, data)
        }
        Value::Binary(data) => (BINARY, data.clone()),
        Value::Dword(number) => (DWORD, number.to_le_bytes().to_vec()),
        Value::Qword(number) => (QWORD, number.to_le_bytes().to_vec()),
        Value::Other { kind, data } => (*kind, data.clone()),
    }
}

impl Registry for Windows {
    fn value(&self, key: &Key, name: &str) -> Result<Option<Value>> {
        match open(key, KEY_QUERY_VALUE)? {
            Some(key) => key.value(name),
            None => Ok(None),
        }
    }

    fn values(&self, key: &Key) -> Result<Option<Vec<(String, Value)>>> {
        open(key, KEY_QUERY_VALUE)?
            .map(|key| key.values())
            .transpose()
    }

    fn keys_below(&self, key: &Key) -> Result<Vec<String>> {
        match open(key, KEY_ENUMERATE_SUB_KEYS)? {
            Some(key) => key.keys_below(),
            None => Ok(Vec::new()),
        }
    }

    fn set_value(&self, key: &Key, name: &str, value: &Value) -> Result<()> {
        let name = Wide::new(name)?;
        let (kind, mut data) = encode(value);
        let key = create(key)?;
        // Windows looks behind a text that does not end with a zero, and also saves a zero that it
        // finds there. So there is none.
        let size = data.len();
        data.extend([0xff; 4]);
        // The address of an empty list means nothing, and Wine does not take it.
        let data = (size > 0).then_some(&data[..size]);
        // SAFETY: the name and the data live until after the call.
        let result = unsafe { RegSetValueExW(key.0, name.ptr(), None, REG_VALUE_TYPE(kind), data) };
        check(result, "RegSetValue")
    }

    fn delete_value(&self, key: &Key, name: &str) -> Result<()> {
        let name = Wide::new(name)?;
        let Some(key) = open(key, KEY_SET_VALUE)? else {
            return Ok(());
        };
        // SAFETY: the name lives until after the call.
        let result = unsafe { RegDeleteValueW(key.0, name.ptr()) };
        unless_missing(result, "RegDeleteValue").map(drop)
    }

    fn delete_key(&self, key: &Key) -> Result<()> {
        // Without a path, Windows would empty the whole hive, and `Software` alone holds the
        // settings of all programs.
        if !key.path.trim_matches('\\').contains('\\') {
            return Err(Error::unexpected(
                "this registry key is too large to delete",
            ));
        }
        let path = path(key)?;
        // SAFETY: the path lives until after the call, and it is not empty.
        let result = unsafe { RegDeleteTreeW(hive(key.hive), path.ptr()) };
        unless_missing(result, "RegDeleteTree").map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    #[test]
    fn data_that_fits_its_type_is_understood() {
        for (kind, data, expected) in [
            (TEXT, wide("coyote\0"), Value::Text("coyote".into())),
            (TEXT, wide("\0"), Value::Text(String::new())),
            (EXPAND_TEXT, wide("%A%\0"), Value::ExpandText("%A%".into())),
            (TEXTS, wide("\0"), Value::Texts(vec![])),
            (TEXTS, wide("\0\0"), Value::Texts(vec![String::new()])),
            (
                TEXTS,
                wide("a\0b\0\0"),
                Value::Texts(vec!["a".into(), "b".into()]),
            ),
            (
                TEXTS,
                wide("a\0\0\0"),
                Value::Texts(vec!["a".into(), String::new()]),
            ),
            (BINARY, vec![], Value::Binary(vec![])),
            (DWORD, vec![1, 0, 0, 0], Value::Dword(1)),
            (QWORD, vec![1, 0, 0, 0, 0, 0, 0, 0], Value::Qword(1)),
        ] {
            assert_eq!(decode(kind, data), expected);
        }
    }

    #[test]
    fn data_that_does_not_fit_its_type_keeps_every_byte() {
        for (kind, data) in [
            (TEXT, wide("no zero")),
            (TEXT, wide("two zeros\0\0")),
            (TEXT, wide("a\0b\0")),
            (TEXT, vec![]),
            (TEXT, vec![97, 0, 0]),
            (TEXT, vec![0, 0xd8, 0, 0]),
            (TEXTS, wide("a\0")),
            (TEXTS, vec![]),
            (DWORD, vec![1, 2]),
            (QWORD, vec![1, 2, 3, 4]),
            (0, vec![1]),
            (0xffff_0011, vec![1, 2, 3]),
        ] {
            let value = decode(kind, data.clone());
            assert_eq!(
                value,
                Value::Other {
                    kind,
                    data: data.clone()
                }
            );
            assert_eq!(encode(&value), (kind, data));
        }
    }
}
