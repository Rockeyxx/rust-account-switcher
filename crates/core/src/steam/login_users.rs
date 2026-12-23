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
use crate::launcher::Offline;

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

    pub fn offline(self) -> Offline {
        let is_on = |mark| self.text(mark).trim() == "1";
        Offline {
            wanted: is_on(OFFLINE),
            without_question: is_on(NO_OFFLINE_WARNING),
        }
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

pub(super) fn same(one: &str, other: &str) -> bool {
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
        let login = account.map(|account| self.login_name(account).ok_or(Problem::LoginUnusable));
        let login = login.transpose()?.unwrap_or_default();
        // Steam cannot use a row without the name for the sign-in, so such an account is lost too.
        let has_login = |user: User<'_>| !user.login().trim().is_empty();
        let lost = account.filter(|account| !self.find(&account.id).is_some_and(has_login));
        let mut changes = Vec::new();
        for row in section.entries().iter().filter(|row| row.text().is_none()) {
            if account.is_none_or(|account| row.key.trim() != account.id) {
                for mark in [MOST_RECENT, AUTO_LOGIN] {
                    changes.extend(self.mark(row, mark, false));
                }
            } else if lost.is_some() {
                changes.push(self.document.remove(row));
            } else {
                for mark in [REMEMBER, MOST_RECENT, AUTO_LOGIN] {
                    changes.extend(self.mark(row, mark, true));
                }
                for mark in [OFFLINE, NO_OFFLINE_WARNING] {
                    changes.extend(self.mark(row, mark, false));
                }
            }
        }
        if let Some(lost) = lost {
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

    /// The same list, but Steam starts this account in offline mode or not.
    pub fn with_offline(&self, id: &str, offline: Offline) -> Result<Self> {
        let marks = [
            (OFFLINE, offline.wanted),
            (NO_OFFLINE_WARNING, offline.without_question),
        ];
        let rows = self.section().map_or(&[][..], Entry::entries).iter();
        let rows = rows.filter(|row| row.key.trim() == id && row.text().is_none());
        let changes = rows.flat_map(|row| {
            let marks = marks.into_iter();
            marks.flat_map(|(mark, on)| self.mark(row, mark, on))
        });
        self.with(changes.collect())
    }

    /// Turns a mark on or off. A mark that is not there is off, and stays away then.
    fn mark(&self, row: &Entry, name: &str, on: bool) -> Vec<Change> {
        if on && fields(row, name).next().is_none() {
            return vec![self.document.add_text(row, name, "1")];
        }
        replace(row, name, if on { "1" } else { "0" }).collect()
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
        .filter(move |entry| entry.text().is_some_and(|before| before != text))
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
        Some(chooser) if chooser.text().is_some_and(|text| text != "0") => {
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

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    const GRIZZLY: &str = "76561197960265729";
    const COYOTE: &str = "76561197960265730";
    const JELLYFISH: &str = "76561197960265731";

    /// Every odd thing that the app has to leave alone: comments, blanks, an unknown and an empty
    /// field, other line ends, and names with quotes, backslashes and letters of other scripts.
    const FILE: &str = "\u{feff}\"users\" // all\r\n{\r\n\t\"76561197960265729\"\r\n\t{\r\n\
        \t\t\"AccountName\"\t\t\"grizzly\"\r\n\t\t\"PersonaName\"   \"Gri\\\"zz\\\\ly\"\r\n\
        \t\t\"RememberPassword\"\t\t\"1\"\r\n\t\t\"mostrecent\"\t\t\"1\"\r\n\t\t\"New\"\t\t\"\"\r\n\t}\r\n\
        \t\"76561197960265730\"\r\n\t{\r\n\t\t\"AccountName\"\t\t\"coyote\"\r\n\
        \t\t\"PersonaName\"\t\t\"水母 🪼\"\r\n\t\t\"WantsOfflineMode\"\t\t\"1\"\r\n\
        \t\t\"MostRecent\"\t\t\"0\"\r\n\t}\r\n}\r\n";

    fn list(text: &str) -> LoginUsers {
        let document = Document::parse(text).unwrap();
        LoginUsers { document }
    }

    fn text_of(list: &LoginUsers) -> String {
        String::from_utf8(list.document.bytes().to_vec()).unwrap()
    }

    fn account(id: &str, login: &str, name: &str) -> Account {
        Account {
            id: id.into(),
            login: login.into(),
            name: name.into(),
            ..Account::default()
        }
    }

    /// A Steam folder with this list and this backup. Nothing means that the file is missing.
    fn steam(main: Option<&str>, last: Option<&str>) -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        let path = root::login_users(folder.path());
        fs::create_dir(path.parent().unwrap()).unwrap();
        for (path, text) in [(backup(&path), last), (path, main)] {
            if let Some(text) = text {
                fs::write(path, text).unwrap();
            }
        }
        folder
    }

    #[test]
    fn only_the_marks_change() {
        let selected = list(FILE).select(Some(&account(COYOTE, "", ""))).unwrap();
        let expected = FILE
            .replace("\"mostrecent\"\t\t\"1\"", "\"mostrecent\"\t\t\"0\"")
            .replace("\"WantsOfflineMode\"\t\t\"1\"", "\"WantsOfflineMode\"\t\t\"0\"")
            .replace(
                "\"MostRecent\"\t\t\"0\"\r\n",
                "\"MostRecent\"\t\t\"1\"\r\n\t\t\"RememberPassword\"\t\t\"1\"\r\n\t\t\"AutoLogin\"\t\t\"1\"\r\n",
            );
        assert_eq!(text_of(&selected), expected);
        assert_eq!(selected.selected().map(User::id), Some(COYOTE));

        // The way back leaves only the new marks behind.
        let back = selected.select(Some(&account(GRIZZLY, "", ""))).unwrap();
        assert_eq!(back.selected().map(User::name), Some("Gri\"zz\\ly"));
        assert_eq!(back.find(COYOTE).unwrap().text(REMEMBER), "1");
    }

    #[test]
    fn nobody_can_be_selected() {
        let nobody = list(FILE).select(None).unwrap();
        assert_eq!(nobody.selected(), None);
        let expected = FILE.replace("\"mostrecent\"\t\t\"1\"", "\"mostrecent\"\t\t\"0\"");
        assert_eq!(text_of(&nobody), expected);
    }

    #[test]
    fn a_lost_account_comes_back() {
        let lost = account(JELLYFISH, "jellyfish", r#"Qualle \ "J" 🪼"#);
        for list in [list(FILE), LoginUsers::empty()] {
            let selected = list.select(Some(&lost)).unwrap();
            let user = selected.selected().unwrap();
            assert_eq!((user.id(), user.login()), (JELLYFISH, "jellyfish"));
            assert_eq!(user.name(), lost.name);
            assert_eq!(selected.users().len(), list.users().len() + 1);
        }
    }

    #[test]
    fn an_account_without_a_name_for_the_sign_in_cannot_be_selected() {
        let listed = list(&FILE.replace("\"coyote\"", "\" \""));
        for id in [JELLYFISH, COYOTE] {
            let refused = listed.select(Some(&account(id, " ", "C")));
            assert!(matches!(
                refused,
                Err(Error::Problem(Problem::LoginUnusable))
            ));
        }
        // The app still knows the name.
        let selected = listed.select(Some(&account(COYOTE, "coyote", "C")));
        let selected = selected.unwrap();
        assert_eq!(selected.selected().unwrap().login(), "coyote");
        assert_eq!(selected.users().len(), 2);
    }

    #[test]
    fn a_steam_id_has_only_digits() {
        assert!(is_steam_id(" 76561197960265729 "));
        for text in [
            "",
            "+6561197960265729",
            "7656119796026572x",
            "99999999999999999999",
        ] {
            assert!(!is_steam_id(text), "{text}");
        }
    }

    #[test]
    fn a_row_without_a_name_is_replaced() {
        let text = FILE
            .replace("\"coyote\"", "\"\"")
            .replace("\"水母 🪼\"", "\"\"");
        let selected = list(&text)
            .select(Some(&account(COYOTE, "coyote", "C")))
            .unwrap();
        assert_eq!(selected.users().len(), 2);
        assert_eq!(text_of(&selected).matches(COYOTE).count(), 1);
    }

    #[test]
    fn a_removed_account_takes_only_its_row() {
        let start = FILE.find(&format!("\t\"{COYOTE}\"")).unwrap();
        let expected = format!("{}}}\r\n", &FILE[..start]);
        assert_eq!(text_of(&list(FILE).without(COYOTE).unwrap()), expected);
        assert_eq!(list(FILE).without(JELLYFISH).unwrap(), list(FILE));
    }

    #[test]
    fn a_damaged_list_never_replaces_its_backup() {
        let half = &FILE[..FILE.len() / 2];
        let read = |main, last| LoginUsers::read(steam(main, last).path());
        let coyote = account(COYOTE, "", "");
        for damaged in [
            half,
            "\0\0\0\0",
            "\"other\" { }",
            "\"users\" \"x\"",
            "",
            "\n",
        ] {
            let folder = steam(Some(damaged), Some(FILE));
            let found = LoginUsers::read(folder.path()).unwrap();
            assert_eq!(found, list(FILE), "{damaged}");
            found
                .select(Some(&coyote))
                .unwrap()
                .write(folder.path())
                .unwrap();
            let path = root::login_users(folder.path());
            assert_eq!(fs::read_to_string(backup(&path)).unwrap(), FILE);
            let new = LoginUsers::read(folder.path()).unwrap();
            assert_eq!(new.selected().map(User::id), Some(COYOTE));
        }
        for last in [None, Some(half), Some("\"users\" { }"), Some("")] {
            let error = read(Some(half), last).unwrap_err();
            assert!(matches!(
                error,
                Error::Problem(Problem::AccountListUnreadable)
            ));
            // Nothing to lose here.
            assert_eq!(read(None, last).unwrap(), LoginUsers::empty());
            assert_eq!(read(Some(""), last).unwrap(), LoginUsers::empty());
        }
        assert_eq!(read(None, Some(FILE)).unwrap(), list(FILE));
    }

    #[test]
    fn the_last_removed_account_stays_away() {
        let one = "\"users\"\n{\n\t\"76561197960265729\"\n\t{\n\t\t\"AccountName\"\t\t\"grizzly\"\n\t}\n}\n";
        let folder = steam(Some(one), None);
        let without = list(one).without(GRIZZLY).unwrap();
        without.write(folder.path()).unwrap();
        let found = LoginUsers::read(folder.path()).unwrap();
        assert!(found.users().is_empty());
        // An empty list is no use as a backup.
        found.write(folder.path()).unwrap();
        let path = root::login_users(folder.path());
        assert_eq!(fs::read_to_string(backup(&path)).unwrap(), one);
    }

    #[test]
    fn a_list_that_cannot_be_opened_is_not_a_damaged_one() {
        let folder = steam(None, Some(FILE));
        fs::create_dir(root::login_users(folder.path())).unwrap();
        let error = LoginUsers::read(folder.path()).unwrap_err();
        assert!(matches!(error, Error::System { .. }));
        assert!(list(FILE).write(folder.path()).is_err());
    }

    #[test]
    fn the_chooser_is_turned_off_where_it_is_on() {
        let config = |value: &str| {
            format!(
                "\"InstallConfigStore\"\r\n{{\r\n  \"Steam\" {{ \"AlwaysShowUserChooser\"  \"{value}\" }} // x\r\n}}\r\n"
            )
        };
        let folder = steam(None, None);
        let path = folder.path().join("config").join("config.vdf");
        hide_chooser(folder.path()).unwrap();
        assert!(!path.exists());
        for (before, after) in [
            (config("1"), config("0")),
            (config("0"), config("0")),
            ("\"a\" { }".into(), "\"a\" { }".into()),
            ("\"a\" {".into(), "\"a\" {".into()),
        ] {
            fs::write(&path, before).unwrap();
            hide_chooser(folder.path()).unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), after);
        }
    }
}
