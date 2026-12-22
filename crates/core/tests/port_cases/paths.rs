use std::collections::BTreeMap;

use raswitcher_core::paths::{
    Context, expand, expand_with, folder_placeholders, home, is_reserved_name, recipe_regex,
    windows_file_name,
};
use serde_json::{Value, json};

use super::Answer;
use super::environment::Environment;

pub fn call(function: &str, args: &[Value]) -> Option<Answer> {
    let text = |index: usize| args.get(index)?.as_str();
    let folders = || Environment::read(args.first()?);
    let result = match (function, args.len()) {
        ("WindowsFileName", 2) => json!(windows_file_name(text(0)?, limit(&args[1]))),
        ("SanitizePathSegment", 1) => json!(windows_file_name(text(0)?, None)),
        ("PortWindowsReservedFileStem", 1) => json!(is_reserved_name(text(0)?)),
        ("PortUserHomeDir", 1) => json!(home(&folders()?)),
        ("PortPathTokens", 1) => {
            json!(BTreeMap::from(folder_placeholders(&folders()?)))
        }
        // In Go, an empty text means that there is no path.
        ("PortExpandWindowsPath", 2) => json!(expand(text(1)?, &folders()?).unwrap_or_default()),
        ("PortExpandPathTokens", 6) => {
            let context = Context {
                launcher_folder: text(2)?,
                unique_id: text(3)?,
                file_name: text(4)?,
                largest: text(5)?,
            };
            json!(expand_with(text(1)?, &folders()?, &context).unwrap_or_default())
        }
        ("PortExpandRegex", 2) => find(text(0)?, text(1)?),
        _ => return None,
    };
    Some(Ok(result))
}

/// In Go, 0 and negative numbers mean that there is no limit.
fn limit(max: &Value) -> Option<usize> {
    usize::try_from(max.as_i64()?).ok().filter(|max| *max > 0)
}

/// What the expression and each of its groups find, and whether there is an expression at all.
fn find(name_or_pattern: &str, text: &str) -> Value {
    match recipe_regex(name_or_pattern) {
        Err(_) => json!([null, "invalid"]),
        Ok(None) => json!([null, "none"]),
        Ok(Some(regex)) => {
            let groups = regex.captures(text).map(|found| {
                found
                    .iter()
                    .map(|group| group.map_or("", |group| group.as_str()))
                    .collect::<Vec<_>>()
            });
            json!([groups, "found"])
        }
    }
}
