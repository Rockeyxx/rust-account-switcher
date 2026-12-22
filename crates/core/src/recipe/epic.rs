//! The login of the new Epic Games Launcher: a folder with encrypted files, and a credential of
//! Windows. One does not work without the other, so both are always replaced together.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use super::Installed;
use super::catalog::CredentialSession;
use super::clear::check_no_link;
use super::select::{JSON_SELECT, JsonSelector, Part, has_action, registry_path};
use super::session_paths::{Aside, SessionFolders, is_same};
use crate::error::{Cause, Error, Result};
use crate::os::Credential;
use crate::{fsutil, paths, safe_delete};

const MOST_FILES: usize = 128;
const LARGEST_FILE: usize = 4 << 20;
const LARGEST_LOGIN: usize = 16 << 20;
const LARGEST_SAVED_LOGIN: usize = 24 << 20;
/// Windows itself allows no more.
const LARGEST_SECRET: usize = 2560;

/// The version of a saved login with a credential.
const WITH_CREDENTIAL: u32 = 1;
/// The version of a saved login that has a token in a file instead.
const WITH_TOKEN: u32 = 2;

/// Older launchers put this before the name of a credential.
const OLDER_FORM: &str = "LegacyGeneric:target=";

pub struct Session<'a> {
    launcher: Installed<'a>,
    settings: &'a CredentialSession,
    folder: PathBuf,
    /// The name of the file in the folder that has the ID of the account.
    id_file: String,
    id_path: &'a str,
    /// The file and the JSON path of the token.
    token: Option<(&'a str, &'a str)>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Login {
    pub id: String,
    /// Nothing if a file has the token.
    pub credential: Option<Credential>,
    pub files: Files,
}

pub type Files = BTreeMap<String, SessionFile>;

#[derive(Clone, PartialEq, Eq)]
pub struct SessionFile {
    pub data: Vec<u8>,
    pub changed: SystemTime,
}

impl<'a> Installed<'a> {
    pub fn has_session(&self) -> bool {
        self.recipe.extras.credential_session.is_some()
    }

    /// Fails if the recipe is not right.
    pub fn session(&self) -> Result<Session<'a>> {
        let wrong = |what: &str| Err(Error::unexpected(what));
        let recipe = self.recipe;
        let settings = recipe.extras.credential_session.as_ref();
        let Some(settings) = settings.filter(|settings| !settings.target.trim().is_empty()) else {
            return wrong("credential session target is not configured");
        };
        let method = &recipe.unique_id_method;
        let (Some(raw), 1, true) = (
            recipe.login_files.keys().next(),
            recipe.login_files.len(),
            method.eq_ignore_ascii_case("DPAPI_JSON_SELECT"),
        ) else {
            return wrong(
                "credential sessions require one login directory and DPAPI_JSON_SELECT identity",
            );
        };
        if registry_path(raw).is_some() || has_action(raw, JSON_SELECT) || fsutil::has_pattern(raw)
        {
            return wrong("credential session login path must be an exact directory");
        }
        let folder = safe_delete::resolve(raw, self.system, &self.context())?.unwrap_or_default();

        let selector = JsonSelector::parse(&recipe.unique_id_file)
            .ok()
            .filter(|selector| selector.part == Part::Whole && !selector.path.trim().is_empty());
        let Some(selector) = selector else {
            return wrong("invalid credential session identity selector");
        };
        let id_file = self.expand(selector.file);
        let (id_folder, id_file) = paths::split(&id_file);
        if !is_same(&id_folder, &folder) {
            return wrong("credential session identity file must be inside the login directory");
        }
        if !is_safe_name(&settings.snapshot_file) {
            return wrong("invalid credential session snapshot filename");
        }
        if !settings.json_files.iter().all(|name| is_safe_name(name)) {
            return wrong("invalid required JSON filename");
        }
        let token = match settings.fallback_token_selector.trim() {
            "" => None,
            selector => {
                let token = selector
                    .split_once("::")
                    .map(|(file, path)| (file, path.trim()));
                let token = token.filter(|(file, path)| is_safe_name(file) && !path.is_empty());
                if token.is_none() {
                    return wrong("invalid credential session fallback token selector");
                }
                token
            }
        };
        Ok(Session {
            launcher: *self,
            settings,
            folder: folder.into(),
            id_file: id_file.to_owned(),
            id_path: selector.path,
            token,
        })
    }
}

