//! The Microsoft Store. One registry value names its account.
//!
//! The Xbox profile has to survive every change of this value. If the value changes while the Xbox
//! app is open, the Xbox app signs itself out, and Windows forgets the profile. The order that kept
//! it on a real PC is the one in [`Store::write`]: both apps are closed and `GamingServices` is
//! stopped, then the value of the Store and the two values of the Xbox profile are written, and
//! then the service starts again. Which of these steps matters is not known, so none may be left
//! out.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use super::accounts::{self, address, text};
use super::xbox::Profile;
use super::{PAUSE, STAYS_FOR, STORE_APP, SignIns, XBOX_APP, gaming_services};
use crate::accounts::Account;
use crate::error::{Error, Problem, Result};
use crate::games;
use crate::journal::{Before, Journal, Note};
use crate::launcher::{
    Confirmation, Forgotten, Found, Job, Known, Launcher, Saving, SignedIn, Step,
};
use crate::os::{Hive, Key, System, Value};

const KEY: &str = "Microsoft Store";
const ACCOUNT: &str = "PrimaryWebAccountId";
const KEEPS_WITHIN: Duration = Duration::from_secs(15);

fn store_key() -> Key {
    let path = r"Software\Microsoft\Windows\CurrentVersion\Store";
    Key::new(Hive::CurrentUser, path)
}

pub struct Store {
    system: Arc<dyn System>,
    journal: Journal,
    sign_ins: SignIns,
    /// The app has closed the Xbox app and has to open it again.
    reopens_xbox: bool,
    /// The job has used `GamingServices`, so it has to run at the end.
    used_service: bool,
}

impl Store {
    /// `app` is the folder of RASwitcher, such as `%LocalAppData%\RASwitcher`.
    pub fn new(system: Arc<dyn System>, app: &Path) -> Self {
        Self {
            system,
            journal: Journal::new(app),
            sign_ins: SignIns::from(None, Step::WaitingForSignOut),
            reopens_xbox: false,
            used_service: false,
        }
    }

    /// In upper case, like the IDs of the saved accounts.
    fn current(&self) -> Result<Option<String>> {
        let id = text(&*self.system, &store_key(), ACCOUNT)?;
        Ok(id.map(|id| id.to_uppercase()))
    }

    fn known(&self, id: String) -> Result<Known> {
        Ok(Known {
            login: address(&*self.system, &id)?.unwrap_or_default(),
            id,
            ..Known::default()
        })
    }

    /// What the note on the disk says about the time before the job. A damaged note says nothing.
    fn noted(&self) -> Result<Option<Before>> {
        let note = match self.journal.read() {
            Err(Error::Unexpected(_)) => None,
            note => note?,
        };
        Ok(note
            .filter(|note| note.launcher == KEY)
            .map(|note| note.before))
    }

    /// The Xbox profile to protect. If the Xbox app has lost it since the job began, it is the one
    /// in `before`. Nothing if the Xbox app is missing or signed out.
    fn xbox_profile(&self, before: Option<Before>) -> Result<Option<Profile>> {
        if self.system.package_folder(XBOX_APP).is_none() {
            return Ok(None);
        }
        let now = Profile::read(&*self.system)?;
        Ok(now.or_else(|| Profile::noted(&before?)))
    }

    fn close_with_xbox(&mut self, apps: &[&str]) -> Result<()> {
        let system = &*self.system;
        self.reopens_xbox |= super::is_open(system, XBOX_APP)?;
        super::close(system, apps).map_err(|error| match error {
            // The message names the launcher of the job otherwise.
            Error::Problem(Problem::DidNotClose(names))
                if super::programs(system, &[STORE_APP]).is_ok_and(|left| left.is_empty()) =>
            {
                Problem::XboxDidNotClose(names).into()
            }
            error => error,
        })
    }

    /// Does `change` in a way that the Xbox app keeps this profile.
    fn with_profile(
        &mut self,
        profile: &Profile,
        change: impl FnOnce(&dyn System) -> Result<()>,
    ) -> Result<()> {
        self.used_service = true;
        let system = &*self.system;
        gaming_services::stopped_during(system, || {
            super::while_closed(system, XBOX_APP, || {
                change(system)?;
                profile.write(system)
            })
        })
    }

    /// Protects the Xbox profile after the user has changed the account of the Store. The note of the
    /// job is still on the disk, so this can be done later if the app is ended now.
    fn protect_afterwards(&mut self) -> Result<()> {
        let Some(profile) = self.xbox_profile(self.noted()?)? else {
            return Ok(());
        };
        // The game needs the service.
        if games::xbox_game_runs(&*self.system)? {
            return profile.write(&*self.system);
        }
        self.close_with_xbox(&[XBOX_APP])?;
        self.with_profile(&profile, |_| Ok(()))
    }

    /// Protects the Xbox profile after a job that was ended, if there is still a note. It could have
    /// been ended right between the values.
    fn protect_after_interruption(&mut self) -> Result<()> {
        let Some(before) = self.noted()? else {
            return Ok(());
        };
        let unchanged = self.current()? == before.get(ACCOUNT).cloned().flatten();
        // Then the Xbox app was opened after the job, and it has kept its profile.
        let is_fine = unchanged
            && Profile::read(&*self.system)?.is_some()
            && super::is_open(&*self.system, XBOX_APP)?;
        if is_fine {
            return Ok(());
        }
        self.protect_afterwards().or_else(|_| self.keep_values())
    }

