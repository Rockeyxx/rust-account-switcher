use raswitcher_core::error::Result;
use raswitcher_core::os;
use raswitcher_core::registry::{
    BINARY, DWORD, QWORD, TEXT, from_text, key_of_all_values, kind, kind_from_name, parse,
    parse_hex, parse_key, split_kind, to_hex, to_text,
};
use serde_json::{Value, json};

use super::Answer;
use super::lnk::bytes;

pub fn call(function: &str, args: &[Value]) -> Option<Answer> {
    let text = |index: usize| args.get(index)?.as_str();
    let answer = match (function, args.len()) {
        ("PortParseRegistryPath", 1) => match parse(text(0)?) {
            Ok(place) => {
                let hive = format!("{:?}", place.key.hive);
                json!([hive, place.key.path, place.name, place.kind.unwrap_or(0)])
            }
            Err(error) => return Some(Err(error.to_string())),
        },
        ("PortParseHiveSubKeyPath", 1) => match parse_key(text(0)?) {
            Ok(key) => json!([format!("{:?}", key.hive), key.path]),
            Err(error) => return Some(Err(error.to_string())),
        },
        ("RegistryKeyPathForAllValuesSpecifier", 1) => {
            let key = key_of_all_values(text(0)?);
            json!([key.unwrap_or_default(), key.is_some()])
        }
        ("PortTrimTrailingExplicitType", 1) => {
            let (place, kind) = split_kind(text(0)?);
            json!([place, kind.unwrap_or(0)])
        }
        ("PortRegistryTypeFromName", 1) => {
            let kind = kind_from_name(text(0)?);
            json!([kind.unwrap_or(0), kind.is_some()])
        }
        ("PortHexEncodeBinary", 1) => json!(to_hex(&bytes(text(0)?))),
        ("PortParseHexString", 1) => return Some(library(parse_hex(text(0)?).map(hex))),
        ("PortCoerceToUint32", 1) => return Some(library(saved(DWORD, text(0)?))),
        ("PortCoerceToUint64", 1) => {
            return Some(library(
                saved(QWORD, text(0)?).map(|n| json!(n.to_string())),
            ));
        }
        ("PortCoerceToBinary", 1) => return Some(library(saved(BINARY, text(0)?))),
        ("PortFormatRegistryValue", 2) => {
            let data = text(1)?;
            json!(to_text(&match u32::try_from(args[0].as_u64()?).ok()? {
                TEXT => os::Value::Text(data.into()),
                DWORD => os::Value::Dword(data.parse().ok()?),
                QWORD => os::Value::Qword(data.parse().ok()?),
                BINARY => os::Value::Binary(bytes(data)),
                _ => return None,
            }))
        }
        ("PortRegistryRoundTrip", 2) => {
            let number = u32::try_from(args[0].as_u64()?).ok()?;
            let back = from_text(number, text(1)?).map(|value| match value {
                Some(value) => json!([true, to_text(&value), kind(&value)]),
                None => json!([false, "", 0]),
            });
            return Some(library(back));
        }
        _ => return None,
    };
    Some(Ok(answer))
}

/// The value that a text of this type stands for.
fn saved(kind: u32, text: &str) -> Result<Value> {
    Ok(match from_text(kind, text)? {
        Some(os::Value::Dword(number)) => json!(number),
        Some(os::Value::Qword(number)) => json!(number),
        Some(os::Value::Binary(data)) => hex(data),
        None => json!(""),
        other => panic!("{other:?}"),
    })
}

/// The texts of Go's libraries are not compared.
fn library(result: Result<impl Into<Value>>) -> Answer {
    result.map(Into::into).map_err(|_| "invalid".into())
}

fn hex(data: Vec<u8>) -> Value {
    data.iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>()
        .into()
}
