use raswitcher_core::paths::{is_reserved_name, windows_file_name};
use serde_json::{Value, json};

use super::Answer;

pub fn call(function: &str, args: &[Value]) -> Option<Answer> {
    let result = match (function, args) {
        ("WindowsFileName", [Value::String(text), max]) => {
            json!(windows_file_name(text, limit(max)))
        }
        ("SanitizePathSegment", [Value::String(text)]) => json!(windows_file_name(text, None)),
        ("PortWindowsReservedFileStem", [Value::String(stem)]) => json!(is_reserved_name(stem)),
        _ => return None,
    };
    Some(Ok(result))
}

/// In Go, 0 and negative numbers mean that there is no limit.
fn limit(max: &Value) -> Option<usize> {
    usize::try_from(max.as_i64()?).ok().filter(|max| *max > 0)
}
