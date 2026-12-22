//! Steam's list of accounts, `loginusers.vdf`, and which of them it signs in.
//!
//! Only the marks that select an account are changed. Everything else in the file stays as Steam
//! has written it.

use std::path::{Path, PathBuf};

use super::root;
use super::vdf::{Change, Document, Entry, without_repeated};
use crate::accounts::Account;
use crate::error::{Error, Result};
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
    /// Reads the list, or its backup if that is not possible.
    pub fn read(folder: &Path) -> Result<Self> {
        let path = root::login_users(folder);
        let list = Self::read_file(&path);
        if list.as_ref().is_ok_and(|list| !list.users().is_empty()) {
            return list;
        }
        let backup = backup(&path);
        if !backup.is_file() {
            return list;
        }
        match (list, Self::read_file(&backup)) {
            (_, Ok(backup)) if !backup.users().is_empty() => Ok(backup),
            (Ok(_), Err(error)) => Err(error),
            (list, _) => list,
        }
    }

    fn read_file(path: &Path) -> Result<Self> {
        let document = Document::parse(fsutil::read(path)?)?;
        Ok(Self { document })
    }

    pub fn empty() -> Self {
        let document = Document::parse("\"users\"\n{\n}\n").expect("this is a whole file");
        Self { document }
    }

    /// The section with one entry for each account.
    fn section(&self) -> Option<&Entry> {
        let root = self.document.root()?;
        let entries = without_repeated(root.entries());
        let named = entries.iter().find(|entry| entry.key == "users");
        let named = named.or_else(|| entries.iter().find(|entry| same(&entry.key, "users")));
        let new = entries.is_empty() && same(&root.key, "users");
        let outer = new || entries.first().is_some_and(|entry| is_steam_id(&entry.key));
        named
            .copied()
            .or(outer.then_some(root))
            .filter(|section| section.text().is_none())
    }

    /// The accounts that have a name.
    pub fn users(&self) -> Vec<User<'_>> {
        let rows = self.section().map_or(&[][..], Entry::entries);
        let users = without_repeated(rows).into_iter().map(|row| User { row });
        users
            .filter(|user| !user.id().is_empty())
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
        match self.find(&account.id) {
            Some(user) => Some(user.login()),
            None => Some(account.login.trim()).filter(|login| !login.is_empty()),
        }
    }

    /// The same list with this account selected, or nobody. An account that Steam has lost is added
    /// again.
    pub fn select(&self, account: Option<&Account>) -> Result<Self> {
        let list = if self.section().is_some() {
            self
        } else {
            &Self::empty()
        };
        let document = &list.document;
        let section = list.section().ok_or_else(no_section)?;
        let lost = account.filter(|account| list.find(&account.id).is_none());
        let mut changes = Vec::new();
        for row in section.entries() {
            let selected = account.is_some_and(|account| row.key.trim() == account.id);
            if list.find(row.key.trim()).is_none() {
                changes.push(document.remove(row));
                continue;
            }
            let mark = if selected { "1" } else { "0" };
            let mut set = |field, text| changes.extend(set_field(document, row, field, text));
            set(MOST_RECENT, mark);
            set(AUTO_LOGIN, mark);
            set(REMEMBER, mark);
            if selected {
                set(OFFLINE, "0");
                set(NO_OFFLINE_WARNING, "0");
            }
        }
        if let Some(lost) = lost.filter(|a| !a.login.is_empty() || !a.name.is_empty()) {
            let fields = [
                ("AccountName", &*lost.login),
                ("PersonaName", &*lost.name),
                (REMEMBER, "1"),
                (OFFLINE, "0"),
                (NO_OFFLINE_WARNING, "0"),
                (MOST_RECENT, "1"),
                (AUTO_LOGIN, "1"),
            ];
            changes.push(document.add_section(section, &lost.id, &fields));
        }
        let document = document.with(changes)?;
        Ok(Self { document })
    }

    /// The same list without this account.
    pub fn without(&self, id: &str) -> Result<Self> {
        let rows = self.section().map_or(&[][..], Entry::entries).iter();
        let rows = rows.filter(|row| row.key.trim() == id || self.find(row.key.trim()).is_none());
        let changes = rows.map(|row| self.document.remove(row)).collect();
        let document = self.document.with(changes)?;
        Ok(Self { document })
    }

    /// Replaces Steam's file, and the backup with what was in the file before.
    pub fn write(&self, folder: &Path) -> Result<()> {
        let path = root::login_users(folder);
        if let Ok(before) = fsutil::read(&path)
            && !before.is_empty()
        {
            fsutil::write(&backup(&path), &before)?;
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

/// Sets a field, or adds it if it is missing.
fn set_field(document: &Document, row: &Entry, field: &str, text: &str) -> Vec<Change> {
    if row.text().is_some() {
        return Vec::new();
    }
    let there: Vec<_> = row
        .entries()
        .iter()
        .filter(|e| same(&e.key, field))
        .collect();
    if there.is_empty() {
        return vec![document.add_text(row, field, text)];
    }
    let others = there.iter().filter(|entry| entry.text() != Some(text));
    others.map(|entry| entry.set(text)).collect()
}

/// Turns off the list of accounts that Steam can show when it starts, or it would not sign in the
/// selected one.
pub fn hide_chooser(folder: &Path) -> Result<()> {
    let path = folder.join("config").join("config.vdf");
    let document = Document::parse(fsutil::read(&path)?)?;
    let chooser = document
        .root()
        .and_then(|root| find_below(root, "AlwaysShowUserChooser"));
    match chooser {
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
