use std::fs;
use std::path::{MAIN_SEPARATOR_STR, Path, PathBuf};

use raswitcher_core::error::Error;
use raswitcher_core::paths::Context;
use raswitcher_core::recipe::catalog::Recipe;
use raswitcher_core::recipe::session_paths::{Aside, SessionFolders, is_same, overlap};
use serde_json::{Value, json};

use super::Answer;
use super::files::Files;

const PREFIX: &str = ".raswitcher-session-reset-";

pub fn call(function: &str, args: &[Value]) -> Option<Answer> {
    let text = |index: usize| args.get(index)?.as_str();
    let result = match (function, args.len()) {
        ("PortSameSessionPath", 2) => json!(is_same(text(0)?, text(1)?)),
        ("PortSessionPathsOverlap", 2) => json!(overlap(text(0)?, text(1)?)),
        ("PortSessionPaths", 7) => json!(steps(args)?),
        _ => return None,
    };
    Some(Ok(result))
}

/// `PortSessionPaths` in Go explains the steps.
fn steps(args: &[Value]) -> Option<Vec<String>> {
    let files = Files::new(&args[0])?;
    let list = |index: usize| -> Option<Vec<String>> {
        let list: Option<Vec<String>> = serde_json::from_value(args[index].clone()).ok()?;
        let list = list.unwrap_or_default();
        Some(list.iter().map(|text| files.put_in(text)).collect())
    };
    let environment = files.environment(&args[1])?;
    let mut recipe = Recipe {
        path_list_to_clear: list(2)?,
        ..Recipe::default()
    };
    recipe.extras.cache_paths = list(3)?;
    let launcher_folder = files.put_in(args[4].as_str()?);
    let session = SessionFolders {
        folders: &environment,
        context: Context {
            launcher_folder: &launcher_folder,
            ..Context::default()
        },
    };
    let protected = list(5)?;
    let protected: Vec<_> = protected.iter().map(String::as_str).collect();
    let steps: Vec<String> = serde_json::from_value(args[6].clone()).ok()?;

    let mut said = Vec::new();
    let mut asides: Vec<Aside> = Vec::new();
    let mut restored: Vec<Aside> = Vec::new();
    let mut planned = false;
    let mut holders = Vec::new();
    for step in steps {
        let (name, argument) = step.split_once(':').unwrap_or((&step, ""));
        let argument = real(&files, &holders, argument);
        let mut result = String::new();
        let outcome = match name {
            "prepare" => session.prepare(&recipe, &protected).map(|new| {
                asides = new;
                let new = asides.iter().map(|aside| aside.backup.parent().unwrap());
                holders.extend(new.map(Path::to_owned));
                for aside in &asides {
                    let (path, backup) = (aside.path.display(), aside.backup.display());
                    result += &shown(&files, &holders, &format!(" {path}|{backup}"));
                }
            }),
            "plan" => {
                if !planned {
                    asides.clear();
                }
                let (path, backup) = argument.split_once('|').unwrap();
                asides.push(Aside {
                    path: path.into(),
                    backup: backup.into(),
                });
                Ok(())
            }
            "move" => session.move_aside(&asides),
            "restore" => {
                let outcome;
                (restored, outcome) = session.restore(&asides);
                for aside in &restored {
                    result += &shown(&files, &holders, &format!(" {}", aside.path.display()));
                }
                outcome
            }
            "revert" => session.revert(&restored),
            "discard" => session.discard(&asides),
            "write" => {
                let file = PathBuf::from(argument);
                fs::create_dir_all(file.parent().unwrap()).unwrap();
                fs::write(file, "new").unwrap();
                Ok(())
            }
            "remove" => {
                raswitcher_core::fsutil::remove(Path::new(&argument)).unwrap();
                Ok(())
            }
            _ => panic!("{step}"),
        };
        if name == "prepare" && outcome.is_err() {
            asides.clear();
        }
        planned = name == "plan";
        if let Err(error) = outcome {
            let text = match &error {
                Error::System { tried, .. } => {
                    format!(" {tried}: {:?}", error.cause().unwrap())
                }
                error => format!(" {error}"),
            };
            result += &shown(&files, &holders, &text);
        }
        said.push(format!("{name}:{result}"));
        let root = files.put_in("{root}");
        let mut found = vec!["./".to_owned()];
        all_files(Path::new(&root), "", &mut found);
        let mut found: Vec<_> = found.iter().map(|f| shown(&files, &holders, f)).collect();
        found.sort();
        said.push(found.join(" "));
    }
    Some(said)
}

/// The first holder that was prepared is `{0}` in the recorded call.
fn real(files: &Files, holders: &[PathBuf], text: &str) -> String {
    let mut text = files.put_in(text);
    for (index, holder) in holders.iter().enumerate() {
        let name = holder.file_name().unwrap().to_str().unwrap();
        text = text.replace(&format!("{{{index}}}"), name);
    }
    text.replace("{prefix}", PREFIX)
        .replace('/', MAIN_SEPARATOR_STR)
}

fn shown(files: &Files, holders: &[PathBuf], text: &str) -> String {
    let mut text = files.take_out(text);
    // From the last one, because a holder can get the name of one that is gone.
    for (index, holder) in holders.iter().enumerate().rev() {
        // Holders in different folders can have the same name.
        let inside = holder.strip_prefix(files.put_in("{root}")).unwrap();
        let sign = inside.with_file_name(format!("{{{index}}}"));
        text = text.replace(inside.to_str().unwrap(), sign.to_str().unwrap());
        // The recipe can write the folder in capitals.
        let name = holder.file_name();
        if holders
            .iter()
            .filter(|other| other.file_name() == name)
            .count()
            == 1
        {
            let name = name.unwrap().to_str().unwrap();
            text = text.replace(name, &format!("{{{index}}}"));
        }
    }
    text.replace(PREFIX, "{prefix}").replace('\\', "/")
}

fn all_files(folder: &Path, inside: &str, found: &mut Vec<String>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap();
        let name = format!("{inside}{name}");
        if path.is_dir() {
            let name = name + MAIN_SEPARATOR_STR;
            all_files(&path, &name, found);
            // Go writes `/` behind the name of a folder on both systems.
            found.push(name[..name.len() - 1].to_owned() + "/");
        } else {
            let content = fs::read_to_string(&path).unwrap();
            found.push(format!("{name}={content}"));
        }
    }
}
