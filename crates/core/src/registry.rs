//! Registry places as the recipes write them, and registry values as text, so that they can be
//! saved with a login.

use crate::error::{Error, Result};
use crate::os::{Hive, Key, Value};

// The numbers of the types, as Windows has them.
pub const TEXT: u32 = 1;
pub const EXPAND_TEXT: u32 = 2;
pub const BINARY: u32 = 3;
pub const DWORD: u32 = 4;
pub const TEXTS: u32 = 7;
pub const QWORD: u32 = 11;

/// Stands in front of binary data that was turned into text.
const HEX: &str = "(hex)";

/// Such as `HKCU\Software\Valve\Steam:AutoLoginUser`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub key: Key,
    pub name: String,
    /// The type, if the recipe names one, as in `HKCU\Key:Name:REG_DWORD`.
    pub kind: Option<u32>,
}

/// Reads a place. `REG:` may stand in front of it.
pub fn parse(place: &str) -> Result<Place> {
    let (place, kind) = split_kind(without_prefix(place));
    let (key, name) = split_name(place).ok_or_else(invalid_place)?;
    if !key.contains('\\') {
        return Err(invalid_place());
    }
    Ok(Place {
        key: parse_key_exactly(key)?,
        name: name.to_owned(),
        kind,
    })
}

/// Reads a key without a value, such as `HKCU\Software\Valve\Steam`.
pub fn parse_key(path: &str) -> Result<Key> {
    parse_key_exactly(path.trim())
}

fn parse_key_exactly(path: &str) -> Result<Key> {
    let (hive, path) = path.split_once('\\').ok_or_else(|| {
        Error::unexpected(r"winutil: invalid registry path: need hive\subkey path")
    })?;
    let hive = hive.to_uppercase();
    let hive = match hive.as_str() {
        "HKCU" | "HKEY_CURRENT_USER" => Hive::CurrentUser,
        "HKLM" | "HKEY_LOCAL_MACHINE" => Hive::LocalMachine,
        "HKCR" | "HKEY_CLASSES_ROOT" => Hive::ClassesRoot,
        "HKU" | "HKEY_USERS" => Hive::Users,
        "HKCC" | "HKEY_CURRENT_CONFIG" => Hive::CurrentConfig,
        _ => {
            let problem = format!("winutil: invalid registry path: unknown hive {hive}");
            return Err(Error::unexpected(problem));
        }
    };
    Ok(Key::new(hive, path))
}

/// The key of a place that stands for all values of a key, such as `HKCU\Key:*`.
pub fn key_of_all_values(place: &str) -> Option<&str> {
    let (place, _) = split_kind(without_prefix(place));
    split_name(place)
        .filter(|(_, name)| *name == "*")
        .map(|(key, _)| key)
}

fn without_prefix(place: &str) -> &str {
    let place = place.trim();
    let place = place.strip_prefix("REG:").unwrap_or(place);
    place.strip_prefix("reg:").unwrap_or(place)
}

fn split_name(place: &str) -> Option<(&str, &str)> {
    place
        .rsplit_once(':')
        .filter(|(key, name)| !key.is_empty() && !name.is_empty())
}

fn invalid_place() -> Error {
    Error::unexpected("winutil: invalid registry path")
}

/// Takes the type off the end. In `HKCU\Key:DWORD` there is none, because the value has that name.
pub fn split_kind(place: &str) -> (&str, Option<u32>) {
    if let Some((rest, name)) = place.rsplit_once(':')
        && rest.contains(':')
        && let Some(kind) = kind_from_name(name)
    {
        return (rest, Some(kind));
    }
    (place, None)
}

pub fn kind_from_name(name: &str) -> Option<u32> {
    let name = name.trim().to_uppercase();
    match name.strip_prefix("REG_").unwrap_or(&name) {
        "SZ" => Some(TEXT),
        "EXPAND_SZ" => Some(EXPAND_TEXT),
        "MULTI_SZ" => Some(TEXTS),
        "DWORD" => Some(DWORD),
        "QWORD" => Some(QWORD),
        "BINARY" => Some(BINARY),
        _ => None,
    }
}

pub fn kind(value: &Value) -> u32 {
    match value {
        Value::Text(_) => TEXT,
        Value::ExpandText(_) => EXPAND_TEXT,
        Value::Texts(_) => TEXTS,
        Value::Binary(_) => BINARY,
        Value::Dword(_) => DWORD,
        Value::Qword(_) => QWORD,
        Value::Other { kind, .. } => *kind,
    }
}

/// The value as text, for [`from_text`]. The type has to be saved with it.
pub fn to_text(value: &Value) -> String {
    match value {
        Value::Text(text) | Value::ExpandText(text) => text.clone(),
        Value::Texts(texts) => texts.iter().flat_map(|text| [text, "\0"]).collect(),
        Value::Binary(data) | Value::Other { data, .. } => to_hex(data),
        Value::Dword(number) => number.to_string(),
        Value::Qword(number) => number.to_string(),
    }
}

