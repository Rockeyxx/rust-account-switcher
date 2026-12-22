use raswitcher_core::steam::vdf::without_repeated;
use raswitcher_core::steam::vdf::{Document, Entry, Value as Content, escape, unescape};
use serde_json::{Value, json};

use super::Answer;

pub fn call(function: &str, args: &[Value]) -> Option<Answer> {
    let result = match (function, args) {
        ("PortReadBytes", [text]) => match Document::parse(text.as_str()?) {
            Ok(document) => json!([tree(&document), ""]),
            Err(_) => json!([null, "invalid"]),
        },
        ("Escape" | "PortEscapeVDF", [text]) => json!(escape(text.as_str()?)),
        ("Unescape", [text]) => json!(unescape(text.as_str()?)),
        ("PortLoginUsersToText", [rows]) => json!(login_users(rows)?),
        _ => return None,
    };
    Some(Ok(result))
}

fn tree(document: &Document) -> Value {
    let mut lines = Vec::new();
    match document.root() {
        Some(root) => add(root, 0, &mut lines),
        None => lines.push(json!({"Depth": 0, "Key": "", "Value": ""})),
    }
    json!(lines)
}

fn add(entry: &Entry, depth: u32, lines: &mut Vec<Value>) {
    let value = entry.text().unwrap_or_default();
    lines.push(json!({"Depth": depth, "Key": entry.key, "Value": value}));
    if let Content::Section(entries) = &entry.value {
        for entry in without_repeated(entries) {
            add(entry, depth + 1, lines);
        }
    }
}

/// Writes a new file with these rows.
fn login_users(rows: &Value) -> Option<String> {
    const FIELDS: [&str; 8] = [
        "AccountName",
        "PersonaName",
        "Timestamp",
        "WantsOfflineMode",
        "MostRecent",
        "AutoLogin",
        "RememberPassword",
        "SkipOfflineModeWarning",
    ];
    let rows: Vec<Vec<String>> = serde_json::from_value(rows.clone()).ok()?;
    let mut document = Document::parse("\"users\"\n{\n}\n").unwrap();
    for row in rows.iter().filter(|row| !row[0].trim().is_empty()) {
        let mut texts: Vec<_> = FIELDS
            .into_iter()
            .zip(row[1..].iter().map(String::as_str))
            .collect();
        texts.retain(|(key, text)| *key != "SkipOfflineModeWarning" || !text.trim().is_empty());
        let new = document.add_section(document.root()?, &row[0], &texts);
        document = document.with(vec![new]).unwrap();
    }
    Some(String::from_utf8(document.bytes().to_vec()).unwrap())
}
