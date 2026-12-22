//! Steam's list of accounts, `loginusers.vdf`, and which of them it signs in.
//!
//! Only the marks that select an account are changed. Everything else in the file stays as Steam
//! has written it.

use std::path::{Path, PathBuf};

use super::root;
use super::vdf::{Change, Document, Entry, without_repeated};
use crate::accounts::Account;
use crate::error::{Cause, Error, Problem, Result};
use crate::fsutil;

const MOST_RECENT: &str = "MostRecent";
const AUTO_LOGIN: &str = "AutoLogin";
const REMEMBER: &str = "RememberPassword";
const OFFLINE: &str = "WantsOfflineMode";
const NO_OFFLINE_WARNING: &str = "SkipOfflineModeWarning";

/// The list with the text that it was read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginUsers {
    document: Document,
}

/// What is in the place of the list.
enum File {
    List(LoginUsers),
    /// No file, or an empty one.
    Nothing,
    Damaged,
}

/// One account in Steam's list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct User<'a> {
    row: &'a Entry,
}

impl<'a> User<'a> {
    /// The SteamID64.
    pub fn id(self) -> &'a str {
        self.row.key.trim()
    }

    /// The name for the sign-in.
    pub fn login(self) -> &'a str {
        self.text("AccountName")
    }

    /// The name that others see.
    pub fn name(self) -> &'a str {
        self.text("PersonaName")
    }

    /// Nothing if the field is missing or empty.
    pub fn text(self, field: &str) -> &'a str {
        text(self.row, field)
    }
}

/// The first text with this name that is not empty. The case of letters in a name does not count.
pub fn text<'a>(section: &'a Entry, name: &str) -> &'a str {
    let entries = without_repeated(section.entries()).into_iter();
    let mut texts = entries.filter(|entry| same(&entry.key, name));
    texts
        .find_map(|entry| entry.text().filter(|text| !text.is_empty()))
        .unwrap_or_default()
}

fn same(one: &str, other: &str) -> bool {
    one.to_lowercase() == other.to_lowercase()
}

impl LoginUsers {
    /// Reads the list. If the file is missing or damaged, its backup counts.
    pub fn read(folder: &Path) -> Result<Self> {
        let path = root::login_users(folder);
        let list = Self::read_file(&path)?;
        if let File::List(list) = list {
            return Ok(list);
        }
        match (list, Self::read_file(&backup(&path))?) {
            (_, File::List(backup)) if !backup.users().is_empty() => Ok(backup),
            (File::Nothing, _) => Ok(Self::empty()),
            _ => Err(Problem::AccountListUnreadable.into()),
        }
    }

