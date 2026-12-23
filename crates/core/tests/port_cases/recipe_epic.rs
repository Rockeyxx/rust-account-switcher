use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::SystemTime;

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use raswitcher_core::error::Result;
use raswitcher_core::os::{Credential, Credentials as _, Protection as _};
use raswitcher_core::recipe::epic::{Files, SessionFile, check_files, checked_id, is_safe_name};
use regex::Regex;
use serde_json::{Value, json};

use super::Answer;
use super::installation::{Installation, all_files};

pub fn call(function: &str, args: &[Value]) -> Option<Answer> {
    let text = |index: usize| args.get(index)?.as_str();
    let result = match (function, args.len()) {
        ("PortCredentialSession", 5) => {
            let launcher = Installation::read(args)?;
            match launcher.installed().session() {
                Ok(session) => {
                    let folder = launcher.files.take_out(session.folder().to_str().unwrap());
                    let mut found = vec![folder.replace('\\', "/")];
                    found.extend(session.selectors().map(str::to_owned));
                    json!([found, ""])
                }
                Err(error) => json!([null, launcher.problem::<()>(&Err(error))]),
            }
        }
        ("PortValidCredentialSessionFileName", 1) => json!(is_safe_name(text(0)?)),
        ("PortValidateCredentialSessionAccountID", 1) => {
            let id = checked_id(text(0)?).map(|id| json!(id));
            return Some(id.map_err(|error| error.to_string()));
        }
        ("PortCheckSessionFiles", 1) => {
            let result = check_files(&sized_files(&args[0])?);
            json!(result.map_or_else(|error| error.to_string(), |()| String::new()))
        }
        ("PortSaveSession", 7) => {
            let launcher = with_credentials(args)?;
            let login = launcher.files.put_in("{root}/LoginCache");
            let login = Path::new(&login);
            let saved = launcher.installed().session().and_then(|session| {
                session.save(login, text(6).unwrap())?;
                session.open(login, text(6).unwrap())
            });
            match saved {
                Ok(saved) => json!([parts(&launcher, &saved), ""]),
                Err(error) => json!([null, problem(&launcher, &Err(error))]),
            }
        }
        ("PortRestoreSession", 8) => {
            let launcher = with_credentials(args)?;
            let login = launcher.files.put_in("{root}/LoginCache");
            let login = Path::new(&login);
            if !text(6)?.is_empty() {
                fs::create_dir_all(login).unwrap();
                let saved = protect_inside(&launcher, text(6)?);
                let saved = launcher.system.protect(saved.as_bytes()).unwrap();
                fs::write(login.join("epic-new-launcher-session.dpapi"), saved).unwrap();
            }
            let id = text(7)?;
            let result = launcher.installed().session().and_then(|session| {
                let saved = session.open(login, id)?;
                session.replace(Some(&saved))
            });
            let _ = fs::remove_dir_all(login);
            let (files, credentials) = now(&launcher);
            json!([files, credentials, problem(&launcher, &result.map(drop))])
        }
        ("PortClearSession", 6) => {
            let launcher = with_credentials(args)?;
            let session = launcher.installed().session();
            let result = session.and_then(|session| session.replace(None));
            let (files, credentials) = now(&launcher);
            json!([files, credentials, problem(&launcher, &result.map(drop))])
        }
        _ => return None,
    };
    Some(Ok(result))
}

fn sized_files(files: &Value) -> Option<Files> {
    let files: BTreeMap<String, String> = serde_json::from_value(files.clone()).ok()?;
    let files = files.into_iter().map(|(name, content)| {
        let size = content
            .strip_prefix("size:")
            .map(|size| size.parse().unwrap());
        let data = size.map_or_else(|| content.into_bytes(), |size| vec![b'x'; size]);
        let changed = SystemTime::UNIX_EPOCH;
        (name, SessionFile { data, changed })
    });
    Some(files.collect())
}

