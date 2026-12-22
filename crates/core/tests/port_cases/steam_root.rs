use std::path::Path;

use raswitcher_core::steam::root::{
    candidates, find, folder_of, login_users, program, program_name, recipe, usual_folder,
};
use serde_json::{Value, json};

use super::Answer;
use super::environment::Environment;
use super::files::Files;

pub fn call(function: &str, args: &[Value]) -> Option<Answer> {
    let text = |index: usize| args.get(index)?.as_str();
    let result = match (function, args.len()) {
        ("PortResolveInstallFolder" | "PortInstallRoot" | "PortAccountsRoot", 3) => {
            let files = Files::new(&args[0])?;
            let chosen = files.put_in(text(2)?);
            let folders = files.environment(&args[1])?;
            let found = if function == "PortAccountsRoot" {
                find(&folders, Some(&chosen))
            } else {
                candidates(&folders, Some(&chosen)).into_iter().next()
            };
            json!(files.take_out(found.unwrap_or_default().to_str()?))
        }
        ("PortSteamExeFromCatalog", 2) => {
            let files = Files::new(&args[0])?;
            let found = recipe().installed_program(&files.environment(&args[1])?);
            json!(files.take_out(found.unwrap_or_default().to_str()?))
        }
        ("PortSteamExeBaseName", 1) => json!(program_name(&Environment::read(&args[0])?)),
        ("PortFileExists", 2) => {
            let files = Files::new(&args[0])?;
            json!(Path::new(&files.put_in(text(1)?)).is_file())
        }
        ("PortSteamRootCandidates", 2) => {
            let files = Files::new(&Value::Null)?;
            let chosen = files.put_in(text(1)?);
            let found = candidates(&files.environment(&args[0])?, Some(&chosen));
            let found = found.iter().map(|f| files.take_out(f.to_str().unwrap()));
            match found.collect::<Vec<_>>() {
                found if found.is_empty() => Value::Null,
                found => json!(found),
            }
        }
        ("PortSteamExePath", 3) => {
            let files = Files::new(&args[0])?;
            let folder = files.put_in(text(2)?);
            let found = program(&files.environment(&args[1])?, &folder);
            json!(files.take_out(&found.unwrap_or_default()))
        }
        ("PortDefaultFolderPath", 1) => {
            json!(usual_folder(&Environment::read(&args[0])?).unwrap_or_default())
        }
        ("NormalizeFolderPath", 1) => json!(folder_of(text(0)?)),
        ("LoginUsersPath", 1) => json!(login_users(Path::new(text(0)?)).to_str()?),
        _ => return None,
    };
    Some(Ok(result))
}
