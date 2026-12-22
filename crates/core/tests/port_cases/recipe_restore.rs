use std::path::Path;

use raswitcher_core::error::{Error, Result};
use raswitcher_core::recipe::restore::read_dump;
use serde_json::{Value, json};

use super::Answer;
use super::files::Files;
use super::installation::{Installation, fill_registry, registry_now};

pub fn call(function: &str, args: &[Value]) -> Option<Answer> {
    let result = match (function, args.len()) {
        ("PortLogin", 5) => {
            let launcher = Installation::read(args)?;
            let result = restore(&launcher);
            json!([launcher.files_now(), launcher.problem(&result)])
        }
        ("PortLoginRegistry", 6) => {
            let launcher = Installation::read(args)?;
            fill_registry(&launcher.system, &args[5])?;
            let result = restore(&launcher);
            let registry = registry_now(&launcher.system);
            json!([launcher.files_now(), registry, launcher.problem(&result)])
        }
        ("PortReadRegistryDump", 1) => {
            let files = Files::new(&args[0])?;
            match read_dump(Path::new(&files.put_in("{root}"))) {
                Ok(dump) => json!([serde_json::to_string(&dump).unwrap(), ""]),
                Err(_) => json!(["", "invalid"]),
            }
        }
        _ => return None,
    };
    Some(Ok(result))
}

fn restore(launcher: &Installation) -> Result<()> {
    let key = launcher.installed().key;
    let login = format!("{{root}}/LoginCache/{key}/Player");
    let login = launcher.files.put_in(&login);
    let login = Path::new(&login);
    launcher.installed().check_saved(login).map_err(|error| {
        Error::unexpected(format!(
            "saved session for \"Player\" is incomplete: {error}"
        ))
    })?;
    launcher.installed().restore_login(login)
}