    /// Fails only if the system does not let the app read the file. A locked file is not a damaged
    /// one, and the older backup must not replace it.
    fn read_file(path: &Path) -> Result<File> {
        let bytes = match fsutil::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.cause() == Some(Cause::NotFound) => return Ok(File::Nothing),
            Err(error) => return Err(error),
        };
        if bytes.trim_ascii().is_empty() {
            return Ok(File::Nothing);
        }
        Ok(
            match Document::parse(bytes).map(|document| Self { document }) {
                Ok(list) if list.section().is_some() => File::List(list),
                _ => File::Damaged,
            },
        )
    }

    fn empty() -> Self {
        let document = Document::parse("\"users\"\n{\n}\n").expect("this is a whole file");
        Self { document }
    }

    /// The section with one entry for each account.
    fn section(&self) -> Option<&Entry> {
        let root = self.document.root()?;
        (same(&root.key, "users") && root.text().is_none()).then_some(root)
    }

    /// The accounts that have a name.
    pub fn users(&self) -> Vec<User<'_>> {
        let rows = self.section().map_or(&[][..], Entry::entries);
        let users = without_repeated(rows).into_iter().map(|row| User { row });
        users
            .filter(|user| is_steam_id(user.id()))
            .filter(|user| !user.login().is_empty() || !user.name().is_empty())
            .collect()
    }

    pub fn find(&self, id: &str) -> Option<User<'_>> {
        self.users().into_iter().find(|user| user.id() == id)
    }

    /// The account that Steam signs in by itself. Newer versions of Steam mark it with `AutoLogin`,
    /// and older ones only with `MostRecent`.
    pub fn selected(&self) -> Option<User<'_>> {
        let users = self.users();
        let newer = users.iter().any(|u| !u.text(AUTO_LOGIN).trim().is_empty());
        let mark = if newer { AUTO_LOGIN } else { MOST_RECENT };
        let mut marked = users.into_iter().filter(|u| u.text(mark).trim() == "1");
        match (marked.next(), marked.next()) {
            (Some(user), None) => Some(user),
            _ => None,
        }
    }

    /// The name that Steam needs to sign this account in. Nothing if neither Steam nor the app
    /// knows it.
    pub fn login_name<'a>(&'a self, account: &'a Account) -> Option<&'a str> {
        let in_list = self.find(&account.id).map_or("", User::login);
        let names = [in_list, &account.login].map(str::trim);
        names.into_iter().find(|name| !name.is_empty())
    }

    /// The same list with this account selected, or nobody. An account that Steam has lost is added
    /// again.
    pub fn select(&self, account: Option<&Account>) -> Result<Self> {
        let section = self.section().ok_or_else(no_section)?;
        let lost = account.filter(|account| self.find(&account.id).is_none());
        let mut changes = Vec::new();
        for row in section.entries().iter().filter(|row| row.text().is_none()) {
            if account.is_none_or(|account| row.key.trim() != account.id) {
                for mark in [MOST_RECENT, AUTO_LOGIN] {
                    changes.extend(replace(row, mark, "0"));
                }
            } else if lost.is_some() {
                // It has no name, so Steam cannot use it.
                changes.push(self.document.remove(row));
            } else {
                for mark in [REMEMBER, MOST_RECENT, AUTO_LOGIN] {
                    if fields(row, mark).next().is_none() {
                        changes.push(self.document.add_text(row, mark, "1"));
                    }
                    changes.extend(replace(row, mark, "1"));
                }
                for mark in [OFFLINE, NO_OFFLINE_WARNING] {
                    changes.extend(replace(row, mark, "0"));
                }
            }
        }
        if let Some(lost) = lost {
            let login = self.login_name(lost).ok_or(Problem::LoginUnusable)?;
            let fields = [
                ("AccountName", login),
                ("PersonaName", &lost.name),
                (REMEMBER, "1"),
                (OFFLINE, "0"),
                (NO_OFFLINE_WARNING, "0"),
                (MOST_RECENT, "1"),
                (AUTO_LOGIN, "1"),
            ];
            changes.push(self.document.add_section(section, &lost.id, &fields));
        }
        self.with(changes)
    }

    /// The same list without this account.
    pub fn without(&self, id: &str) -> Result<Self> {
        let rows = self.section().map_or(&[][..], Entry::entries).iter();
        let rows = rows.filter(|row| row.key.trim() == id);
        self.with(rows.map(|row| self.document.remove(row)).collect())
    }

    fn with(&self, changes: Vec<Change>) -> Result<Self> {
        let document = self.document.with(changes)?;
        Ok(Self { document })
    }

    /// Replaces Steam's file. The one before becomes the backup, but only if it has accounts.
    pub fn write(&self, folder: &Path) -> Result<()> {
        let path = root::login_users(folder);
        if let File::List(before) = Self::read_file(&path)?
            && !before.users().is_empty()
        {
            fsutil::write(&backup(&path), before.document.bytes())?;
        }
        fsutil::write(&path, self.document.bytes())
    }
}

fn backup(list: &Path) -> PathBuf {
    list.with_extension("vdf_last")
}

fn no_section() -> Error {
    Error::unexpected("the account list has no place for accounts")
}

/// All fields with this name, because it is not known which one of several counts for Steam.
fn fields<'a>(row: &'a Entry, name: &str) -> impl Iterator<Item = &'a Entry> {
    row.entries()
        .iter()
        .filter(move |entry| same(&entry.key, name))
}

/// Gives a field another text where it has one. A missing field stays missing.
fn replace(row: &Entry, name: &str, text: &str) -> impl Iterator<Item = Change> {
    fields(row, name)
        .filter(move |entry| entry.text() != Some(text))
        .map(move |entry| entry.set(text))
}

/// Turns off the list of accounts that Steam can show when it starts, or it would not sign in the
/// selected one. A file that is missing, damaged or without this setting stays as it is.
pub fn hide_chooser(folder: &Path) -> Result<()> {
    let path = folder.join("config").join("config.vdf");
    let bytes = match fsutil::read(&path) {
        Err(error) if error.cause() == Some(Cause::NotFound) => return Ok(()),
        bytes => bytes?,
    };
    let Ok(document) = Document::parse(bytes) else {
        return Ok(());
    };
    let root = document.root();
    match root.and_then(|root| find_below(root, "AlwaysShowUserChooser")) {
        Some(chooser) if chooser.text() != Some("0") => {
            let document = document.with(vec![chooser.set("0")])?;
            fsutil::write(&path, document.bytes())
        }
        _ => Ok(()),
    }
}

fn find_below<'a>(section: &'a Entry, name: &str) -> Option<&'a Entry> {
    section.entries().iter().find_map(|entry| {
        if same(&entry.key, name) {
            Some(entry)
        } else {
            find_below(entry, name)
        }
    })
}

/// Whether this looks like a SteamID64, such as `76561197960265729`.
pub fn is_steam_id(text: &str) -> bool {
    let text = text.trim();
    (15..=20).contains(&text.len())
        && text.bytes().all(|b| b.is_ascii_digit())
        && text.parse::<u64>().is_ok()
}
