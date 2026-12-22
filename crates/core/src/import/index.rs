//! TcNo's list of the saved accounts of a launcher, and where it keeps their logins.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value};

use crate::error::{Cause, Error, Result};
use crate::fsutil;
use crate::paths::{is_reserved_name, join, windows_file_name};

/// The folder in TcNo's data that has a folder for each launcher.
pub(super) const LOGINS: &str = "LoginCache";

/// The names and the times belong to the IDs of the accounts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct List {
    #[serde(rename = "ids", deserialize_with = "texts")]
    pub names: BTreeMap<String, String>,
    #[serde(rename = "lastused", deserialize_with = "texts")]
    pub last_used: BTreeMap<String, String>,
}

/// The accounts that TcNo has saved for this launcher. The list is empty if there is none.
pub fn read(data_folder: &str, launcher: &str) -> Result<List> {
    match fsutil::read(Path::new(&list_file(data_folder, launcher))) {
        Ok(text) => parse(&text),
        Err(error) if error.cause() == Some(Cause::NotFound) => Ok(List::default()),
        Err(error) => Err(error),
    }
}

/// Reads the list of version 4, or the one of the C# version, which has only the names.
pub fn parse(text: &[u8]) -> Result<List> {
    let text = text.strip_prefix(b"\xef\xbb\xbf").unwrap_or(text);
    let list: Map<String, Value> = serde_json::from_slice(text)
        .map_err(|_| Error::unexpected("account index must be a JSON object"))?;
    let only_names = list
        .iter()
        .map(|(id, name)| Some((id.clone(), name.as_str()?.to_owned())))
        .collect::<Option<_>>();
    if let Some(names) = only_names {
        return Ok(List {
            names,
            ..List::default()
        });
    }
    // An account of the C# version can have the ID "ids".
    if !list.get("ids").is_some_and(|names| texts(names).is_ok()) {
        return Err(Error::unexpected("unrecognized account index format"));
    }
    List::deserialize(Value::Object(list))
        .map_err(|error| Error::unexpected(format!("read TcNo's account list: {error}")))
}

/// Takes `null` as an empty text or an empty list, like Go.
fn texts<'de, D: Deserializer<'de>>(json: D) -> Result<BTreeMap<String, String>, D::Error> {
    let texts: Option<BTreeMap<String, Option<String>>> = Deserialize::deserialize(json)?;
    let texts = texts.unwrap_or_default().into_iter();
    Ok(texts
        .map(|(id, text)| (id, text.unwrap_or_default()))
        .collect())
}

/// The IDs in the order in which the user has put them. Accounts can be missing in it. TcNo ignores
/// a file that it cannot read, and so does this.
pub fn read_order(data_folder: &str, launcher: &str) -> Result<Vec<String>> {
    match fsutil::read(Path::new(&order_file(data_folder, launcher))) {
        Ok(text) => {
            let ids: Option<Vec<Option<String>>> =
                serde_json::from_slice(&text).unwrap_or_default();
            let ids = ids.unwrap_or_default().into_iter();
            Ok(ids.map(Option::unwrap_or_default).collect())
        }
        Err(error) if error.cause() == Some(Cause::NotFound) => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

pub fn list_file(data_folder: &str, launcher: &str) -> String {
    join(&launcher_folder(data_folder, launcher), "ids.json")
}

pub fn order_file(data_folder: &str, launcher: &str) -> String {
    join(&launcher_folder(data_folder, launcher), "order.json")
}

pub fn launcher_folder(data_folder: &str, launcher: &str) -> String {
    let name = match windows_file_name(launcher, None) {
        name if name.is_empty() => "platform".to_owned(),
        name => name,
    };
    join(&join(data_folder, LOGINS), &name)
}

/// The folder with the login of an account. It does not have to exist.
///
/// The C# version left more characters in the name of the folder. Such a folder is used if it is
/// there.
pub fn account_folder(data_folder: &str, launcher: &str, account: &str) -> Result<String> {
    let folder = launcher_folder(data_folder, launcher);
    let name = match windows_file_name(account, Some(200)) {
        name if name.is_empty() => "_".to_owned(),
        name => name,
    };
    let current = join(&folder, &name);
    if account == name || !can_be_old_folder(account) {
        return Ok(current);
    }
    let old = join(&folder, account);
    let Some(kind) = kind_of(&old)? else {
        return Ok(current);
    };
    if !kind.is_dir() {
        let problem = "legacy account cache is not a regular directory";
        return Err(Error::unexpected(problem));
    }
    if kind_of(&current)?.is_some() {
        let problem = "both legacy and normalized account cache directories exist";
        return Err(Error::unexpected(problem));
    }
    Ok(old)
}

fn kind_of(path: &str) -> Result<Option<fs::FileType>> {
    match fs::symlink_metadata(path) {
        Ok(found) => Ok(Some(found.file_type())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(Error::system(|| format!("look at {path}"))(error)),
    }
}

/// Whether the C# version could have a folder with the unchanged name of this account.
pub fn can_be_old_folder(account: &str) -> bool {
    let stem = account.split('.').next().unwrap_or_default();
    !account.is_empty()
        && !account.ends_with([' ', '.'])
        && !account.contains(|c| c < ' ' || r#"<>:"/\|?*"#.contains(c))
        && !is_reserved_name(stem)
}
