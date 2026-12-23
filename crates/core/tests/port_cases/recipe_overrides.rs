use raswitcher_core::recipe::catalog::ConfigOverride;
use raswitcher_core::recipe::overrides::patch;
use raswitcher_core::recipe::select::yaml_to_json;
use serde_json::{Value, json};

use super::Answer;
use super::installation::Installation;

pub fn call(function: &str, args: &[Value]) -> Option<Answer> {
    let text = |index: usize| args.get(index)?.as_str();
    let result = match (function, args.len()) {
        ("PortPatchConfigValue", 4) => {
            let change = ConfigOverride {
                format: text(1)?.into(),
                path: text(2)?.into(),
                value: text(3)?.into(),
                ..ConfigOverride::default()
            };
            let patched = patch(text(0)?, &change).ok().flatten();
            json!(
                patched
                    .map(|text| yaml_to_json(&text).unwrap())
                    .unwrap_or_default()
            )
        }
        ("PortApplyConfigOverrides", 5) => {
            let launcher = Installation::read(args)?;
            let result = launcher.installed().apply_overrides();
            let files = launcher
                .files_now()
                .into_iter()
                .map(|file| match file.split_once('=') {
                    Some((name, content)) if name.ends_with(".yaml") => {
                        format!("{name}={}", yaml_to_json(content).unwrap())
                    }
                    _ => file,
                });
            json!([files.collect::<Vec<_>>(), launcher.problem(&result)])
        }
        _ => return None,
    };
    Some(Ok(result))
}