/// In Go, `portSession` does the same.
fn with_credentials(args: &[Value]) -> Option<Installation> {
    let launcher = Installation::read(args)?;
    let root = launcher.files.put_in("{root}");
    protect_files(&launcher, Path::new(&root));
    let credentials: Option<Vec<String>> = serde_json::from_value(args[5].clone()).ok()?;
    for text in credentials.unwrap_or_default() {
        let parts: Vec<_> = text.splitn(6, '|').collect();
        let credential = Credential {
            target: parts[0].into(),
            user: parts[1].into(),
            alias: parts[2].into(),
            comment: parts[3].into(),
            persist: parts[4].parse().unwrap(),
            secret: parts[5].into(),
        };
        launcher.system.write_credential(&credential).unwrap();
    }
    Some(launcher)
}

fn protect_files(launcher: &Installation, folder: &Path) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            protect_files(launcher, &path);
        } else if is_protected(path.to_str().unwrap()) {
            let data = launcher.system.protect(&fs::read(&path).unwrap()).unwrap();
            fs::write(&path, data).unwrap();
        }
    }
}

fn is_protected(name: &str) -> bool {
    name.ends_with(".dpapi")
}

fn protect_inside(launcher: &Installation, saved: &str) -> String {
    let Ok(mut fields) = serde_json::from_str::<Value>(saved) else {
        return saved.into();
    };
    if let Some(files) = fields.get_mut("authFiles").and_then(Value::as_object_mut) {
        for (name, content) in files.iter_mut().filter(|(name, _)| is_protected(name)) {
            if let Some(plain) = content
                .as_str()
                .and_then(|text| BASE64_STANDARD.decode(text).ok())
            {
                let data = launcher.system.protect(&plain).unwrap();
                assert!(!plain.is_empty(), "Windows cannot protect the empty {name}");
                *content = json!(BASE64_STANDARD.encode(data));
            }
        }
    }
    fields.to_string()
}

fn plain(launcher: &Installation, name: &str, data: &[u8]) -> String {
    let data = if is_protected(name) {
        launcher.system.unprotect(data).unwrap()
    } else {
        data.to_owned()
    };
    String::from_utf8(data).unwrap()
}

fn as_text(credential: &Credential) -> String {
    let secret = String::from_utf8_lossy(&credential.secret);
    let Credential {
        target,
        user,
        alias,
        comment,
        persist,
        ..
    } = credential;
    format!("{target}|{user}|{alias}|{comment}|{persist}|{secret}")
}

fn parts(launcher: &Installation, saved: &raswitcher_core::recipe::epic::Login) -> Vec<String> {
    let version = if saved.credential.is_some() { 1 } else { 2 };
    let mut parts = vec![format!("version={version}"), format!("id={}", saved.id)];
    parts.extend(
        saved
            .credential
            .iter()
            .map(|c| format!("credential={}", as_text(c))),
    );
    for (name, file) in &saved.files {
        parts.push(format!("file {name}={}", plain(launcher, name, &file.data)));
    }
    parts.sort();
    parts
}

/// All files and credentials of the launcher.
fn now(launcher: &Installation) -> (Vec<String>, Option<Vec<String>>) {
    let holder = Regex::new(r"\.raswitcher-session-reset-\d+").unwrap();
    let root = launcher.files.put_in("{root}");
    let files = all_files(Path::new(&root), |name| launcher.files.take_out(name));
    let mut files: Vec<_> = files
        .iter()
        .map(|file| match file.split_once('=') {
            Some((name, content)) => {
                let name = holder.replace(name, "{aside}");
                format!("{name}={}", plain(launcher, &name, content.as_bytes()))
            }
            None => holder.replace(file, "{aside}").into_owned(),
        })
        .collect();
    files.sort();
    let mut left: Vec<_> = launcher
        .system
        .all_credentials()
        .iter()
        .map(as_text)
        .collect();
    left.sort();
    (files, (!left.is_empty()).then_some(left))
}

fn problem(launcher: &Installation, result: &Result<()>) -> String {
    let problem = launcher.problem(result);
    if problem.starts_with("the saved session is not valid") {
        return "not valid".into();
    }
    problem
}
