use std::path::Path;

use raswitcher_core::error::{Error, Result};
use raswitcher_core::paths::{Context, expand_with};
use raswitcher_core::recipe::select::{
    JSON_EMPTY_VALUE, JSON_SELECT, JSON_SELECT_FIRST, JSON_SELECT_LAST, JsonSelector, Part,
    YamlSelector, has_action, is_yaml_select, json_text, json_value, newest_yaml_file,
    payload_text, read_text, registry_path, replace_json, split_action,
    split_action_with_delimiter, token_claim, token_payload, yaml_to_json,
};
use serde_json::{Value, json};

use super::Answer;
use super::environment::Environment;
use super::files::Files;

pub fn call(function: &str, args: &[Value]) -> Option<Answer> {
    let text = |index: usize| args.get(index)?.as_str();
    let result = match (function, args.len()) {
        ("PortIsREG", 1) => json!(registry_path(text(0)?).is_some()),
        ("PortStripREG", 1) => json!(registry_path(text(0)?).unwrap_or(text(0)?.trim())),
        ("PortIsJSONSelect", 1) => json!(has_action(text(0)?, JSON_SELECT)),
        ("PortIsJSONSelectFirst", 1) => json!(has_action(text(0)?, JSON_SELECT_FIRST)),
        ("PortIsJSONSelectLast", 1) => json!(has_action(text(0)?, JSON_SELECT_LAST)),
        ("PortIsJSONEmptyValue", 1) => json!(has_action(text(0)?, JSON_EMPTY_VALUE)),
        ("PortIsYAMLSelect", 1) => json!(is_yaml_select(text(0)?)),
        ("PortParseJSONSelectWithDelimiter", 2) => {
            match split_action_with_delimiter(text(0)?, text(1)?) {
                Some((delimiter, file, path)) => json!([file, path, delimiter, true]),
                None => json!(["", "", "", false]),
            }
        }
        ("PortParseJSONSelect", 2) => file_and_path(
            split_action_with_delimiter(text(0)?, text(1)?).map(|(_, file, path)| (file, path)),
        ),
        ("PortParseJSONPathAction", 2) => file_and_path(split_action(text(0)?, text(1)?)),
        ("PortParseJSONSelectPlain", 1) => file_and_path(split_action(JSON_SELECT, text(0)?)),
        ("PortParseDescriptorJSONQuery", 1) => {
            return Some(answer(JsonSelector::parse(text(0)?).map(|selector| {
                let (delimiter, first, last) = match selector.part {
                    Part::Whole => ("", false, false),
                    Part::First(delimiter) => (delimiter, true, false),
                    Part::Last(delimiter) => (delimiter, false, true),
                };
                json!([selector.file, selector.path, delimiter, first, last])
            })));
        }
        ("PortSelectValue", 2) => {
            let json = text(1)?;
            let value = JsonSelector::parse(text(0)?).and_then(|s| s.select(json));
            return Some(answer(value.map(Value::from)));
        }
        ("PortParseYAMLSelect", 1) => {
            return Some(answer(YamlSelector::parse(text(0)?).map(|selector| {
                json!([selector.file, selector.path, selector.transforms])
            })));
        }
        ("PortReadYAMLAsJSON", 1) => with_problem(yaml_to_json(text(0)?)),
        ("PortResolveYAMLSelectFile", 1) => {
            let file = newest_yaml_file(text(0)?);
            with_problem(file.map(|file| file.to_str().unwrap().to_owned()))
        }
        ("PortSelectYAMLValue", 2) => {
            let files = Files::new(&args[0])?;
            with_problem(
                YamlSelector::parse(text(1)?)
                    .and_then(|selector| selector.select(&files.put_in(selector.file))),
            )
        }
        ("PortDescriptorJSONFile", 2) => {
            let files = Files::new(&args[0])?;
            with_problem(read_text(
                Path::new(&files.put_in(text(1)?)),
                "descriptor JSON",
            ))
        }
        ("PortExpandPlatformPath", 6) => {
            let context = Context {
                launcher_folder: text(2)?,
                unique_id: text(3)?,
                file_name: text(4)?,
                largest: text(5)?,
            };
            let folders = Environment::read(&args[0])?;
            json!(expand_with(text(1)?, &folders, &context).unwrap_or_default())
        }
        ("PortGJSON", 2) => match json_value(text(0)?, text(1)?) {
            Some(value) => json!([json_text(&value), true]),
            None => json!(["", false]),
        },
        ("PortSJSON", 3) => json!(replace_json(text(0)?, text(1)?, text(2)?).unwrap()),
        ("PortJwtPayload", 1) => json!(token_payload(text(0)?).unwrap_or_default()),
        ("PortJwtClaimString", 2) => json!(payload_text(text(0)?, text(1)?).unwrap_or_default()),
        ("PortJwtClaim", 2) => json!(token_claim(text(0)?, text(1)?).unwrap_or_default()),
        _ => return None,
    };
    Some(Ok(result))
}

fn file_and_path(found: Option<(&str, &str)>) -> Value {
    match found {
        Some((file, path)) => json!([file, path, true]),
        None => json!(["", "", false]),
    }
}

fn answer(result: Result<Value>) -> Answer {
    result.map_err(|error| error.to_string())
}

/// Without paths and the words of a library or of the system.
fn with_problem(result: Result<String>) -> Value {
    let problem = match result {
        Ok(text) => return json!([text, ""]),
        Err(Error::System { tried, .. }) => tried,
        Err(error) => error.to_string(),
    };
    let problem = problem.split(':').next().unwrap();
    json!(["", problem.split(" \"").next()])
}
