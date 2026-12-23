//! Lists the accounts that TcNo has saved, and copies the chosen ones.
//!
//! The list is made anew for the copy, because TcNo and RASwitcher can have changed since the user
//! saw it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::saved::SavedLogin;
use super::{index, steam};
use crate::accounts::{Account, Accounts, ordered_ids};
use crate::error::{Cause, Error, Problem, Result};
use crate::fsutil;
use crate::jobs::Jobs;
use crate::launcher::{KEYS, Known};
use crate::log::Detail;
use crate::os::{JobGuard, System};
use crate::paths::join;
use crate::recipe::Installed;
use crate::recipe::catalog::CATALOG;
use crate::safe_delete::without_case;
use crate::steam::login_users::LoginUsers;
use crate::steam::root;
use crate::vault::random_name;

const STEAM: &str = "Steam";
/// The C# version knew only the older launcher of Epic, and called it `Epic Games`.
const EPIC: &str = "Epic Games";
const OLDER_EPIC: &str = "Epic Games (Legacy)";
const OLDER_EPIC_FILE: &str = "GameUserSettings.ini";

/// Pictures that can be shown, in the order in which TcNo looks for them. It also has films.
const PICTURES: [&str; 5] = ["jpg", "jpeg", "png", "webp", "gif"];

/// The saved accounts of TcNo on this PC.
#[derive(Clone, Copy)]
pub struct Tcno<'a> {
    /// From [`super::find`], or chosen by the user.
    pub data: &'a str,
    pub system: &'a dyn System,
    /// The program of Steam, if the user has chosen it.
    pub steam: Option<&'a Path>,
    /// Whether the app shows this launcher on this PC.
    pub has_launcher: &'a dyn Fn(&str) -> bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Ready,
    AlreadyHere,
    /// The saved login cannot be used.
    NeedsSignIn,
    /// The launcher is not on this PC, so nobody could see or use the copy.
    NoLauncher,
}

/// An account that TcNo has saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub launcher: &'static str,
    /// The ID in TcNo's list. Older ones can be made up.
    pub id: String,
    /// The user can have changed it in TcNo.
    pub name: String,
    /// As TcNo writes it, such as `2026-12-01T18:30:00Z`. Empty if it does not know it.
    pub last_used: String,
    pub state: State,
    /// Only a picture that the user has chosen.
    pub picture: Option<PathBuf>,
    /// The folder with the login. Steam keeps its logins itself.
    folder: Option<PathBuf>,
    /// The account as the launcher itself names it.
    known: Known,
}

#[derive(Debug, Default)]
pub struct List {
    pub accounts: Vec<Found>,
    /// The launchers whose list in TcNo cannot be read.
    pub unreadable: Vec<&'static str>,
}

#[derive(Debug)]
pub struct Imported {
    pub account: Found,
    /// The new entry in `accounts.json`.
    pub result: Result<Account>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Security {
    saved_account_data_encrypted: bool,
}

impl Tcno<'_> {
    /// Fails with `TcnoEncrypted` if TcNo has encrypted the logins.
    pub fn list(&self, here: &Accounts) -> Result<List> {
        if self.is_encrypted()? {
            return Err(Problem::TcnoEncrypted.into());
        }
        let mut list = List::default();
        for key in KEYS.into_iter().filter(|key| CATALOG.recipe(key).is_ok()) {
            let found = match key {
                STEAM => self.steam_accounts(),
                _ => self.accounts_of(key),
            };
            match found {
                Ok(found) => list.accounts.extend(found),
                Err(_) => list.unreadable.push(key),
            }
        }
        list.accounts = without_older_copies(list.accounts);
        for account in &mut list.accounts {
            if !(self.has_launcher)(account.launcher) {
                account.state = State::NoLauncher;
            }
            if find_same(here, account.launcher, &account.known.id).is_some() {
                account.state = State::AlreadyHere;
            }
        }
        Ok(list)
    }

    fn is_encrypted(&self) -> Result<bool> {
        let file = join(&join(self.data, "Security"), "security.json");
        let security = match fsutil::read(Path::new(&file)) {
            Err(error) if error.cause() == Some(Cause::NotFound) => return Ok(false),
            security => security?,
        };
        let security: Security = serde_json::from_slice(&security)
            .map_err(|_| Error::unexpected("TcNo's security.json is not valid"))?;
        Ok(security.saved_account_data_encrypted)
    }

    fn accounts_of(&self, key: &'static str) -> Result<Vec<Found>> {
        let name = self.folder_name(key);
        let list = index::read(self.data, &name)?;
        let order = index::read_order(self.data, &name)?;
        let order: Vec<_> = order.iter().map(String::as_str).collect();
        let ids: BTreeSet<_> = list.names.keys().map(String::as_str).collect();
        let accounts = ordered_ids(&ids, &order).into_iter().map(|id| {
            let account = &list.names[id];
            let folder = index::account_folder(self.data, &name, account);
            let last_used = list.last_used.get(id).cloned().unwrap_or_default();
            self.account(key, id, account, last_used, folder)
        });
        Ok(accounts.collect())
    }

