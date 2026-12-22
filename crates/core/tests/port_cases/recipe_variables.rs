use raswitcher_core::error::Error;
use raswitcher_core::paths::{self, Context};
use raswitcher_core::recipe::catalog::Recipe;
use raswitcher_core::recipe::variables::{
    NEWEST_FILE, Reader, SQLITE, Variables, after, battle_net_id, fill_in, is_selector,
    part_before_pattern,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::Answer;
use super::environment::Environment;
use super::files::Files;

/// `PortRecipe` in Go explains the fields.
#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct PortRecipe {
    variables: Option<Variables>,
    login_files: Option<Variables>,
    #[serde(rename = "UserID")]
    user_id: String,
    launcher: String,
    #[serde(rename = "UniqueID")]
    unique_id: String,
    account: String,
}

pub fn call(function: &str, args: &[Value]) -> Option<Answer> {
    let text = |index: usize| args.get(index)?.as_str();
    let known = |index: usize| -> Option<Variables> {
        let known: Option<_> = serde_json::from_value(args.get(index)?.clone()).ok()?;
        Some(known.unwrap_or_default())
    };
    let result = match (function, args.len()) {
        ("PortResolveDescriptorVariables", 3) => {
            with_reader(&args[0], &args[1], &args[2], |reader, files| {
                shown(reader.variables(), files)
            })?
        }
        ("PortResolveDescriptorValue", 5) => {
            let (raw, known) = (text(3)?, known(4)?);
            with_reader(&args[0], &args[1], &args[2], |reader, files| {
                let value = reader.value(&files.put_in(raw), &known);
                json!(files.take_out(&value.unwrap_or_default()))
            })?
        }
        ("PortResolveBuiltInRuntimeVariables", 5) => {
            let (launcher, mut known) = (text(3)?, known(4)?);
            with_reader(&args[0], &args[1], &args[2], |reader, files| {
                reader.add_user_id(launcher, &mut known);
                shown(known, files)
            })?
        }
        ("PortMapLivePathToSavedPath", 3) => {
            with_reader(&json!([]), &args[0], &args[1], |reader, files| {
                let account = reader.saved.unwrap_or_default();
                let place = reader.saved_place(&files.put_in(args[2].as_str().unwrap()), account);
                json!(files.take_out(&place.unwrap_or_default()))
            })?
        }
        ("PortResolveLatestModifiedFileValue", 3) => {
            read_with(args, NEWEST_FILE, |reader, pattern| {
                reader.newest_file(pattern)
            })?
        }
        ("PortResolveSQLiteValue", 3) => {
            read_with(args, SQLITE, |reader, query| reader.sqlite_value(query))?
        }
        ("PortNonGlobPrefix", 1) => json!(part_before_pattern(text(0)?)),
        ("PortParseBattleNetAccountIDFromLogData", 1) => {
            json!(battle_net_id(text(0)?).unwrap_or_default())
        }
        ("PortExpandDescriptorVariables", 2) => json!(fill_in(text(0)?, &known(1)?)),
        ("PortExpandWithDescriptorVariables", 4) => {
            let context = Context {
                launcher_folder: text(3)?,
                ..Context::default()
            };
            let path = paths::expand_with(text(1)?, &Environment::read(&args[0])?, &context);
            json!(fill_in(&path.unwrap_or_default(), &known(2)?))
        }
        ("PortIsDescriptorSelector", 1) => json!(is_selector(text(0)?)),
        _ => return None,
    };
    Some(Ok(result))
}

fn with_reader(
    files: &Value,
    variables: &Value,
    recipe: &Value,
    call: impl FnOnce(&Reader, &Files) -> Value,
) -> Option<Value> {
    let files = Files::new(files)?;
    let environment = files.environment(variables)?;
    let asked: PortRecipe = serde_json::from_value(recipe.clone()).ok()?;
    let put_in = |(name, text): (String, String)| (name, files.put_in(&text));
    let mut recipe = Recipe::default();
    let login_files = asked.login_files.unwrap_or_default().into_iter();
    recipe.login_files = login_files
        .map(|(live, saved)| (files.put_in(&live), saved))
        .collect();
    let variables = asked.variables.unwrap_or_default().into_iter();
    recipe.extras.variables = variables.map(put_in).collect();
    recipe.extras.built_in_user_id = files.put_in(&asked.user_id);
    let (launcher_folder, account) = (files.put_in(&asked.launcher), files.put_in(&asked.account));
    let reader = Reader {
        recipe: &recipe,
        folders: &environment,
        context: Context {
            launcher_folder: &launcher_folder,
            unique_id: &asked.unique_id,
            ..Context::default()
        },
        saved: (!account.is_empty()).then_some(&account),
    };
    Some(call(&reader, &files))
}

fn shown(variables: Variables, files: &Files) -> Value {
    let shown = |(name, value): (String, String)| (name, files.take_out(&value));
    json!(variables.into_iter().map(shown).collect::<Variables>())
}

/// The value, whether it begins with the word, and the problem.
fn read_with(
    args: &[Value],
    word: &str,
    read: impl FnOnce(&Reader, &str) -> raswitcher_core::error::Result<String>,
) -> Option<Value> {
    let text = args[2].as_str()?;
    with_reader(&args[0], &args[1], &json!({}), |reader, files| {
        let text = files.put_in(text);
        let Some(rest) = after(text.trim(), word) else {
            return json!(["", false, ""]);
        };
        match read(reader, rest) {
            Ok(value) => json!([files.take_out(&value), true, ""]),
            Err(Error::Unexpected(problem)) if !problem.contains("query") => {
                json!(["", true, problem])
            }
            Err(_) => json!(["", true, "sqlite"]),
        }
    })
}
