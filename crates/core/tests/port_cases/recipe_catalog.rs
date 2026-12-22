use raswitcher_core::error::Error;
use raswitcher_core::recipe::catalog::{CATALOG, Catalog, Closing, Recipe, split_args};
use serde_json::{Value, json};

use super::Answer;
use super::environment::Environment;
use super::files::Files;

pub fn call(function: &str, args: &[Value]) -> Option<Answer> {
    let text = |index: usize| args.get(index)?.as_str();
    let result = match (function, args.len()) {
        ("PortParsePlatformNames", 1) => match with_catalog(text(0)?, |c| Ok(json!(c.names()))) {
            Ok(names) => json!([names, ""]),
            Err(problem) => json!([null, problem]),
        },
        ("PortParseDescriptor", 2) => recipe(text(0)?, text(1)?, all_fields),
        ("PortParsePlatformEntry" | "PortToPlatformEntry", 2) => {
            recipe(text(0)?, text(1)?, |recipe| {
                json!([
                    recipe.exe_location_default,
                    recipe.get_path_from_shortcut_named,
                    recipe.exes_to_end
                ])
            })
        }
        ("PortUnmarshalJSON", 1) => {
            // No text at all is no JSON, and the function gets it only in Go.
            let data = if text(0)?.trim().is_empty() {
                "null"
            } else {
                text(0)?
            };
            let catalog = format!(r#"{{"Platforms":{{"X":{{"ExeLocationDefault":{data}}}}}}}"#);
            match Catalog::parse(&catalog) {
                Ok(catalog) => json!([catalog.recipe("X").unwrap().exe_location_default, ""]),
                Err(_) => json!([null, "invalid"]),
            }
        }
        ("PortPrimaryExeName", 2) => {
            let folders = Environment::read(&args[0])?;
            json!(
                with_programs(&args[1])?
                    .program_name(&folders)
                    .unwrap_or_default()
            )
        }
        ("PortFirstExpanded", 2) => {
            let folders = Environment::read(&args[0])?;
            json!(
                with_programs(&args[1])?
                    .usual_program(&folders)
                    .unwrap_or_default()
            )
        }
        ("PortFirstExistingExe", 3) => {
            let files = Files::new(&args[0])?;
            let mut recipe = with_programs(&args[2])?;
            for path in &mut recipe.exe_location_default {
                *path = files.put_in(path);
            }
            let program = recipe.installed_program(&files.environment(&args[1])?);
            let program = program.unwrap_or_default();
            json!(files.take_out(program.to_str()?))
        }
        ("NormalizeClosingMethod" | "PortNormalizeClosingMethodForOS", 1) => {
            json!(format!("{:?}", Closing::from_name(text(0)?)))
        }
        ("DescriptorClosingPolicy", 1) => match CATALOG.recipe(text(0)?) {
            Ok(recipe) => json!([
                format!("{:?}", recipe.closing()),
                recipe.extras.force_closing_method
            ]),
            Err(_) => json!(["Combined", false]),
        },
        ("LaunchArgTokens", 1) => json!(split_args(text(0)?)),
        _ => return None,
    };
    Some(Ok(result))
}

fn with_programs(paths: &Value) -> Option<Recipe> {
    Some(Recipe {
        exe_location_default: serde_json::from_value(paths.clone()).ok()?,
        ..Recipe::default()
    })
}

/// An empty text stands for the real file. The words of the JSON library are not compared.
fn with_catalog(
    json: &str,
    read: impl FnOnce(&Catalog) -> Result<Value, Error>,
) -> Result<Value, String> {
    let result = if json.is_empty() {
        read(&CATALOG)
    } else {
        Catalog::parse(json).and_then(|catalog| read(&catalog))
    };
    result.map_err(|error| match error.to_string() {
        text if text.starts_with("read Platforms.json: ") => "invalid".into(),
        text => text,
    })
}

fn recipe(json: &str, name: &str, fields: fn(&Recipe) -> Value) -> Value {
    match with_catalog(json, |catalog| catalog.recipe(name).map(fields)) {
        Ok(recipe) => json!([recipe.to_string(), ""]),
        Err(problem) => json!(["", problem]),
    }
}

fn all_fields(recipe: &Recipe) -> Value {
    let mut to_clear = recipe.path_list_to_clear.clone();
    to_clear.sort();
    let extras = &recipe.extras;
    let overrides: Vec<_> = extras
        .config_overrides
        .iter()
        .map(|o| json!({"File": o.file, "Format": o.format, "Path": o.path, "Value": o.value}))
        .collect();
    let session = extras.credential_session.as_ref().map(|session| {
        json!({
            "Target": session.target,
            "FallbackTokenSelector": session.fallback_token_selector,
            "SnapshotFile": session.snapshot_file,
            "JSONFiles": session.json_files,
        })
    });
    json!({
        "ExeLocationDefault": recipe.exe_location_default,
        "ExeExtraArgs": recipe.exe_extra_args,
        "GetPathFromShortcutNamed": recipe.get_path_from_shortcut_named,
        "ExesToEnd": recipe.exes_to_end,
        "PathListToClear": to_clear,
        "AddNewFilesToClear": recipe.add_new_files_to_clear,
        "SwitchFilesToClear": recipe.switch_files_to_clear,
        "LoginFiles": recipe.login_files,
        "AllFilesRequired": recipe.all_files_required,
        "RequiredLoginFiles": recipe.required_login_files,
        "DisabledByDefault": recipe.disabled_by_default,
        "ExitBeforeInteract": recipe.exit_before_interact,
        "ExitBeforeSave": recipe.exit_before_save,
        "RegDeleteOnClear": recipe.reg_delete_on_clear,
        "UniqueIdFile": recipe.unique_id_file,
        "UniqueIdMethod": recipe.unique_id_method,
        "UniqueIdRegex": recipe.unique_id_regex,
        "Extras": {
            "ConfigOverrides": overrides,
            "CredentialSession": session,
            "CachePaths": extras.cache_paths,
            "variables": extras.variables,
            "ProfilePicPath": extras.profile_pic_path,
            "ProfilePicFromFile": extras.profile_pic_from_file,
            "ProfilePicRegex": extras.profile_pic_regex,
            "BuiltInUsernameFile": extras.built_in_username_file,
            "BuiltInUsernameFileFallbacks": extras.built_in_username_file_fallbacks,
            "BuiltInUsernameJSONPath": extras.built_in_username_json_path,
            "BuiltInUsernameJSONMatchPath": extras.built_in_username_json_match_path,
            "BuiltInProfileImageFile": extras.built_in_profile_image_file,
            "BuiltInProfileImageFileFallbacks": extras.built_in_profile_image_file_fallbacks,
            "BuiltInUserId": extras.built_in_user_id,
            "ClosingMethod": extras.closing_method,
            "ForceClosingMethod": extras.force_closing_method,
            "QuitArgs": extras.quit_args,
        },
    })
}
