use raswitcher_core::import::{
    data_folder, is_search_folder, portable_folder, search_folders, settings_file, settings_in,
    usual_folder,
};
use serde_json::{Value, json};

use super::Answer;
use super::environment::Environment;
use super::files::Files;
use super::folder::TestFolder;

pub fn call(function: &str, args: &[Value]) -> Option<Answer> {
    let text = |index: usize| args.get(index)?.as_str();
    if (function, args.len()) == ("PortableUserDataDir", 1) {
        return Some(Ok(json!(portable_folder(text(0)?))));
    }
    if (function, args.len()) == ("PortResolveUserDataDir", 4) {
        let files = Files::new(&args[0])?;
        let folders = files.environment(&args[1])?;
        let program = files.put_in(text(2)?);
        let folder = data_folder(Some(&program), &files.put_in(text(3)?), &folders);
        let folder = folder.map(|folder| files.take_out(&folder));
        return Some(Ok(found(folder)));
    }

    let folder = TestFolder::read(&args[0])?;
    let root = folder.text_path("");
    let root = root.trim_end_matches(std::path::MAIN_SEPARATOR);
    let put_in = |text: &str| text.replace("{root}", root);
    let take_out = |path: String| path.replace(root, "{root}");
    let environment = || {
        let mut variables = args[1].clone();
        for variable in variables.as_object_mut()?.values_mut() {
            *variable = put_in(variable.as_str()?).into();
        }
        Environment::read(&variables)
    };
    let shown = |path: std::path::PathBuf| take_out(path.to_str().unwrap().to_owned());
    let result = match (function, args.len()) {
        ("PortDefaultUserDataDir", 2) => found(usual_folder(&environment()?).map(take_out)),
        ("PortDefaultSearchDirs", 3) => {
            let folders = search_folders(Some(&put_in(text(2)?)), &environment()?);
            json!(folders.into_iter().map(take_out).collect::<Vec<_>>())
        }
        ("PortDiscover", 3) => {
            found(settings_file(Some(&put_in(text(2)?)), &environment()?).map(shown))
        }
        ("PortFileInDir", 2) => found(settings_in(&put_in(text(1)?)).map(shown)),
        ("PortIsDefaultUserDataDir", 4) => json!(is_search_folder(
            &put_in(text(2)?),
            Some(&put_in(text(3)?)),
            &environment()?
        )),
        _ => return None,
    };
    Some(Ok(result))
}

/// Go returns an empty text together with `false`.
fn found(path: Option<String>) -> Value {
    json!([path.as_deref().unwrap_or_default(), path.is_some()])
}