impl Session<'_> {
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// File and JSON path of the ID, and of the token. Without a token, these are empty.
    pub fn selectors(&self) -> [&str; 4] {
        let (file, path) = self.token.unwrap_or_default();
        [&self.id_file, self.id_path, file, path]
    }

    /// The login of the signed-in account. Nothing if nobody is signed in.
    pub fn signed_in(&self) -> Result<Option<Login>> {
        let credential = self.credentials()?.into_iter().next();
        if let Some(credential) = &credential {
            self.check_credential(credential)?;
        }
        let files = self.read_files()?;
        // Asked before the ID, or a launcher without an account would look like a broken one.
        if credential.is_none() && !self.has_token(&files) {
            return Ok(None);
        }
        Ok(Some(Login {
            id: self.id_in(&files)?,
            credential,
            files,
        }))
    }

    /// Saves the login into this folder. Fails if it belongs to another account.
    pub fn save(&self, login: &Path, id: &str) -> Result<()> {
        let Some(now) = self.signed_in()? else {
            return Err(Error::unexpected(
                "the launcher has no saved session; open it, sign in, close it, then use Save current",
            ));
        };
        if !is_same_id(&now.id, id) {
            return Err(Error::unexpected(
                "launcher account changed while saving; try again",
            ));
        }
        let json = serde_json::to_vec(&Saved::from(now)).map_err(cannot_read)?;
        let file = login.join(&self.settings.snapshot_file);
        fsutil::write(&file, &self.launcher.system.protect(&json)?)
    }

    /// The login that [`Self::save`] has saved for this account. Fails if it cannot be used.
    pub fn open(&self, login: &Path, id: &str) -> Result<Login> {
        let file = login.join(&self.settings.snapshot_file);
        let (protected, saved_at) = read_file(&file, LARGEST_SAVED_LOGIN)?;
        let json = self.launcher.system.unprotect(&protected)?;
        // The library also takes a list for an object whose fields all have a default.
        if json.trim_ascii_start().starts_with(b"[") {
            return Err(Error::unexpected("the saved session is not valid: a list"));
        }
        let saved: Saved = serde_json::from_slice(&json).map_err(cannot_read)?;

        let version = saved.version;
        let is_known = [WITH_CREDENTIAL, WITH_TOKEN].contains(&version);
        if id.trim().is_empty() || !is_known || !is_same_id(&saved.unique_id, id) {
            return Err(Error::unexpected(
                "saved session does not match the selected account or supported version",
            ));
        }
        let login = saved.into_login(saved_at)?;
        match (&login.credential, version) {
            (Some(_), WITH_TOKEN) => {
                return Err(Error::unexpected(
                    "saved session version does not allow a launcher credential",
                ));
            }
            (Some(credential), _) => self.check_credential(credential)?,
            (None, WITH_TOKEN) => {}
            (None, _) => return Err(wrong_credential()),
        }
        self.check_login_files(&login.files)?;
        if login.credential.is_none() && !self.has_token(&login.files) {
            return Err(Error::unexpected(
                "saved session has neither a launcher credential nor a sealed launcher token",
            ));
        }
        if !is_same_id(&self.id_in(&login.files)?, id) {
            return Err(Error::unexpected(
                "saved token belongs to a different account",
            ));
        }
        Ok(login)
    }

    /// Replaces the login, or deletes it if there is no new one, and moves the launcher's browser
    /// files aside. If one step fails, everything is as it was before.
    ///
    /// Returns where the browser files are.
    pub fn replace(&self, login: Option<&Login>) -> Result<Vec<Aside>> {
        let nothing = Files::new();
        let files = login.map_or(&nothing, |login| &login.files);
        let credentials: Vec<_> = login
            .and_then(|login| login.credential.clone())
            .into_iter()
            .collect();
        self.check_credentials(&credentials)?;
        check_files(files)?;
        let earlier_files = match self.read_files() {
            Err(error) if error.cause() == Some(Cause::NotFound) => Files::new(),
            files => files?,
        };
        let earlier_credentials = self.credentials()?;
        self.check_credentials(&earlier_credentials)?;

        let folders = self.folders();
        let asides = folders.prepare(self.launcher.recipe, &[&self.folder.to_string_lossy()])?;
        let changed = folders
            .move_aside(&asides)
            .and_then(|()| self.install(files, &credentials));
        let Err(error) = changed else {
            return Ok(asides);
        };
        let login_is_back = self.install(&earlier_files, &earlier_credentials);
        let (_, folders_are_back) = folders.restore(&asides);
        if login_is_back.is_ok() && folders_are_back.is_ok() {
            // What is left are empty folders. The first error is the one that counts.
            let _ = folders.discard(&asides);
        }
        Err(error)
    }

    /// Like [`Self::replace`]. If browser files are still aside, this job goes back to the account that
    /// they belong to, so they come back too.
    pub fn switch_to(&self, login: Option<&Login>) -> Result<()> {
        let earlier = self.left_aside()?;
        let asides = self.replace(login)?;
        if earlier.is_empty() {
            return Ok(());
        }
        let mut all = earlier.iter().chain(&asides);
        // An empty one comes from a job that was cut off before it moved the files.
        if let Some(first) = all.clone().find(|aside| aside.backup.exists()) {
            // The launcher can make these files again, so a failure is not worth stopping for.
            let _ = self.folders().restore(std::slice::from_ref(first));
        }
        let _ = all.try_for_each(|aside| self.folders().discard(std::slice::from_ref(aside)));
        Ok(())
    }

    /// Deletes the browser files that are aside.
    pub fn discard_aside(&self) -> Result<()> {
        self.folders().discard(&self.left_aside()?)
    }

    fn left_aside(&self) -> Result<Vec<Aside>> {
        let folder = self.folder.to_string_lossy();
        self.folders().left_aside(self.launcher.recipe, &[&folder])
    }

    fn folders(&self) -> SessionFolders<'_> {
        SessionFolders {
            folders: self.launcher.system,
            context: self.launcher.context(),
        }
    }

    /// The file with the ID is deleted first and written last. Otherwise half a login could be taken
    /// for a complete one.
    fn install(&self, files: &Files, credentials: &[Credential]) -> Result<()> {
        check_no_link(&self.folder)?;
        fsutil::create_folder(&self.folder)?;
        let mut old = self.names()?;
        old.sort_by_key(|name| !self.has_id(name));
        for name in &old {
            check_no_link(&self.folder.join(name))?;
        }
        for name in &old {
            fsutil::remove(&self.folder.join(name))?;
        }
        let (last, first): (Vec<_>, Vec<_>) = files.iter().partition(|(name, _)| self.has_id(name));
        for (name, file) in first {
            fsutil::write_at(&self.folder.join(name), &file.data, file.changed)?;
        }
        for credential in self.credentials()? {
            self.launcher.system.delete_credential(&credential.target)?;
        }
        for credential in credentials {
            self.launcher.system.write_credential(credential)?;
        }
        for (name, file) in last {
            fsutil::write_at(&self.folder.join(name), &file.data, file.changed)?;
        }
        Ok(())
    }

    fn has_id(&self, name: &str) -> bool {
        self.id_file.eq_ignore_ascii_case(name)
    }

    /// The names in the folder. Fails if there is something else than files.
    fn names(&self) -> Result<Vec<String>> {
        let looked = || "read session directory";
        let mut names = Vec::new();
        for name in fsutil::names_in(&self.folder).map_err(Error::system(looked))? {
            let kind = fs::symlink_metadata(self.folder.join(&name));
            let is_file = kind.map_err(Error::system(looked))?.is_file();
            match name.into_string() {
                Ok(name) if is_file && is_safe_name(&name) => names.push(name),
                _ => {
                    return Err(Error::unexpected(
                        "session directory contains an unsupported entry",
                    ));
                }
            }
        }
        Ok(names)
    }

    fn read_files(&self) -> Result<Files> {
        check_no_link(&self.folder)?;
        let names = self.names()?;
        if names.len() > MOST_FILES {
            return Err(Error::unexpected("session directory has too many entries"));
        }
        let mut files = Files::new();
        let mut size = 0;
        for name in names {
            if fsutil::is_unfinished(name.as_ref()) {
                continue;
            }
            let (data, changed) = read_file(&self.folder.join(&name), LARGEST_FILE)?;
            size += data.len();
            if size > LARGEST_LOGIN {
                return Err(login_too_large());
            }
            files.insert(name, SessionFile { data, changed });
        }
        Ok(files)
    }

    /// Fails if a file is missing that every login has.
    fn check_login_files(&self, files: &Files) -> Result<()> {
        check_files(files)?;
        if files
            .get(&self.id_file)
            .is_none_or(|file| file.data.is_empty())
        {
            return Err(Error::unexpected("session identity file is missing"));
        }
        for name in &self.settings.json_files {
            let is_json = files.get(name).is_some_and(|file| {
                let json = String::from_utf8_lossy(&file.data);
                gjson::valid(without_mark(&json))
            });
            if !is_json {
                return Err(Error::unexpected(format!(
                    "session JSON file {name:?} is missing or invalid"
                )));
            }
        }
        Ok(())
    }

    fn id_in(&self, files: &Files) -> Result<String> {
        self.check_login_files(files)?;
        let json = self.launcher.system.unprotect(&files[&self.id_file].data)?;
        let id = selector(self.id_path).select(&String::from_utf8_lossy(&json))?;
        checked_id(&id).map(str::to_owned)
    }

    /// Whether a file has the token that also works without a credential. It stays encrypted.
    fn has_token(&self, files: &Files) -> bool {
        let found = self.token.and_then(|(file, path)| {
            let json = String::from_utf8_lossy(&files.get(file)?.data);
            selector(path).select(without_mark(&json)).ok()
        });
        found.is_some()
    }

    /// The credentials of the launcher, first the one with the name in the recipe.
    fn credentials(&self) -> Result<Vec<Credential>> {
        let target = self.settings.target.trim();
        let mut found = self.launcher.system.credentials(plain_target(target))?;
        found.sort_by_key(|credential| !credential.target.eq_ignore_ascii_case(target));
        Ok(found)
    }

    fn check_credentials(&self, credentials: &[Credential]) -> Result<()> {
        if credentials.len() > 2 {
            return Err(Error::unexpected("too many credential session targets"));
        }
        let mut seen = HashSet::new();
        for credential in credentials {
            self.check_credential(credential)?;
            if !seen.insert(credential.target.trim().to_lowercase()) {
                return Err(Error::unexpected("duplicate session credential target"));
            }
        }
        Ok(())
    }

    /// Fails if a saved login names another credential of this Windows user.
    fn check_credential(&self, credential: &Credential) -> Result<()> {
        let name = |target: &str| plain_target(target).to_lowercase();
        let is_right = name(&self.settings.target) == name(&credential.target)
            && (1..=LARGEST_SECRET).contains(&credential.secret.len())
            && (1..=3).contains(&credential.persist);
        if is_right {
            Ok(())
        } else {
            Err(wrong_credential())
        }
    }
}

