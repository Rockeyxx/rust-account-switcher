use raswitcher_core::error::Error;
use raswitcher_core::recipe::leveldb::{
    Database, Reference, is_json_path, is_reference, plain_key, similar_key,
};
use serde_json::{Value, json};

use super::Answer;
use super::files::Files;

pub fn call(function: &str, args: &[Value]) -> Option<Answer> {
    let text = |index: usize| args.get(index)?.as_str();
    let result = match (function, args.len()) {
        ("PortIsLevelDBReference", 1) => json!(is_reference(text(0)?)),
        ("PortParseLevelDBReference", 1) => {
            let reference = Reference::parse(text(0)?);
            return Some(match reference {
                Ok(Reference {
                    folder,
                    key,
                    json_path,
                }) => Ok(json!([folder, key, json_path])),
                Err(error) => Err(error.to_string()),
            });
        }
        ("PortLooksLikeGJSONPath", 1) => json!(is_json_path(text(0)?)),
        ("PortNormalizeLevelDBKey", 1) => {
            json!(String::from_utf8(plain_key(text(0)?.as_bytes())).unwrap())
        }
        ("PortFindCompatibleLevelDBKey", 2) => {
            let keys: Vec<String> = serde_json::from_value(args[0].clone()).ok()?;
            let mut keys: Vec<_> = keys.into_iter().map(String::into_bytes).collect();
            keys.sort();
            let key = similar_key(&keys, text(1)?.as_bytes());
            json!([
                std::str::from_utf8(key.unwrap_or_default()).unwrap(),
                key.is_some()
            ])
        }
        ("PortResolveLevelDBReference", 2) => {
            let files = Files::new(&args[0])?;
            let reference = files.put_in(text(1)?);
            let value = Reference::parse(&reference).and_then(|reference| {
                Database::open(reference.folder)?.value(reference.key, reference.json_path)
            });
            match value {
                Ok(value) => json!([value, ""]),
                Err(Error::System { tried, .. }) => json!(["", tried]),
                Err(error) => {
                    let error = error.to_string();
                    let problem = error.split(':').next().unwrap();
                    json!(["", problem.split(" \"").next()])
                }
            }
        }
        _ => return None,
    };
    Some(Ok(result))
}
