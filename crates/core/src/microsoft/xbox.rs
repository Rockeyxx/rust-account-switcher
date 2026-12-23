//! The Xbox app. Two registry values name its profile, and the service `GamingServices` reads them
//! when it starts. Windows then signs in by itself.

use std::sync::Arc;
use std::time::Duration;

use time::OffsetDateTime;

use super::accounts::{self, address, text, xbox_live};
use super::{PAUSE, STAYS_FOR, SignIns, XBOX_APP, gaming_services};
use crate::accounts::Account;
use crate::error::{Error, Problem, Result};
use crate::games;
use crate::journal::{Before, Note};
use crate::launcher::{
    Confirmation, Forgotten, Found, Job, Known, Launcher, Saving, SignedIn, Step,
};
use crate::os::{Hive, Key, Registry, System, Value};

const KEY: &str = "Xbox";
const XUID: &str = "Xuid";
const ACCOUNT: &str = "AccountIdV1";
const SHOWS_WITHIN: Duration = Duration::from_secs(30);
/// How long a new account waits for its gamertag, which follows a moment after the ID. The label and
/// the result on the display then have the right name from the start. The account does not need it: if
/// it comes later, every look at the signed-in account shows it, and the next switch saves it.
const NAMED_WITHIN: Duration = Duration::from_secs(5);
/// On the test PC, the Xbox app needed 3.1 seconds to sign in, or to ask for a sign-in.
const REFUSES_WITHIN: Duration = Duration::from_secs(5);

fn gaming_services_auth() -> Key {
    Key::new(Hive::CurrentUser, r"Software\Microsoft\GamingServicesAuth")
}

/// The two values that name the Xbox profile in use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Profile {
    xuid: u64,
    /// The ID of the Microsoft account.
    account: String,
}

impl Profile {
    /// Nothing if nobody is signed in, or if one of the two values is missing.
    pub(super) fn read(registry: &(impl Registry + ?Sized)) -> Result<Option<Self>> {
        let key = gaming_services_auth();
        let xuid = match registry.value(&key, XUID)? {
            Some(Value::Qword(xuid)) if xuid != 0 => xuid,
            _ => return Ok(None),
        };
        let account = text(registry, &key, ACCOUNT)?;
        Ok(account.map(|account| Self { xuid, account }))
    }

    /// `Xuid` comes last, because it names the account.
    pub(super) fn write(&self, registry: &(impl Registry + ?Sized)) -> Result<()> {
        let key = gaming_services_auth();
        registry.set_value(&key, ACCOUNT, &Value::Text(self.account.clone()))?;
        registry.set_value(&key, XUID, &Value::Qword(self.xuid))
    }

    fn of(account: &Account) -> Option<Self> {
        let xuid = account.id.parse().ok().filter(|xuid| *xuid != 0)?;
        (!account.puid.is_empty()).then(|| Self {
            xuid,
            account: account.puid.to_uppercase(),
        })
    }

    pub(super) fn note(profile: Option<&Self>) -> Before {
        let xuid = profile.map(|profile| profile.xuid.to_string());
        let account = profile.map(|profile| profile.account.clone());
        [(XUID.into(), xuid), (ACCOUNT.into(), account)].into()
    }

    pub(super) fn noted(before: &Before) -> Option<Self> {
        let value = |name| before.get(name)?.as_ref();
        Some(Self {
            xuid: value(XUID)?.parse().ok()?,
            account: value(ACCOUNT)?.clone(),
        })
    }
}

pub struct Xbox {
    system: Arc<dyn System>,
    sign_ins: SignIns,
    /// When a new account was first seen without its name.
    without_name_since: Option<OffsetDateTime>,
    /// `XboxLive` has named the target before the start. It goes on naming an account after a
    /// sign-out, so it does not show then that the Xbox app has accepted the login.
    showed_it_before: bool,
}

impl Xbox {
    pub fn new(system: Arc<dyn System>) -> Self {
        Self {
            system,
            sign_ins: SignIns::from(None, Step::WaitingForSignIn),
            without_name_since: None,
            showed_it_before: false,
        }
    }

    fn current(&self) -> Result<Option<Known>> {
        let system = &*self.system;
        let Some(profile) = Profile::read(system)? else {
            return Ok(None);
        };
        let id = profile.xuid.to_string();
        let mut known = Known {
            id,
            puid: profile.account.to_uppercase(),
            ..Known::default()
        };
        // Right after a change, Windows still says here who was signed in before.
        if self.shown()?.as_ref() == Some(&known.id) {
            let read = |name| text(system, &xbox_live(), name);
            let tag = read("Gamertag")?.or(read("UniqueModernGamertag")?);
            known.name = tag.unwrap_or_default();
            known.login = read("UserName")?.unwrap_or_default();
        }
        if known.login.is_empty() {
            known.login = address(system, &known.puid)?.unwrap_or_default();
        }
        Ok(Some(known))
    }

    /// The Xuid of the profile that the Xbox app has loaded.
    fn shown(&self) -> Result<Option<String>> {
        text(&*self.system, &xbox_live(), XUID)
    }
}

impl Launcher for Xbox {
    fn key(&self) -> &str {
        KEY
    }

    fn find(&self) -> Option<Found> {
        super::find(&*self.system, XBOX_APP)
    }

    /// Windows knows the Xuid only of an account that has used the Xbox app, and `signed_in` names
    /// that one.
    fn accounts(&self) -> Result<Vec<Known>> {
        Ok(Vec::new())
    }

    fn signed_in(&self) -> Result<SignedIn> {
        Ok(self.current()?.map_or(SignedIn::Nobody, SignedIn::Account))
    }

    fn is_open(&self) -> Result<bool> {
        super::is_open(&*self.system, XBOX_APP)
    }