fn wrong_credential() -> Error {
    Error::unexpected("session credential target, size or persistence is invalid")
}

fn login_too_large() -> Error {
    Error::unexpected("session data exceeds its size limit")
}

fn cannot_read(error: serde_json::Error) -> Error {
    // The error of the library can have a part of the login in it.
    Error::unexpected(format!(
        "the saved session is not valid: {:?}",
        error.classify()
    ))
}

fn plain_target(target: &str) -> &str {
    let target = target.trim();
    let start = target.split_at_checked(OLDER_FORM.len());
    match start {
        Some((start, name)) if start.eq_ignore_ascii_case(OLDER_FORM) => name.trim(),
        _ => target,
    }
}

fn selector(path: &str) -> JsonSelector<'_> {
    JsonSelector {
        file: "",
        path,
        part: Part::Whole,
    }
}

fn without_mark(json: &str) -> &str {
    json.strip_prefix('\u{feff}').unwrap_or(json)
}

fn is_same_id(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.trim().to_lowercase()
}

pub fn checked_id(id: &str) -> Result<&str> {
    let id = id.trim();
    if id.is_empty() || id.len() > 128 {
        return Err(Error::unexpected("session account ID is empty or too long"));
    }
    if id.contains(|c: char| c.is_control() || c.is_whitespace()) {
        return Err(Error::unexpected(
            "session account ID contains invalid characters",
        ));
    }
    Ok(id)
}

