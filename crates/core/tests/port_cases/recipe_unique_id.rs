use raswitcher_core::os::Protection as _;
use raswitcher_core::os::fake::Fake;
use raswitcher_core::recipe::select::{JsonSelector, Part};
use raswitcher_core::recipe::unique_id::{check_protected_id, registry_id, rockstar_email};
use serde_json::{Value, json};

use super::Answer;
use super::installation::{Installation, fill_registry, id_problem};
use super::recipe_select;

pub fn call(function: &str, args: &[Value]) -> Option<Answer> {
    let text = |index: usize| args.get(index)?.as_str();
    let result = match (function, args.len()) {
        ("PortReadUniqueID", 5) => {
            let launcher = Installation::read(args)?;
            let id = launcher.installed().unique_id();
            let problem = id_problem(launcher.problem(&id));
            json!([launcher.files.take_out(&id.unwrap_or_default()), problem])
        }
        ("PortReadProtectedUniqueID", 5) => {
            let launcher = Installation::read(args)?;
            let files: Option<Vec<String>> = serde_json::from_value(args[2].clone()).ok()?;
            for file in files.unwrap_or_default() {
                let name = file.split('=').next()?;
                if name.ends_with(".dpapi") {
                    let path = launcher.files.put_in(&format!("{{root}}/{name}"));
                    let plain = std::fs::read(&path).unwrap();
                    std::fs::write(path, launcher.system.protect(&plain).unwrap()).unwrap();
                }
            }
            let id = launcher.installed().unique_id();
            let mut problem = launcher.problem(&id);
            if problem.starts_with("this Windows user") {
                problem = "cannot be decrypted".into();
            }
            json!([id.unwrap_or_default(), problem])
        }
        ("PortUniqueFromRegKey", 2) => {
            let system = Fake::new("unused");
            fill_registry(&system, &args[0])?;
            let id = registry_id(&system, text(1)?);
            let problem = match &id {
                Ok(_) => String::new(),
                Err(error) => match error.cause() {
                    Some(cause) => format!("{cause:?}"),
                    None => error.to_string(),
                },
            };
            json!([id.unwrap_or_default(), problem])
        }
        ("PortParseRockstarEmail", 1) => json!(rockstar_email(text(0)?).unwrap_or_default()),
        ("PortValidateDescriptorJSONUniqueID", 1) => {
            return Some(
                check_protected_id(text(0)?)
                    .map(|()| Value::Null)
                    .map_err(|error| error.to_string()),
            );
        }
        ("PortSelectDescriptorJSON", 2) => {
            let selector = JsonSelector {
                file: "",
                path: text(1)?,
                part: Part::Whole,
            };
            let id = selector.select(text(0)?).map(Value::from);
            return Some(id.map_err(|error| error.to_string()));
        }
        // It is a part of `select.rs`.
        ("PortParseDescriptorJSONQuery", 1) => return recipe_select::call(function, args),
        _ => return None,
    };
    Some(Ok(result))
}