    fn stays_if_signed_in(&self) -> bool {
        true
    }

    fn check(&mut self, target: Option<&Account>, job: &Job<'_>) -> Result<()> {
        let system = &*self.system;
        games::refuse_while_xbox_game_runs(system)?;
        if let Some(target) = target {
            let known = accounts::known(system)?;
            let is_known = |profile: &Profile| known.iter().any(|k| k.id == profile.account);
            if !Profile::of(target).as_ref().is_some_and(is_known) {
                return Err(Problem::AccountUnknownToWindows.into());
            }
        }
        super::check_programs(system, &[XBOX_APP], job.answers)
    }

    fn close(&mut self, _job: &Job<'_>) -> Result<()> {
        super::close(&*self.system, &[XBOX_APP])
    }

    fn save_current(&mut self, _into: &Account, _saving: Saving, _job: &Job<'_>) -> Result<Known> {
        let known = self.current()?;
        known.ok_or_else(|| Error::unexpected("nobody is signed in"))
    }

    fn before(&self) -> Result<Before> {
        Ok(Profile::note(Profile::read(&*self.system)?.as_ref()))
    }

    fn write(&mut self, target: Option<&Account>, _job: &Job<'_>) -> Result<()> {
        let profile = target
            .map(|target| {
                Profile::of(target).ok_or_else(|| Error::unexpected("no profile to write"))
            })
            .transpose()?;
        let system = &*self.system;
        gaming_services::stopped_during(system, || {
            super::while_closed(system, XBOX_APP, || {
                system.delete_value(&gaming_services_auth(), XUID)?;
                match &profile {
                    Some(profile) => profile.write(system),
                    // Without both values, the Xbox app asks for a sign-in.
                    None => system.delete_value(&gaming_services_auth(), ACCOUNT),
                }
            })
        })
    }

    fn start(&mut self, _quietly: bool, _job: &Job<'_>) -> Result<()> {
        let id = self.current()?.map(|known| known.id);
        self.showed_it_before = id.is_some() && self.shown()? == id;
        self.sign_ins = SignIns::from(id, Step::WaitingForSignIn);
        self.without_name_since = None;
        super::open(&*self.system, XBOX_APP)
    }

    fn new_sign_in(&mut self, job: &Job<'_>) -> Result<Option<Known>> {
        let known = self.current()?;
        let id = known.as_ref().map(|known| &*known.id);
        if !self.sign_ins.look(id, job) {
            self.without_name_since = None;
            return Ok(None);
        }
        let now = self.system.now();
        let since = *self.without_name_since.get_or_insert(now);
        let known = known.filter(|known| !known.name.is_empty() || now - since >= NAMED_WITHIN);
        if known.is_none() {
            self.sign_ins.show(Step::FinishingSignIn, job);
        }
        Ok(known)
    }

    fn confirm(&mut self, target: &Account, _job: &Job<'_>) -> Result<Confirmation> {
        let end = self.system.now() + SHOWS_WITHIN;
        let believed_from = match self.showed_it_before {
            true => self.system.now() + REFUSES_WITHIN,
            false => self.system.now(),
        };
        let mut signed_out_since = None;
        loop {
            let now = self.system.now();
            let id = self.current()?.map(|known| known.id);
            // The next sign-in counts even if it is the same account.
            self.sign_ins.is_new(id.as_deref());
            match &id {
                // The app signs itself out if Windows refuses the login.
                None if now - *signed_out_since.get_or_insert(now) >= STAYS_FOR => {
                    return Ok(Confirmation::Refused);
                }
                None => {}
                Some(id) => {
                    signed_out_since = None;
                    let shows = *id == target.id && self.shown()?.as_ref() == Some(id);
                    if shows && now >= believed_from && self.is_open()? {
                        return Ok(Confirmation::Confirmed);
                    }
                }
            }
            if now >= end {
                return Ok(Confirmation::NotConfirmed);
            }
            self.system.sleep(PAUSE);
        }
    }

    fn finish(&mut self, _settled: bool) -> Result<()> {
        if self.find().is_none() {
            return Ok(());
        }
        let system = &*self.system;
        gaming_services::start_at_the_end(system)?;
        // Half of a profile can be left if nobody was signed in before the job. An open Xbox app
        // or one of its helpers could be writing both values right now.
        let is_closed = super::programs(system, &[XBOX_APP])?.is_empty();
        if is_closed && system.value(&gaming_services_auth(), XUID)?.is_none() {
            system.delete_value(&gaming_services_auth(), ACCOUNT)?;
        }
        Ok(())
    }

    fn used_since(&self, note: &Note) -> Result<bool> {
        if self.is_open()? {
            return Ok(true);
        }
        let old = Profile::noted(&note.before);
        let new = note.target.as_ref().and_then(Profile::of);
        let known: Vec<_> = [old, new].into_iter().flatten().collect();
        let account = text(&*self.system, &gaming_services_auth(), ACCOUNT)?;
        Ok(match (Profile::read(&*self.system)?, account) {
            (Some(now), _) => !known.iter().any(|profile| profile.is(&now)),
            // `write` can have stopped between the two values.
            (None, Some(account)) => !known
                .iter()
                .any(|p| p.account.eq_ignore_ascii_case(&account)),
            // The job has signed out itself if it has no target. Otherwise the user has, or nobody was
            // signed in before the job either.
            (None, None) => note.target.is_some() && Profile::noted(&note.before).is_some(),
        })
    }

    fn forget(&mut self, _account: &Account) -> Result<Forgotten> {
        Ok(Forgotten::Gone)
    }
}

impl Profile {
    fn is(&self, other: &Self) -> bool {
        self.xuid == other.xuid && self.account.eq_ignore_ascii_case(&other.account)
    }
}
