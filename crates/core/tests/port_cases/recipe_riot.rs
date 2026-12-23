use raswitcher_core::recipe::riot::{Lockfile, is_riot_call};
use serde_json::{Value, json};

use super::Answer;
use super::installation::Installation;

const PORT: &str = "50001";

pub fn call(function: &str, args: &[Value]) -> Option<Answer> {
    let result = match (function, args.len()) {
        ("PortParseRiotLockfile", 1) => match Lockfile::parse(args[0].as_str()?) {
            Ok(lockfile) => json!([lockfile.port, lockfile.password, ""]),
            Err(error) => json!([0, "", error.to_string()]),
        },
        ("PortIsRiotClientAPI", 1) => json!(is_riot_call(args[0].as_str()?)),
        ("PortRiotClientValue", 6) => {
            let files: Vec<String> = serde_json::from_value(args[0].clone()).ok()?;
            let files: Vec<_> = files.iter().map(|f| f.replace("{port}", PORT)).collect();
            let launcher = Installation::read(&[
                json!("Example"),
                json!("{}"),
                json!(files),
                args[1].clone(),
                json!(""),
            ])?;
            let (text, id) = (args[2].as_str()?, args[3].as_str()?);
            let (status, answer) = (args[4].as_u64()?, args[5].as_str()?);
            // The first question only shows which address is asked.
            let _ = launcher.installed().riot_value(text, id);
            let asked = launcher.system.asked().pop();
            if let (Some(address), 200) = (&asked, status) {
                launcher.system.answer(address, answer);
            }
            let result = launcher.installed().riot_value(text, id);
            let problem = match (&asked, &result) {
                (Some(_), Err(_)) if status != 200 => "no answer".into(),
                _ => launcher.problem(&result),
            };
            let start = format!("https://127.0.0.1:{PORT}");
            let asked = asked.map(|address| address.replace(&start, "riot:secret "));
            json!([
                result.unwrap_or_default(),
                asked.unwrap_or_default(),
                problem
            ])
        }
        _ => return None,
    };
    Some(Ok(result))
}
