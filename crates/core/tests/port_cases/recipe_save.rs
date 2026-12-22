use std::fs;
use std::path::Path;

use raswitcher_core::error::{Error, Result};
use raswitcher_core::recipe::Installed;
use raswitcher_core::recipe::save::check_required;
use raswitcher_core::recipe::select::{JsonSelector, Part};
use serde_json::{Value, json};

use super::Answer;
use super::installation::{Installation, all_files, fill_registry, id_problem};

pub fn call(function: &str, args: &[Value]) -> Option<Answer> {
    let text = |index: usize| args.get(index)?.as_str();
    let result = match (function, args.len()) {
        ("PortSaveCurrentAfterKill", 5) => saved(&Installation::read(args)?),
        ("PortSaveRegistry", 6) => {
            let launcher = Installation::read(args)?;
            fill_registry(&launcher.system, &args[5])?;
            saved(&launcher)
        }
        ("PortValidateLiveLoginFiles", 2) => {
            let launcher = Installation::with_files(&args[0])?;
            let required: Option<Vec<String>> = serde_json::from_value(args[1].clone()).ok()?;
            let required = required.unwrap_or_default();
            let result = check_required(&required, |raw| {
                launcher.installed().expand(&launcher.files.put_in(raw))
            });
            json!(launcher.problem(&result))
        }
        ("PortValidateSavedLoginFiles", 6) => {
            let launcher = Installation::read(args)?;
            let saved = launcher.files.put_in(text(5)?);
            let result = launcher.installed().check_saved(Path::new(&saved));
            json!(launcher.problem(&result))
        }
        ("PortSelectJSONLoginValue", 5) => {
            let part = match (args[2].as_bool()?, args[3].as_bool()?) {
                (false, false) => Part::Whole,
                (true, _) => Part::First(text(4)?),
                (false, true) => Part::Last(text(4)?),
            };
            let selector = JsonSelector {
                file: "",
                path: text(1)?,
                part,
            };
            json!(selector.text_in(text(0)?))
        }
        ("PortEnsureUniqueIDOnSave", 2) => {
            let launcher = Installation::with_id_file(&args[0], text(1)?)?;
            let file = launcher.files.put_in(text(1)?);
            let id = own_id(launcher.installed());
            let mut content = fs::read_to_string(file).unwrap_or_default();
            let problem = launcher.problem(&id);
            let mut id = id.unwrap_or_default();
            if is_new(&id) && content == id {
                id = "{new id}".into();
                content.clone_from(&id);
            }
            json!([id, content, problem])
        }
        _ => return None,
    };
    Some(Ok(result))
}

fn is_new(id: &str) -> bool {
    id.len() == 16 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn own_id(launcher: Installed<'_>) -> Result<String> {
    match launcher.unique_id() {
        Ok(id) if !id.is_empty() => Ok(id),
        _ => launcher.give_id(None),
    }
}

/// The steps in the order of `saveCurrentAfterKill`.
fn save(launcher: Installed<'_>, login: &Path) -> Result<()> {
    check_required(&launcher.recipe.required_login_files, |raw| {
        launcher.expand(raw)
    })?;
    let id = if launcher.makes_own_id() {
        own_id(launcher)?
    } else {
        launcher.unique_id()?
    };
    if id.is_empty() {
        return Err(Error::unexpected(
            "no current account ID found; sign in to the launcher before saving",
        ));
    }
    launcher.copy_login(login)?;
    launcher.check_saved(login)
}

fn saved(launcher: &Installation) -> Value {
    let login = launcher.files.put_in("{root}/LoginCache/new");
    fs::create_dir_all(&login).unwrap();
    let result = save(launcher.installed(), Path::new(&login));
    let problem = id_problem(launcher.problem(&result));
    if result.is_err() {
        return json!([null, problem]);
    }
    let files = all_files(Path::new(&login), |text| launcher.files.take_out(text));
    let files = files.into_iter().map(|file| match file.split_once('=') {
        Some((name, content)) if is_new(content) => format!("{name}={{new id}}"),
        _ => file,
    });
    json!([files.collect::<Vec<_>>(), problem])
}
