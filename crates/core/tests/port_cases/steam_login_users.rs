use std::fs;

use raswitcher_core::accounts::Account;
use raswitcher_core::error::{Cause, Error, Result};
use raswitcher_core::os::fake::Fake;
use raswitcher_core::os::{Registry as _, Value as InRegistry};
use raswitcher_core::steam::login_users::{LoginUsers, User, hide_chooser, is_steam_id, text};
use raswitcher_core::steam::vdf::Document;
use raswitcher_core::steam::{root, write_auto_login};
use serde_json::{Map, Value, json};

use super::Answer;
use super::folder::TestFolder;

pub fn call(function: &str, args: &[Value]) -> Option<Answer> {
    let result = match (function, args) {
        ("PortLooksLikeSteamID64", [id]) => json!(is_steam_id(id.as_str()?)),
        ("PortChildStringCI", [section, name]) => {
            let document = Document::parse(section.as_str()?).ok()?;
            json!(text(document.root()?, name.as_str()?))
        }
        ("PortParseLoginUsers", [files]) => {
            let list = LoginUsers::read(&steam(files)?.path(""));
            json!([list.as_ref().map(rows).unwrap_or_default(), problem(&list)])
        }
        ("PortLoginUsersFileExists", [files]) => {
            json!(root::login_users(&steam(files)?.path("")).is_file())
        }
        ("PortActiveSessionSteamID64", [list]) => {
            let list = LoginUsers::read(&steam(&json!({"loginusers.vdf": list}))?.path(""));
            let list = list.ok();
            json!(
                list.as_ref()
                    .and_then(LoginUsers::selected)
                    .map_or("", User::id)
            )
        }
        ("PortHasLoginUser", [list, id]) => {
            let list = LoginUsers::read(&steam(&json!({"loginusers.vdf": list}))?.path(""));
            json!(list.is_ok_and(|list| list.find(id.as_str().unwrap()).is_some()))
        }
        ("PortKnownAccountAsLoginUser", [saved, id]) => match saved_account(saved, id)? {
            Some(account) => json!([[
                account.id,
                account.login,
                account.name,
                "",
                "",
                "0",
                "0",
                "",
                ""
            ]]),
            None => Value::Null,
        },
        ("PortPreflightSwitchTarget", [files, saved, id]) => {
            json!(preflight(files, saved, id)?)
        }
        ("PortWriteLoginUsersAndAutoLogin", [files, saved, id]) => write(files, saved, id)?,
        ("PortRemoveSteamAccountFromVDF", [files, id]) => remove(files, id.as_str()?.trim())?,
        ("PortSetShowSteamSwitcher", [files, Value::Bool(false)]) => {
            let steam = steam(files)?;
            let result = hide_chooser(&steam.path(""));
            json!([read(&steam, "config.vdf"), problem(&result)])
        }
        _ => return None,
    };
    Some(Ok(result))
}

/// A Steam folder with these files in its folder `config`.
fn steam(files: &Value) -> Option<TestFolder> {
    let files = files.as_object()?.iter();
    let mut all: Map<_, _> = files
        .map(|(name, text)| (format!("config/{name}"), text.clone()))
        .collect();
    all.insert("config/".into(), json!(""));
    TestFolder::read(&all.into())
}

fn read(steam: &TestFolder, name: &str) -> String {
    fs::read_to_string(steam.path(&format!("config/{name}"))).unwrap_or_default()
}

fn problem<T>(result: &Result<T>) -> String {
    match result {
        Ok(_) => String::new(),
        Err(Error::Unexpected(_)) => "damaged".into(),
        Err(error) => format!("{:?}", error.cause().unwrap()),
    }
}

/// Each account with its fields in the order of TcNo's file.
fn rows(list: &LoginUsers) -> Vec<Vec<String>> {
    const FIELDS: [&str; 8] = [
        "AccountName",
        "PersonaName",
        "Timestamp",
        "WantsOfflineMode",
        "MostRecent",
        "AutoLogin",
        "RememberPassword",
        "SkipOfflineModeWarning",
    ];
    let row = |user: User| {
        let fields = FIELDS.iter().map(|field| user.text(field));
        [user.id()]
            .into_iter()
            .chain(fields)
            .map(Into::into)
            .collect()
    };
    list.users().into_iter().map(row).collect()
}

