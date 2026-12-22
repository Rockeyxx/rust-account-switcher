use raswitcher_core::error::Error;
use raswitcher_core::fsutil::has_pattern;
use raswitcher_core::paths::{self, Context};
use raswitcher_core::safe_delete::{
    check, fixed_part, has_placeholder, is_in, is_root, matches, placeholder_folders, resolve,
};
use serde_json::{Value, json};

use super::Answer;
use super::environment::Environment;
use super::files::Files;

pub fn call(function: &str, args: &[Value]) -> Option<Answer> {
    let text = |index: usize| args.get(index)?.as_str();
    let files = || Files::new(args.first()?);
    let result = match (function, args.len()) {
        ("PortHasGlobMeta", 1) => json!(has_pattern(text(0)?)),
        ("PortHasPlaceholderToken", 1) => json!(has_placeholder(text(0)?)),
        ("PortStaticCachePathPrefix", 1) => json!(fixed_part(text(0)?)),
        ("PortIsVolumeRoot", 1) => json!(is_root(text(0)?)),
        ("PortSamePath", 2) => json!(is_in(text(0)?, text(1)?) && is_in(text(1)?, text(0)?)),
        // `folder_placeholders` does this.
        ("PortChildPathIfBase", 2) => match text(0)?.trim() {
            "" => json!(""),
            base => json!(paths::join(base, text(1)?)),
        },
        ("PortValidateDeleteTargetPath", 1) => {
            match check(text(0)?, &Environment::read(&json!({}))?, "") {
                Ok(()) => Value::Null,
                Err(error) => return Some(Err(error.to_string())),
            }
        }
        ("PortExpandDeletePatternMatches", 2) => {
            let files = files()?;
            let found = matches(&files.put_in(text(1)?)).unwrap();
            let found = found
                .iter()
                .map(|path| files.take_out(path.to_str().unwrap()));
            json!(found.collect::<Vec<_>>())
        }
        ("PortResolveSafeDeletePattern", 5) => {
            let files = files()?;
            let launcher_folder = files.put_in(text(3)?);
            let context = Context {
                launcher_folder: &launcher_folder,
                unique_id: text(4)?,
                ..Context::default()
            };
            let path = resolve(
                &files.put_in(text(2)?),
                &files.environment(&args[1])?,
                &context,
            );
            match path {
                Ok(path) => json!(files.take_out(&path.unwrap_or_default())),
                Err(error) => return Some(failed(&files, &error)),
            }
        }
        ("PortCachePlaceholderBases", 4) => {
            let files = files()?;
            let launcher_folder = files.put_in(text(3)?);
            let context = Context {
                launcher_folder: &launcher_folder,
                ..Context::default()
            };
            match placeholder_folders(text(2)?, &files.environment(&args[1])?, &context) {
                Ok(folders) => {
                    let mut folders: Vec<_> = folders.iter().map(|f| files.take_out(f)).collect();
                    folders.sort();
                    // An empty list is `null` in Go.
                    json!((!folders.is_empty()).then_some(folders))
                }
                Err(error) => return Some(failed(&files, &error)),
            }
        }
        _ => return None,
    };
    Some(Ok(result))
}

fn failed(files: &Files, error: &Error) -> Answer {
    Err(files.take_out(&error.to_string()))
}