    fn account(
        &self,
        key: &'static str,
        id: &str,
        name: &str,
        last_used: String,
        folder: Result<String>,
    ) -> Found {
        let folder = folder.map(PathBuf::from);
        let is_older_epic = |folder: &PathBuf| folder.join(OLDER_EPIC_FILE).is_file();
        let launcher = match &folder {
            Ok(folder) if key == EPIC && is_older_epic(folder) => OLDER_EPIC,
            _ => key,
        };
        let checked = folder.as_ref().map_err(|_| None).and_then(|folder| {
            let login = self.login(launcher, folder, id).map_err(|_| None)?;
            login.check().map_err(|error| error.cause())
        });
        let (state, own_id) = match checked {
            Ok(own_id) => (State::Ready, own_id),
            // This can go away. If it does not, the copy says what is wrong.
            Err(Some(Cause::Locked)) => (State::Ready, id.to_owned()),
            Err(_) => (State::NeedsSignIn, id.to_owned()),
        };
        Found {
            launcher,
            id: id.to_owned(),
            name: name.to_owned(),
            last_used,
            state,
            picture: self.picture(key, id),
            folder: folder.ok(),
            known: Known {
                id: own_id,
                // Until the launcher itself says it.
                name: name.trim().to_owned(),
                ..Known::default()
            },
        }
    }

    fn login<'b>(
        &'b self,
        launcher: &'static str,
        folder: &'b Path,
        listed_id: &'b str,
    ) -> Result<SavedLogin<'b>> {
        Ok(SavedLogin {
            installed: Installed {
                key: launcher,
                recipe: CATALOG.recipe(launcher)?,
                // The launcher does not have to be on this PC. The path is only compared with those in
                // the recipe.
                folder: "/launcher",
                system: self.system,
            },
            folder,
            listed_id,
        })
    }

    /// The C# version left out characters that Windows does not allow. Version 4 replaces them.
    fn folder_name(&self, key: &str) -> String {
        let older = key.replace([':', '/', '\\'], "");
        let has_list = |name: &str| Path::new(&index::list_file(self.data, name)).is_file();
        if !has_list(key) && has_list(&older) {
            older
        } else {
            key.to_owned()
        }
    }

    /// The accounts that Steam's own list has lost. The other ones are in RASwitcher already.
    fn steam_accounts(&self) -> Result<Vec<Found>> {
        let accounts = steam::read(self.data)?;
        let Some(steam) = root::find(self.system, self.system, self.steam) else {
            return Ok(Vec::new());
        };
        if accounts.is_empty() {
            return Ok(Vec::new());
        }
        let steams = LoginUsers::read(&steam.folder)?;
        let lost = accounts
            .into_iter()
            .filter(|known| steams.find(&known.id).is_none());
        let order = index::read_order(self.data, STEAM)?;
        let mut lost: BTreeMap<_, _> = lost.map(|known| (known.id.clone(), known)).collect();
        let ids: Vec<String> = {
            let known = lost.keys().map(String::as_str).collect();
            let order: Vec<_> = order.iter().map(String::as_str).collect();
            let ordered = ordered_ids(&known, &order).into_iter();
            ordered.map(str::to_owned).collect()
        };
        let accounts = ids.into_iter().filter_map(|id| lost.remove(&id));
        Ok(accounts.map(|known| self.lost_account(known)).collect())
    }

    fn lost_account(&self, known: Known) -> Found {
        let names = [&known.name, &known.login, &known.id];
        let name = names.into_iter().find(|name| !name.is_empty());
        Found {
            launcher: STEAM,
            id: known.id.clone(),
            name: name.cloned().unwrap_or_default(),
            last_used: String::new(),
            // Without the name for the sign-in, Steam cannot open the account.
            state: match known.login.is_empty() {
                true => State::NeedsSignIn,
                false => State::Ready,
            },
            picture: self.picture(STEAM, &known.id),
            folder: None,
            known,
        }
    }

    /// The picture that the user has chosen for an account in TcNo.
    fn picture(&self, launcher: &str, id: &str) -> Option<PathBuf> {
        let id = id.trim();
        if id.is_empty() || id.contains(['/', '\\', ':']) {
            return None;
        }
        let folders = ["wwwroot", "img", "profiles", &picture_folder(launcher)];
        let folder = folders
            .into_iter()
            .fold(PathBuf::from(self.data), |path, name| path.join(name));
        let is_file = |path: &PathBuf| {
            let found = path.symlink_metadata();
            found.is_ok_and(|found| found.is_file())
        };
        if !is_file(&folder.join(format!("{id}.manual_profile"))) {
            return None;
        }
        let mut pictures = PICTURES
            .map(|end| folder.join(format!("{id}.{end}")))
            .into_iter();
        pictures.find(is_file)
    }

    /// Copies the chosen accounts, each named by its launcher and its ID in TcNo's list. One that fails
    /// leaves nothing behind, and the other ones still come. One that TcNo has deleted meanwhile is not
    /// in the result. `next` is called before each one.
    ///
    /// No other job begins before the caller drops the guard. Until then it can add to the accounts.
    pub fn import(
        &self,
        jobs: &Jobs,
        chosen: &[(String, String)],
        next: &mut dyn FnMut(&Found),
    ) -> Result<(Vec<Imported>, Box<dyn JobGuard>)> {
        let guard = jobs.begin()?;
        let here = jobs.accounts.read()?;
        let list = self.list(&here)?;
        let mut numbers = BTreeMap::new();
        let mut imported = Vec::new();
        for account in list.accounts {
            let number = numbers.entry(account.launcher).or_insert_with(|| {
                let accounts = here.of(account.launcher).iter();
                let last = accounts.filter_map(|account| account.order).max();
                last.map_or(0, |last| last.saturating_add(1))
            });
            let order = *number;
            *number = number.saturating_add(1);
            let is_chosen = |(launcher, id): &(String, String)| {
                *launcher == account.launcher && *id == account.id
            };
            if !chosen.iter().any(is_chosen) {
                continue;
            }
            next(&account);
            let result = self.copy(jobs, &account, order);
            if let Err(error) = &result {
                let details = [
                    ("launcher", Detail::Text(account.launcher)),
                    ("code", error.into()),
                ];
                jobs.log.write(self.system.now(), "not_imported", &details);
            }
            imported.push(Imported { account, result });
        }
        Ok((imported, guard))
    }

    fn copy(&self, jobs: &Jobs, account: &Found, order: u32) -> Result<Account> {
        if account.state != State::Ready {
            return Err(Error::unexpected("this account cannot be copied"));
        }
        let launcher = account.launcher;
        let mut known = account.known.clone();
        let file = random_name()?;
        if let Some(folder) = &account.folder {
            let work = jobs.vault.work_folder()?;
            self.login(launcher, folder, &account.id)?
                .copy(work.path())?;
            known.id = self.login(launcher, work.path(), &account.id)?.check()?;
            jobs.vault.save(launcher, &file, work.path())?;
        }
        let added = jobs.accounts.change(|accounts| {
            if find_same(accounts, launcher, &known.id).is_some() {
                return Err(Error::unexpected("the account is already here"));
            }
            accounts.login_saved(launcher, &known, &file);
            if account.folder.is_some() {
                accounts.set_label(launcher, &known.id, &account.name);
            }
            let mut accounts = accounts.of_mut(launcher).iter_mut();
            let added = accounts.find(|account| account.id == known.id);
            let added = added.ok_or_else(|| Error::unexpected("the account was not added"))?;
            added.order = Some(order);
            Ok(added.clone())
        });
        let added = added.and_then(|added| added);
        if added.is_err() && account.folder.is_some() {
            let _ = jobs.vault.remove(launcher, &file);
        }
        added
    }
}

