use std::path::{Path, PathBuf};

use raswitcher_core::os::fake::Fake;
use raswitcher_core::steam::root::{
    candidates, find, folder_of, login_users, program_name, recipe,
};
use serde_json::{Value, json};

use super::Answer;
use super::environment::Environment;
use super::files::Files;

pub fn call(function: &str, args: &[Value]) -> Option<Answer> {
    let text = |index: usize| args.get(index)?.as_str();
    let chosen = |chosen: &str| (!chosen.trim().is_empty()).then(|| PathBuf::from(chosen.trim()));
    // It is empty, because TcNo does not ask it.
    let registry = Fake::new("/unused");
    let result = match (function, args.len()) {
        ("PortResolveInstallFolder" | "PortInstallRoot" | "PortAccountsRoot", 3) => {
            let files = Files::new(&args[0])?;
            let chosen = chosen(&files.put_in(text(2)?));
            let folders = files.environment(&args[1])?;
            let found = if function == "PortAccountsRoot" {
                find(&folders, &registry, chosen.as_deref()).map(|steam| steam.folder)
            } else {
                candidates(&folders, &registry, chosen.as_deref())
                    .into_iter()
                    .next()
            };
            json!(files.take_out(found.unwrap_or_default().to_str()?))
        }
        ("PortSteamRootCandidates", 2) => {
            let files = Files::new(&Value::Null)?;
            let chosen = chosen(&files.put_in(text(1)?));
            let found = candidates(&files.environment(&args[0])?, &registry, chosen.as_deref());
            let found = found.iter().map(|f| files.take_out(f.to_str().unwrap()));
            match found.collect::<Vec<_>>() {
                found if found.is_empty() => Value::Null,
                found => json!(found),
            }
        }
        ("PortSteamExeFromCatalog", 2) => {
            let files = Files::new(&args[0])?;
            let found = recipe().installed_program(&files.environment(&args[1])?);
            json!(files.take_out(found.unwrap_or_default().to_str()?))
        }
        ("PortSteamExePath", 3) => {
            let files = Files::new(&args[0])?;
            let folder = PathBuf::from(files.put_in(text(2)?));
            let found = find(
                &files.environment(&args[1])?,
                &registry,
                Some(&folder.join("steam.exe")),
            );
            json!(files.take_out(found?.program.to_str()?))
        }
        ("PortSteamExeBaseName", 1) => json!(program_name(&Environment::read(&args[0])?)),
        ("PortFileExists", 2) => {
            let files = Files::new(&args[0])?;
            json!(Path::new(&files.put_in(text(1)?)).is_file())
        }
        ("PortDefaultFolderPath", 1) => {
            let found = candidates(&Environment::read(&args[0])?, &registry, None);
            json!(found.last()?)
        }
        ("NormalizeFolderPath", 1) => json!(folder_of(text(0)?).unwrap_or_default()),
        ("LoginUsersPath", 1) => json!(login_users(Path::new(text(0)?))),
        _ => return None,
    };
    Some(Ok(result))
}