/// The rows of the list without its backup, or nothing if it is damaged.
fn rows_in(steam: &TestFolder) -> Option<Vec<Vec<String>>> {
    let list = json!({"loginusers.vdf": read(steam, "loginusers.vdf")});
    let list = LoginUsers::read(&self::steam(&list)?.path(""));
    list.ok().as_ref().map(rows)
}

fn saved_account(saved: &Value, id: &Value) -> Option<Option<Account>> {
    let saved: Vec<[String; 3]> = serde_json::from_value(saved.clone()).ok()?;
    let found = saved
        .into_iter()
        .find(|account| Some(&*account[0]) == id.as_str());
    Some(found.map(|[id, login, name]| Account {
        id,
        login,
        name,
        ..Account::default()
    }))
}

/// The account that is asked for, also if only Steam knows it. The error is TcNo's.
fn target(
    list: &LoginUsers,
    saved: &Value,
    id: &Value,
) -> Option<Result<Option<Account>, &'static str>> {
    let text = id.as_str()?.trim();
    if text.is_empty() {
        return Some(Ok(None));
    }
    if let Some(account) = saved_account(saved, &json!(text))? {
        return Some(Ok(Some(account)));
    }
    let known = list.find(text).map(|_| Account {
        id: text.into(),
        ..Account::default()
    });
    Some(known.map(Some).ok_or("unknown"))
}

fn preflight(files: &Value, saved: &Value, id: &Value) -> Option<&'static str> {
    let list = match LoginUsers::read(&steam(files)?.path("")) {
        Err(error) if error.cause() != Some(Cause::NotFound) => return Some(""),
        list => list.ok(),
    };
    let empty = LoginUsers::empty();
    let list = list.as_ref().unwrap_or(&empty);
    Some(match target(list, saved, id)? {
        Ok(Some(account)) if list.login_name(&account).is_none() => "no login name",
        Ok(_) => "",
        Err(problem) => problem,
    })
}

fn write(files: &Value, saved: &Value, id: &Value) -> Option<Value> {
    let steam = steam(files)?;
    let folder = steam.path("");
    let registry = Fake::new("/unused");
    let list = match LoginUsers::read(&folder) {
        Err(error) if error.cause() == Some(Cause::NotFound) => Ok(LoginUsers::empty()),
        list => list,
    };
    let problem = match &list {
        Err(_) => problem(&list),
        Ok(list) => match target(list, saved, id)? {
            Err(unknown) => unknown.into(),
            Ok(account) => {
                let new = list.select(account.as_ref()).unwrap();
                let login = account.as_ref().and_then(|a| list.login_name(a));
                let result = new.write(&folder);
                write_auto_login(&registry, login.unwrap_or_default()).unwrap();
                problem(&result)
            }
        },
    };
    let rows = problem.is_empty().then(|| rows_in(&steam)).flatten();
    let registry = ["AutoLoginUser", "RememberPassword"].map(|name| {
        match registry.value(&root::key(), name).unwrap() {
            None => String::new(),
            Some(InRegistry::Text(text)) => text,
            Some(InRegistry::Dword(number)) => number.to_string(),
            Some(other) => panic!("{other:?}"),
        }
    });
    Some(json!([
        rows,
        read(&steam, "loginusers.vdf_last"),
        registry,
        problem
    ]))
}

fn remove(files: &Value, id: &str) -> Option<Value> {
    let steam = steam(files)?;
    let folder = steam.path("");
    let result = LoginUsers::read(&folder).and_then(|list| match list.find(id) {
        Some(_) => list.without(id)?.write(&folder),
        None => Ok(()),
    });
    let problem = match problem(&result) {
        missing if missing == "NotFound" => String::new(),
        problem => problem,
    };
    let rows = problem.is_empty().then(|| rows_in(&steam)).flatten();
    Some(json!([rows, read(&steam, "loginusers.vdf_last"), problem]))
}
