use std::fs;
use std::path::{Path, PathBuf};

use raswitcher_core::launcher::Picture;
use raswitcher_core::recipe::catalog::CATALOG;
use raswitcher_core::recipe::pictures::{
    file_named_in, is_address, largest_file, names_empty_variable,
};
use serde_json::{Value, json};

use super::Answer;
use super::installation::{Installation, id_problem};

pub fn call(function: &str, args: &[Value]) -> Option<Answer> {
    let text = |index: usize| args.get(index)?.as_str();
    let result = match (function, args.len()) {
        ("PortSaveProfileImage", 5) => {
            let launcher = with_real_recipe(text(0)?, &args[1..4])?;
            let picture = launcher.installed().any_picture(text(4)?, None);
            let place = match picture {
                Some(Picture::Url(address)) => address,
                Some(Picture::File(file)) => file.to_string_lossy().into_owned(),
                None => String::new(),
            };
            json!(launcher.files.take_out(&place))
        }
        ("PortPlatformSuggestedSaveName", 4) => {
            let launcher = with_real_recipe(text(0)?, &args[1..4])?;
            let name = launcher.installed().account_name();
            let problem = id_problem(launcher.problem(&name));
            let name = name.ok().flatten().unwrap_or_default();
            json!([launcher.files.take_out(&name), problem])
        }
        ("PortProfilePicFromFile", 4) => {
            let launcher = with_files(&args[0], &args[1], "")?;
            let files = launcher.files.put_in(text(2)?);
            let files = launcher.installed().expand(&files);
            shown(&launcher, file_named_in(&files, text(3)?))
        }
        ("PortProfilePicPathResolved", 5) => {
            let launcher = with_files(&args[0], &args[1], text(3)?)?;
            let path = launcher.files.put_in(text(2)?);
            let installed = launcher.installed();
            let mut reader = installed.reader(None);
            reader.context.unique_id = text(4)?;
            shown(&launcher, largest_file(&reader, path.trim()))
        }
        ("PortRemoteProfilePicTemplate", 1) => json!(is_address(text(0)?)),
        ("PortReferencesEmptyDescriptorVariable", 2) => {
            let variables: Option<_> = serde_json::from_value(args[1].clone()).ok()?;
            json!(names_empty_variable(
                text(0)?,
                &variables.unwrap_or_default()
            ))
        }
        _ => return None,
    };
    Some(Ok(result))
}

fn shown(launcher: &Installation, file: Option<PathBuf>) -> Value {
    let file = file.unwrap_or_default();
    json!(launcher.files.take_out(&file.to_string_lossy()))
}

fn with_files(files: &Value, variables: &Value, folder: &str) -> Option<Installation> {
    let recipe = json!("{}");
    let launcher = Installation::read(&[
        json!("Example"),
        recipe,
        files.clone(),
        variables.clone(),
        json!(folder),
    ])?;
    fill_in_root(&launcher);
    Some(launcher)
}

fn with_real_recipe(key: &str, args: &[Value]) -> Option<Installation> {
    let [files, variables, folder] = args else {
        return None;
    };
    let mut launcher = with_files(files, variables, folder.as_str()?)?;
    launcher.set_recipe(key, CATALOG.recipe(key).unwrap().clone());
    Some(launcher)
}

/// In Go, `newPortPictures` does the same.
fn fill_in_root(launcher: &Installation) {
    let root = launcher.files.put_in("{root}");
    let mut folders = vec![PathBuf::from(&root)];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                fill_in(&path, &root);
            }
        }
    }
}

fn fill_in(file: &Path, root: &str) {
    let content = fs::read(file).unwrap();
    // The databases and caches are no text.
    if let Ok(text) = String::from_utf8(content)
        && text.contains("{root}")
    {
        fs::write(file, text.replace("{root}", root)).unwrap();
    }
}
