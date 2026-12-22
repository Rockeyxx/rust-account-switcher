use std::collections::BTreeMap;

use raswitcher_core::os::fake::Fake;
use raswitcher_core::os::{self, Hive, Key, Registry};
use raswitcher_core::recipe::registry_dump::{Dump, Entry, split_pattern, split_place};
use raswitcher_core::registry::parse_hex;
use serde_json::{Value, json};

use super::Answer;
use super::files::bytes;

pub fn call(function: &str, args: &[Value]) -> Option<Answer> {
    let text = |index: usize| args.get(index)?.as_str();
    let parts = |place: Option<(&str, &str)>| {
        let (key, name) = place.unwrap_or_default();
        json!([key, name, place.is_some()])
    };
    let result = match (function, args.len()) {
        ("PortSplitRegistryPathValue", 1) => parts(split_place(text(0)?)),
        ("PortSplitRegistryKeyPathAndValueGlob", 1) => parts(split_pattern(text(0)?)),
        ("PortRegDumpFromJSON", 1) => match Dump::parse(text(0)?) {
            Ok(dump) => json!(as_text(&dump)),
            Err(_) => return Some(Err("invalid".into())),
        },
        ("PortRegDumpLookup", 2) => {
            let dump = Dump::parse(text(0)?).unwrap();
            let entry = dump.get(text(1)?);
            json!([as_text(entry.unwrap_or(&Entry::default())), entry.is_some()])
        }
        ("PortFirstValueNameMatchingGlob", 2) => {
            let names: Vec<String> = serde_json::from_value(args[0].clone()).ok()?;
            let entry = Entry {
                values: names.into_iter().map(|n| (n, Entry::default())).collect(),
                ..Entry::default()
            };
            json!(entry.first_name(text(1)?).unwrap_or_default())
        }
        ("PortRegistryValueStringForDump", 2) => {
            let data = text(1)?;
            let value = match args[0].as_u64()? {
                1 => os::Value::Text(data.into()),
                3 => os::Value::Binary(bytes(data)),
                4 => os::Value::Dword(data.parse().ok()?),
                11 => os::Value::Qword(data.parse().ok()?),
                _ => return None,
            };
            json!(Entry::new(&value).text)
        }
        ("PortParseHexReg", 1) => match parse_hex(text(0)?) {
            Ok(data) => json!(
                data.iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect::<String>()
            ),
            Err(_) => return Some(Err("invalid".into())),
        },
        ("PortWriteRegistryFromRegDump", 2) => {
            let system = Fake::new("unused");
            let key = Key::new(Hive::CurrentUser, r"Software\Port Dump");
            for name in ["Old", "LastLogin_old"] {
                let old = os::Value::Text("from before".into());
                system.set_value(&key, name, &old).unwrap();
            }
            let entry: Entry = serde_json::from_str(text(1)?).unwrap();
            let problem = match entry.write(&system, text(0)?) {
                Ok(()) => String::new(),
                Err(error) => error.to_string(),
            };
            let is_own = ["registry dump", "winutil"]
                .iter()
                .any(|start| problem.starts_with(start));
            let after: BTreeMap<_, _> = system
                .values(&key)
                .unwrap()
                .unwrap()
                .into_iter()
                .map(|(name, value)| (name, Entry::new(&value)))
                .collect();
            let problem = if problem.is_empty() || is_own {
                problem
            } else {
                "invalid".into()
            };
            json!([as_text(&after), problem])
        }
        _ => return None,
    };
    Some(Ok(result))
}

fn as_text(value: &impl serde::Serialize) -> String {
    serde_json::to_string(value).unwrap()
}