/// A saved account with this ID. Some launchers do not always write an ID with the same capital
/// letters, and an account must never get an older login from TcNo.
fn find_same<'a>(accounts: &'a Accounts, launcher: &str, id: &str) -> Option<&'a Account> {
    let id = without_case(id);
    let mut accounts = accounts.of(launcher).iter();
    accounts.find(|account| account.removed_at.is_none() && without_case(&account.id) == id)
}

/// TcNo can have an account twice, for example once from the C# version under an ID that this version
/// made up. The entry with the launcher's own ID counts, or else the one that was used last.
fn without_older_copies(accounts: Vec<Found>) -> Vec<Found> {
    let name = |account: &Found| (account.launcher, without_case(&account.known.id));
    let rank = |account: &Found| {
        (
            account.state == State::Ready,
            without_case(&account.id) == without_case(&account.known.id),
            account.last_used.clone(),
        )
    };
    let mut best = BTreeMap::new();
    for (at, account) in accounts.iter().enumerate() {
        let first = best.entry(name(account)).or_insert(at);
        if rank(account) > rank(&accounts[*first]) {
            *first = at;
        }
    }
    let kept: BTreeSet<_> = best.into_values().collect();
    let numbered = accounts.into_iter().enumerate();
    numbered
        .filter(|(at, _)| kept.contains(at))
        .map(|(_, account)| account)
        .collect()
}

/// The name of the folder in which TcNo keeps the pictures of a launcher.
fn picture_folder(launcher: &str) -> String {
    let name = launcher.trim().to_lowercase();
    let name = name.chars().filter_map(|c| match c {
        ' ' | '/' | '\\' => Some('_'),
        c if c.is_alphanumeric() || "-_".contains(c) => Some(c),
        _ => None,
    });
    name.collect()
}