/// The value that a saved text stands for. Nothing means that the value has to be deleted.
///
/// Type 0 means that the type was not saved. Then `(hex) 01ff` is binary data, and everything else
/// is text.
pub fn from_text(kind: u32, text: &str) -> Result<Option<Value>> {
    let value = match kind {
        DWORD => Value::Dword(dword(text)?),
        QWORD => Value::Qword(number(text)?),
        BINARY => match binary(text)? {
            data if data.is_empty() => return Ok(None),
            data => Value::Binary(data),
        },
        TEXT | EXPAND_TEXT | TEXTS if text.is_empty() => return Ok(None),
        TEXT => Value::Text(without_zero(text)?),
        EXPAND_TEXT => Value::ExpandText(without_zero(text)?),
        TEXTS => {
            let texts = text.strip_suffix('\0').unwrap_or(text).split('\0');
            Value::Texts(texts.map(str::to_owned).collect())
        }
        _ => match text.trim() {
            "" => return Ok(None),
            text if after_hex(text).is_some() => match (kind, parse_hex(text)?) {
                (0, data) => Value::Binary(data),
                (kind, data) => Value::Other { kind, data },
            },
            text => Value::Text(without_zero(text)?),
        },
    };
    Ok(Some(value))
}

/// Windows would cut the text there.
fn without_zero(text: &str) -> Result<String> {
    if text.contains('\0') {
        return Err(Error::unexpected("a registry text with a zero in it"));
    }
    Ok(text.to_owned())
}

fn dword(text: &str) -> Result<u32> {
    if after_hex(text.trim()).is_none() {
        return number(text);
    }
    match parse_hex(text)?.first_chunk() {
        Some(bytes) => Ok(u32::from_le_bytes(*bytes)),
        None => Err(Error::unexpected("a DWORD needs 4 bytes")),
    }
}

fn number<T: std::str::FromStr>(text: &str) -> Result<T> {
    let text = text.trim();
    // Rust also takes `+1`.
    let digits = text.bytes().all(|b| b.is_ascii_digit());
    let number = digits.then(|| text.parse().ok()).flatten();
    number.ok_or_else(|| Error::unexpected("not a number for the registry"))
}

fn binary(text: &str) -> Result<Vec<u8>> {
    let text = text.trim();
    if after_hex(text).is_some() {
        parse_hex(text)
    } else {
        Ok(text.as_bytes().to_vec())
    }
}

/// Such as `(hex) 01ff`, or nothing for no data.
pub fn to_hex(data: &[u8]) -> String {
    if data.is_empty() {
        return String::new();
    }
    let digits: String = data.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("{HEX} {digits}")
}

/// Reads `(hex) 01 ff`, also without `(hex)` or without spaces.
pub fn parse_hex(text: &str) -> Result<Vec<u8>> {
    let text = text.trim();
    let digits: Vec<u32> = after_hex(text)
        .unwrap_or(text)
        .trim()
        .chars()
        .filter(|c| *c != ' ')
        .map(|c| c.to_digit(16))
        .collect::<Option<_>>()
        .ok_or_else(invalid_hex)?;
    let (pairs, []) = digits.as_chunks::<2>() else {
        return Err(invalid_hex());
    };
    // Two digits always fit into a byte.
    Ok(pairs.iter().map(|[a, b]| (a * 16 + b) as u8).collect())
}

fn invalid_hex() -> Error {
    Error::unexpected("not valid hexadecimal data")
}

fn after_hex(text: &str) -> Option<&str> {
    let (start, rest) = text.split_at_checked(HEX.len())?;
    start.eq_ignore_ascii_case(HEX).then_some(rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_value_comes_back_as_it_was() {
        for value in [
            Value::Text(" player one ".into()),
            Value::ExpandText(r"%AppData%\Example".into()),
            Value::Texts(vec!["one".into(), "two".into()]),
            Value::Texts(vec!["one".into()]),
            Value::Binary(vec![0, 1, 0xff]),
            Value::Binary(b"(hex)".to_vec()),
            Value::Dword(u32::MAX),
            Value::Qword(u64::MAX),
            Value::Other {
                kind: 8,
                data: vec![1, 2],
            },
        ] {
            let back = from_text(kind(&value), &to_text(&value)).unwrap();
            assert_eq!(back, Some(value));
        }
    }

    #[test]
    fn an_unknown_type_is_binary_data_or_text() {
        assert_eq!(
            from_text(0, "(hex) 01").unwrap(),
            Some(Value::Binary(vec![1]))
        );
        assert_eq!(
            from_text(0, "player one").unwrap(),
            Some(Value::Text("player one".into()))
        );
        assert_eq!(from_text(0, "").unwrap(), None);
    }
}
