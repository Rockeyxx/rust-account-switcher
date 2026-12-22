use raswitcher_core::error::{Error, Result};
use raswitcher_core::import::index::{
    account_folder, can_be_old_folder, launcher_folder, list_file, order_file, parse, read,
    read_order,
};
use serde_json::{Value, json};

use super::Answer;
use super::folder::TestFolder;

pub fn call(function: &str, args: &[Value]) -> Option<Answer> {
    let text = |index: usize| args.get(index)?.as_str();
    let files = || TestFolder::read(&args[0]);
    let result = match (function, args.len()) {
        ("PortReadFile", 1) => {
            let names = parse(text(0)?.as_bytes()).map(|list| json!(list.names));
            return Some(names.map_err(|error| problem(&error)));
        }
        ("PortReadIdsFile", 2) => {
            let list = read(&files()?.text_path(""), text(1)?);
            let names = list.as_ref().map(|list| &list.names).ok();
            let last_used = list.as_ref().map(|list| &list.last_used).ok();
            json!([{"IDs": names, "LastUsed": last_used}, problem_of(&list)])
        }
        ("PortReadIDs", 2) => {
            let list = read(&files()?.text_path(""), text(1)?);
            json!([
                list.as_ref().map(|list| &list.names).ok(),
                problem_of(&list)
            ])
        }
        ("PortReadOrder", 2) => {
            let order = read_order(&files()?.text_path(""), text(1)?);
            let problem = problem_of(&order);
            json!([order.unwrap_or_default(), problem])
        }
        ("PortLoginCacheDir" | "PortLoginCacheRoot", 2) => {
            json!(launcher_folder(text(0)?, text(1)?))
        }
        ("PortIdsPath", 2) => json!(list_file(text(0)?, text(1)?)),
        ("PortOrderPath", 2) => json!(order_file(text(0)?, text(1)?)),
        ("PortSafeLegacyAccountName", 1) => json!(can_be_old_folder(text(0)?)),
        ("PortAccountCacheDir", 3) => {
            let files = files()?;
            let folder = account_folder(&files.text_path(""), text(1)?, text(2)?);
            let inside = folder.as_ref().map(|folder| files.inside(folder.as_ref()));
            json!([inside.unwrap_or_default(), problem_of(&folder)])
        }
        _ => return None,
    };
    Some(Ok(result))
}

fn problem_of<T>(result: &Result<T>) -> String {
    result.as_ref().err().map(problem).unwrap_or_default()
}

/// The texts of the JSON readers are not compared.
fn problem(error: &Error) -> String {
    let text = error.to_string();
    match error.cause() {
        Some(cause) => format!("{cause:?}"),
        None if text.starts_with("read TcNo's account list") => "invalid".into(),
        None => text,
    }
}
