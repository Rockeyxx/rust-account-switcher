//! One launcher with everything real: its program, its files and its registry key. The program is
//! the dummy launcher with `--login`, which says what a good login is.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use raswitcher_core::accounts::Account;
use raswitcher_core::error::{Error, Result};
use raswitcher_core::fsutil;
use raswitcher_core::journal::{Before, Note};
use raswitcher_core::launcher::{
    Confirmation, Forgotten, Found, Job, Known, Launcher, Progress, Saving, SignedIn, Step,
};
use raswitcher_core::os::windows::Windows;
use raswitcher_core::os::{
    Close, CloseMethod, Key, Programs, Registry, Start, Value, running, wait_until,
};
use raswitcher_core::vault::{Vault, WorkFolder};

pub const KEY: &str = "Riot Games";
/// The last one names the account, so it is written last.
const FILES: [&str; 2] = ["settings.ini", "login.dat"];

pub struct RealFiles {
    pub program: PathBuf,
    pub data: PathBuf,
    pub key: Key,
    pub vault: Vault,
}

impl RealFiles {
    fn names(&self) -> Vec<String> {
        vec![self.program.file_name().unwrap().to_str().unwrap().into()]
    }

    fn folder(&self) -> &Path {
        self.program.parent().unwrap()
    }

    fn file(&self, name: &str) -> PathBuf {
        self.data.join(name)
    }

    fn known(&self) -> Option<Known> {
        let login = fs::read_to_string(self.file("login.dat")).ok()?;
        let id = login.split_once(' ')?.0.to_owned();
        Some(Known {
            name: format!("Name of {id}"),
            id,
            ..Known::default()
        })
    }

    fn user(&self) -> Result<Option<String>> {
        Ok(match Windows.value(&self.key, "User")? {
            Some(Value::Text(user)) => Some(user),
            _ => None,
        })
    }

    fn replace(&self, login: Option<&WorkFolder>, name: &str) -> Result<()> {
        fsutil::remove(&self.file(name))?;
        match login {
            Some(login) => fsutil::copy_file_into(&login.path().join(name), &self.data),
            None => Ok(()),
        }
    }
}

fn system<T>(result: std::io::Result<T>) -> Result<T> {
    result.map_err(Error::system(|| "the launcher of the test"))
}

impl Launcher for RealFiles {
    fn key(&self) -> &str {
        KEY
    }

    fn find(&self) -> Option<Found> {
        Some(Found {
            program: self.program.clone(),
            folder: self.folder().into(),
        })
    }

    fn accounts(&self) -> Result<Vec<Known>> {
        Ok(Vec::new())
    }

    fn signed_in(&self) -> Result<SignedIn> {
        Ok(self.known().map_or(SignedIn::Nobody, SignedIn::Account))
    }

    fn is_open(&self) -> Result<bool> {
        let programs = running(&Windows, &self.names(), self.folder())?;
        Ok(!programs.is_empty())
    }

    fn check(&mut self, target: Option<&Account>, _job: &Job<'_>) -> Result<()> {
        target.map_or(Ok(()), |target| self.vault.check(KEY, &target.file))
    }

    fn close(&mut self, _job: &Job<'_>) -> Result<()> {
        Windows.close(&Close {
            names: self.names(),
            folder: self.folder().into(),
            method: CloseMethod::Ask { quit: None },
        })
    }

    fn save_current(&mut self, into: &Account, _saving: Saving, _job: &Job<'_>) -> Result<Known> {
        let known = self.known().ok_or(Error::unexpected("nobody"))?;
        let folder = self.vault.work_folder()?;
        for name in FILES {
            fsutil::copy_file_into(&self.file(name), folder.path())?;
        }
        let user = self.user()?.unwrap_or_default();
        system(fs::write(folder.path().join("registry"), user))?;
        self.vault.save(KEY, &into.file, folder.path())?;
        Ok(known)
    }

    fn before(&self) -> Result<Before> {
        Ok([("User".into(), self.user()?)].into())
    }

    fn write(&mut self, target: Option<&Account>, _job: &Job<'_>) -> Result<()> {
        let login = target.map(|target| self.vault.open(KEY, &target.file));
        let login = login.transpose()?;
        fsutil::remove(&self.file(FILES[1]))?;
        self.replace(login.as_ref(), FILES[0])?;
        match &login {
            Some(login) => {
                let user = system(fs::read_to_string(login.path().join("registry")))?;
                Windows.set_value(&self.key, "User", &Value::Text(user))?;
            }
            None => Windows.delete_key(&self.key)?,
        }
        self.replace(login.as_ref(), FILES[1])
    }

    fn start(&mut self, _quietly: bool, _job: &Job<'_>) -> Result<()> {
        let data = self.data.to_str().unwrap();
        let args = ["--login", data, "--key", &self.key.path];
        Windows.start(&Start {
            program: self.program.clone(),
            args: args.map(str::to_owned).into(),
            hidden: false,
        })
    }

    fn new_sign_in(&mut self, _job: &Job<'_>) -> Result<Option<Known>> {
        Ok(self.known())
    }

    /// The launcher shows the account as the title of its window.
    fn confirm(&mut self, target: &Account, _job: &Job<'_>) -> Result<Confirmation> {
        let shown = wait_until(&Windows, Duration::from_secs(10), || {
            let programs = running(&Windows, &self.names(), self.folder())?;
            let mut titles = programs.iter().filter_map(|p| Windows.window_title(p.id));
            Ok(titles.any(|title| title == target.id))
        });
        Ok(match shown? {
            true => Confirmation::Confirmed,
            false => Confirmation::NotConfirmed,
        })
    }

    fn used_since(&self, _note: &Note) -> Result<bool> {
        self.is_open()
    }

    fn forget(&mut self, account: &Account) -> Result<Forgotten> {
        self.vault.remove(KEY, &account.file)?;
        Ok(Forgotten::Gone)
    }
}

/// Calls the function at each step.
pub struct OnStep<F>(pub F);

impl<F: Fn(Step)> Progress for OnStep<F> {
    fn step(&self, step: Step) {
        (self.0)(step);
    }

    fn cancelled(&self) -> bool {
        false
    }

    fn says_signed_in(&self) -> bool {
        false
    }
}