fn read_file(path: &Path, largest: usize) -> Result<(Vec<u8>, SystemTime)> {
    check_no_link(path)?;
    let found = fs::symlink_metadata(path)
        .map_err(Error::system(|| format!("look at {}", path.display())))?;
    if !found.is_file() || found.len() > largest as u64 {
        return Err(Error::unexpected(
            "session file is not regular or exceeds its size limit",
        ));
    }
    let data = fsutil::read(path)?;
    if data.len() > largest {
        return Err(Error::unexpected("session file exceeds its size limit"));
    }
    Ok((data, fsutil::changed(path)?))
}

/// Fails if a saved login could reach a file outside its folder, or is too large.
pub fn check_files(files: &Files) -> Result<()> {
    if files.len() > MOST_FILES {
        return Err(Error::unexpected("too many session files"));
    }
    let mut names = HashSet::new();
    let mut size = 0;
    for (name, file) in files {
        if !is_safe_name(name) || !names.insert(name.to_lowercase()) {
            return Err(Error::unexpected("invalid or duplicate session filename"));
        }
        if file.data.len() > LARGEST_FILE {
            return Err(Error::unexpected("session file exceeds its size limit"));
        }
        size += file.data.len();
    }
    if size > LARGEST_LOGIN {
        return Err(login_too_large());
    }
    Ok(())
}