    /// Writes the profile while the service may run. The service reads it at its next start. This is
    /// for when the service cannot be stopped, because Windows may have forgotten the profile.
    fn keep_values(&self) -> Result<()> {
        match self.xbox_profile(self.noted()?)? {
            Some(profile) => profile.write(&*self.system),
            None => Ok(()),
        }
    }

    fn reopen_xbox(&mut self) -> Result<()> {
        if self.reopens_xbox {
            self.system.open_package(XBOX_APP)?;
            self.reopens_xbox = false;
        }
        Ok(())
    }
}

impl Launcher for Store {
    fn key(&self) -> &str {
        KEY
    }

    fn find(&self) -> Option<Found> {
        super::find(&*self.system, STORE_APP)
    }

    fn accounts(&self) -> Result<Vec<Known>> {
        accounts::known(&*self.system)
    }

    fn signed_in(&self) -> Result<SignedIn> {
        Ok(match self.current()? {
            Some(id) => SignedIn::Account(self.known(id)?),
            None => SignedIn::Nobody,
        })
    }

    fn is_open(&self) -> Result<bool> {
        super::is_open(&*self.system, STORE_APP)
    }

    fn can_sign_out(&self) -> bool {
        false
    }

    fn stays_if_signed_in(&self) -> bool {
        true
    }

    fn check(&mut self, target: Option<&Account>, job: &Job<'_>) -> Result<()> {
        let system = &*self.system;
        games::refuse_while_xbox_game_runs(system)?;
        let Some(target) = target else {
            return Ok(());
        };
        if !self.accounts()?.iter().any(|known| known.id == target.id) {
            return Err(Problem::AccountUnknownToWindows.into());
        }
        super::check_programs(system, &[STORE_APP, XBOX_APP], job.answers)
    }

    fn close(&mut self, _job: &Job<'_>) -> Result<()> {
        if self.xbox_profile(self.noted()?)?.is_some() {
            self.close_with_xbox(&[STORE_APP, XBOX_APP])
        } else {
            super::close(&*self.system, &[STORE_APP])
        }
    }

    fn save_current(&mut self, _into: &Account, saving: Saving, job: &Job<'_>) -> Result<Known> {
        if saving == Saving::AfterSignIn {
            if self.xbox_profile(self.noted()?)?.is_some() {
                self.sign_ins.show(Step::FinishingSignIn, job);
            }
            self.protect_afterwards()?;
        }
        let id = self.current()?;
        self.known(id.ok_or_else(|| Error::unexpected("nobody is signed in"))?)
    }

    fn before(&self) -> Result<Before> {
        let mut before = Profile::note(self.xbox_profile(None)?.as_ref());
        before.insert(ACCOUNT.into(), self.current()?);
        Ok(before)
    }

    fn write(&mut self, target: Option<&Account>, _job: &Job<'_>) -> Result<()> {
        let target = target.ok_or_else(|| Error::unexpected("no account to write"))?;
        let id = Value::Text(target.id.clone());
        let write = |system: &dyn System| {
            super::while_closed(system, STORE_APP, || {
                system.set_value(&store_key(), ACCOUNT, &id)
            })
        };
        match self.xbox_profile(self.noted()?)? {
            Some(profile) => self.with_profile(&profile, write),
            None => write(&*self.system),
        }
    }

    fn start(&mut self, _quietly: bool, _job: &Job<'_>) -> Result<()> {
        self.sign_ins = SignIns::from(self.current()?, Step::WaitingForSignOut);
        super::open(&*self.system, STORE_APP)?;
        // The Store is what the user has asked for. `finish` tries this once more.
        let _ = self.reopen_xbox();
        Ok(())
    }

    fn new_sign_in(&mut self, job: &Job<'_>) -> Result<Option<Known>> {
        let id = self.current()?;
        if !self.sign_ins.look(id.as_deref(), job) {
            return Ok(None);
        }
        id.map(|id| self.known(id)).transpose()
    }

    fn confirm(&mut self, target: &Account, _job: &Job<'_>) -> Result<Confirmation> {
        let end = self.system.now() + KEEPS_WITHIN;
        let mut kept_since = None;
        loop {
            let now = self.system.now();
            if self.current()?.as_ref() == Some(&target.id) && self.is_open()? {
                if now - *kept_since.get_or_insert(now) >= STAYS_FOR {
                    return Ok(Confirmation::Confirmed);
                }
            } else {
                kept_since = None;
            }
            if now >= end {
                return Ok(Confirmation::NotConfirmed);
            }
            self.system.sleep(PAUSE);
        }
    }

    fn finish(&mut self, settled: bool) -> Result<()> {
        let protected = if settled {
            self.protect_after_interruption()
        } else {
            self.keep_values()
        };
        // An ended copy of the app has stopped the service only if there is a profile.
        if self.used_service || self.xbox_profile(None)?.is_some() {
            gaming_services::start_at_the_end(&*self.system)?;
            self.used_service = false;
        }
        self.reopen_xbox()?;
        // Only a problem keeps the note, and the note is all that still knows the profile.
        protected.map_err(|_| Problem::PreviousNotPutBack.into())
    }

    /// An open Xbox app counts too, because the way back closes it.
    fn used_since(&self, note: &Note) -> Result<bool> {
        if self.is_open()? || super::is_open(&*self.system, XBOX_APP)? {
            return Ok(true);
        }
        let old = note.before.get(ACCOUNT).cloned().flatten();
        let new = note.target.as_ref().map(|target| target.id.clone());
        let now = self.current()?;
        Ok(now != old && now != new)
    }

    fn forget(&mut self, _account: &Account) -> Result<Forgotten> {
        Ok(Forgotten::Gone)
    }
}
