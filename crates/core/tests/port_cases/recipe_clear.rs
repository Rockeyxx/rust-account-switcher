use std::collections::BTreeMap;
use std::path::Path;

use raswitcher_core::os::{Registry as _, Value as Data};
use raswitcher_core::recipe::clear::{check_no_link, delete_switch_files, has_traversal};
use raswitcher_core::{fsutil, registry};
use serde_json::{Value, json};

use super::Answer;
use super::installation::{Installation, fill_registry, registry_now};

pub fn call(function: &str, args: &[Value]) -> Option<Answer> {
    let text = |index: usize| args.get(index)?.as_str();
    let result = match (function, args.len()) {
        ("PortClearCurrentLogin", 5) => {
            let launcher = Installation::read(args)?;
            let result = launcher.installed().clear();
            json!([launcher.files_now(), launcher.problem(&result)])
        }
        ("PortClearRegistry", 6) => {
            let launcher = Installation::read(args)?;
            fill_registry(&launcher.system, &args[5])?;
            let result = launcher.installed().clear();
            let registry = registry_now(&launcher.system);
            json!([launcher.files_now(), registry, launcher.problem(&result)])
        }
        ("PortClearLoginForAddNew", 5) => {
            let launcher = Installation::read(args)?;
            let installed = launcher.installed();
            let result = installed.add_new_files().and_then(|files| {
                installed.clear()?;
                files.iter().try_for_each(|file| fsutil::remove(file))
            });
            json!([launcher.files_now(), launcher.problem(&result)])
        }
        ("PortResolveSwitchFilesToClear", 6) => {
            let launcher = Installation::read(args)?;
            let values: BTreeMap<String, String> = serde_json::from_value(args[5].clone()).ok()?;
            for (place, folder) in values {
                let place = registry::parse(&place).unwrap();
                let folder = Data::Text(launcher.files.put_in(&folder));
                launcher
                    .system
                    .set_value(&place.key, &place.name, &folder)
                    .unwrap();
            }
            let result = launcher.installed().switch_files();
            let problem = launcher.problem(&result);
            let files = result.unwrap_or_default();
            delete_switch_files(&files);
            let mut files: Vec<_> = files
                .iter()
                .map(|file| launcher.files.take_out(file.to_str().unwrap()))
                .collect();
            files.sort();
            let files = (!files.is_empty()).then_some(files);
            json!([files, launcher.files_now(), problem])
        }
        ("PortValidateCredentialSessionPath", 1) => {
            let result = check_no_link(Path::new(text(0)?));
            return Some(
                result
                    .map(|()| json!(null))
                    .map_err(|error| error.to_string()),
            );
        }
        ("PortHasPathTraversal", 1) => json!(has_traversal(text(0)?)),
        _ => return None,
    };
    Some(Ok(result))
}