/// Whether Windows can have a file of this name, and only as a normal file in the folder itself.
pub fn is_safe_name(name: &str) -> bool {
    const REFUSED: [char; 9] = ['/', '\\', ':', '<', '>', '"', '|', '?', '*'];
    if ["", ".", ".."].contains(&name)
        || name.ends_with(['.', ' '])
        || name.contains(|c: char| REFUSED.contains(&c) || c.is_control())
        || name.encode_utf16().count() > 255
    {
        return false;
    }
    let stem = name.split('.').next().unwrap_or_default().to_uppercase();
    let is_port = |device: &str| {
        let number = stem.strip_prefix(device);
        number
            .is_some_and(|number| number.len() == 1 && matches!(number.as_bytes()[0], b'1'..=b'9'))
    };
    !["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&stem.as_str())
        && !is_port("COM")
        && !is_port("LPT")
}

/// A saved login as JSON. TcNo writes the same, but without the times.
#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Saved {
    version: u32,
    unique_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    credential: Option<SavedCredential>,
    auth_files: Option<BTreeMap<String, Option<String>>>,
    /// When each file was changed, in nanoseconds since 1970.
    changed: BTreeMap<String, i64>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct SavedCredential {
    target_name: String,
    user_name: String,
    target_alias: String,
    comment: String,
    persist: u32,
    blob: Option<String>,
}

impl From<Login> for Saved {
    fn from(login: Login) -> Self {
        let nanoseconds = |time| {
            let time = OffsetDateTime::from(time).unix_timestamp_nanos();
            i64::try_from(time).unwrap_or_default()
        };
        let version = if login.credential.is_some() {
            WITH_CREDENTIAL
        } else {
            WITH_TOKEN
        };
        let credential = login.credential.map(|credential| SavedCredential {
            target_name: credential.target,
            user_name: credential.user,
            target_alias: credential.alias,
            comment: credential.comment,
            persist: credential.persist,
            blob: Some(BASE64_STANDARD.encode(credential.secret)),
        });
        let files = login.files.iter();
        Self {
            version,
            unique_id: login.id,
            credential,
            changed: files
                .clone()
                .map(|(name, file)| (name.clone(), nanoseconds(file.changed)))
                .collect(),
            auth_files: Some(
                files
                    .map(|(name, file)| (name.clone(), Some(BASE64_STANDARD.encode(&file.data))))
                    .collect(),
            ),
        }
    }
}

impl Saved {
    /// `saved_at` is the time of a file whose own time is not known.
    fn into_login(self, saved_at: SystemTime) -> Result<Login> {
        let credential = self.credential.unwrap_or_default();
        let secret = decode(credential.blob)?;
        let credential =
            (!credential.target_name.is_empty() || !secret.is_empty()).then_some(Credential {
                target: credential.target_name,
                user: credential.user_name,
                alias: credential.target_alias,
                comment: credential.comment,
                persist: credential.persist,
                secret,
            });
        let mut files = Files::new();
        for (name, data) in self.auth_files.unwrap_or_default() {
            let time = self.changed.get(&name).and_then(|&nanoseconds| {
                OffsetDateTime::from_unix_timestamp_nanos(nanoseconds.into()).ok()
            });
            let changed = time.map_or(saved_at, SystemTime::from);
            files.insert(
                name,
                SessionFile {
                    data: decode(data)?,
                    changed,
                },
            );
        }
        Ok(Login {
            id: self.unique_id,
            credential,
            files,
        })
    }
}

fn decode(text: Option<String>) -> Result<Vec<u8>> {
    let data = BASE64_STANDARD.decode(text.unwrap_or_default());
    data.map_err(|_| Error::unexpected("the saved session is not valid: Base64"))
}
