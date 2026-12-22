use std::path::Path;

use raswitcher_core::import::index;
use raswitcher_core::import::riot::{Login, convert};
use serde_json::{Value, json};

use super::Answer;
use super::files::Files;
use super::folder::all_in;

pub fn call(function: &str, args: &[Value]) -> Option<Answer> {
    let text = |index: usize| args.get(index)?.as_str();
    let files = Files::new(args.first()?)?;
    let result = match (function, args.len()) {
        ("PortMigrateLegacyRiotAccount", 3) => {
            let data = files.put_in("{root}");
            // TcNo goes on without the list if it cannot read it.
            let known = index::read(&data, "Riot Games").unwrap_or_default().names;
            let saved = Path::new(&data).join("LoginCache/Riot Games/Nova");
            let before = saved.is_dir().then(|| all_in(&saved));
            let into = tempfile::tempdir().unwrap();
            let login = convert(&saved, text(2)?, &known, text(1)?, into.path());
            assert_eq!(saved.is_dir().then(|| all_in(&saved)), before);
            match login {
                Ok(Login::Current) => json!(["", "current", before]),
                Ok(Login::OtherId(id)) => json!([id, "", before]),
                Ok(Login::Converted(id)) => json!([id, "", all_in(into.path())]),
                Err(error) => {
                    let text = error.to_string();
                    json!(["", text.split(": ").next(), before])
                }
            }
        }
        ("PortIsDir", 2) => json!(Path::new(&files.put_in(text(1)?)).is_dir()),
        _ => return None,
    };
    Some(Ok(result))
}
