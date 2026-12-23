//! The 27 launchers from TcNo. A recipe says where each one keeps its login.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use crate::accounts::Account;
use crate::error::{Cause, Error, Problem, Result};
use crate::games::{self, Closes, ask_before_closing};
use crate::journal::{Before, Note};
use crate::launcher::{
    Confirmation, Forgotten, Found, Job, KEYS, Known, Launcher, Picture, Saving, SignedIn,
};
use crate::os::{Folder, Owner, System, wait_until};
use crate::paths::{self, Context};
use crate::picture::Pictures;
use crate::vault::{Vault, WorkFolder};
use crate::{fsutil, safe_delete};
use catalog::{CATALOG, Closing, Recipe};
use clear::delete_switch_files;
use install::Search;
use registry_dump::Entry;
use restore::read_dump;
use save::{Place, saved_values};
use unique_id::sha1_hex;
use variables::Reader;

pub mod catalog;
pub mod clear;
pub mod epic;
pub mod install;
pub mod launcher_data;
pub mod leveldb;
pub mod overrides;
pub mod pictures;
pub mod registry_dump;
pub mod restore;
pub mod riot;
pub mod run;
pub mod save;
pub mod select;
pub mod session_paths;
pub mod sqlite;
pub mod transforms;
pub mod unique_id;
pub mod variables;

/// A launcher as it is installed on this PC.
#[derive(Clone, Copy)]
pub struct Installed<'a> {
    /// The name of the recipe in `Platforms.json`.
    pub key: &'a str,
    pub recipe: &'a Recipe,
    pub folder: &'a str,
    pub system: &'a dyn System,
}

impl Installed<'_> {
    pub fn context(&self) -> Context<'_> {
        Context {
            launcher_folder: self.folder,
            ..Context::default()
        }
    }

    /// Fills in the placeholders of a path. Empty if this system has no such folder.
    pub fn expand(&self, path: &str) -> String {
        paths::expand_with(path, self.system, &self.context()).unwrap_or_default()
    }

    /// Reads the values that the recipe names, from the launcher's own files or from the folder
    /// `saved` of an account.
    pub fn reader<'a>(&'a self, saved: Option<&'a str>) -> Reader<'a> {
        Reader {
            recipe: self.recipe,
            folders: self.system,
            context: self.context(),
            saved,
        }
    }

    /// Where a saved login has its copy of a file that the recipe names.
    fn saved_place(&self, live: &str, login: &str) -> Option<String> {
        self.reader(None).saved_place(&self.expand(live), login)
    }

    /// Whether all Windows users of this PC share a part of the login.
    fn shares_files(&self) -> bool {
        let home = self.system.folder(Folder::Home).unwrap_or_default();
        let is_own = safe_delete::is_in(self.folder, &home.to_string_lossy());
        let mut files = self.recipe.login_files.keys();
        files.any(|raw| {
            raw.contains("%ProgramData%") || raw.contains("%Platform_Folder%") && !is_own
        })
    }

    fn signed_in(&self) -> Result<SignedIn> {
        let id = if self.has_session() {
            match self.session()?.signed_in() {
                Ok(None) => return Ok(SignedIn::Nobody),
                Err(error) if error.cause() == Some(Cause::NotFound) => {
                    return Ok(SignedIn::Nobody);
                }
                Ok(Some(login)) => Ok(login.id),
                Err(error) => Err(error),
            }
        } else if !self.has_login()? {
            return Ok(SignedIn::Nobody);
        } else {
            self.unique_id()
        };
        let is_missing = match &id {
            Ok(id) => id.is_empty(),
            Err(error) => error.cause() == Some(Cause::NotFound),
        };
        match id {
            _ if is_missing && self.makes_own_id() => Ok(SignedIn::New),
            Ok(id) if !is_missing => Ok(SignedIn::Account(Known {
                id,
                ..Known::default()
            })),
            // This can go away, so it says nothing about the login.
            Err(error) if matches!(error.cause(), Some(Cause::Locked | Cause::AccessDenied)) => {
                Err(error)
            }
            _ => Ok(SignedIn::Unreadable),
        }
    }

    /// The ID for the account that is saved now. If the app makes the IDs, a login without one gets
    /// that of the account that the user was asked for, or a new one.
    fn id_to_save(&self, into: &Account) -> Result<String> {
        match self.unique_id() {
            Ok(id) if !id.is_empty() => Ok(id),
            Err(error) if error.cause() != Some(Cause::NotFound) => Err(error),
            _ if self.makes_own_id() => {
                self.give_id(Some(into.id.as_str()).filter(|id| !id.is_empty()))
            }
            Ok(_) => Err(Error::unexpected("the account has no ID")),
            Err(error) => Err(error),
        }
    }

    fn registry_places(&self) -> Result<Vec<&str>> {
        let places = self
            .parts()?
            .into_iter()
            .filter_map(|part| match part.place {
                Place::Registry(place) => Some(place),
                _ => None,
            });
        Ok(places.collect())
    }
}

/// One of the 27 launchers, as `switch.rs` uses it.
pub struct RecipeLauncher {
    key: &'static str,
    recipe: &'static Recipe,
    system: Arc<dyn System>,
    vault: Vault,
    search: Arc<Search>,
    pictures: Pictures,
    /// The services that `write` has stopped.
    ///
    /// If the app is ended before `finish`, nobody knows them any more. The launcher starts its
    /// service itself, or Windows does at its next start.
    stopped: Vec<String>,
    /// The ID of an account and the number of its picture, from the Riot Client before it was
    /// closed.
    riot_icon: Option<(String, String)>,
}

/// Where the launcher is on this PC.
struct Here {
    program: PathBuf,
    folder: String,
}

impl RecipeLauncher {
    pub fn new(
        key: &str,
        system: Arc<dyn System>,
        vault: Vault,
        search: Arc<Search>,
        pictures: Pictures,
    ) -> Result<Self> {
        let recipe = CATALOG.recipe(key)?;
        let key = KEYS.into_iter().find(|known| *known == key);
        Ok(Self {
            key: key.ok_or_else(|| Error::unexpected("not a launcher"))?,
            recipe,
            system,
            vault,
            search,
            pictures,
            stopped: Vec::new(),
            riot_icon: None,
        })
    }

    fn here(&self) -> Result<Here> {
        let found = self.find().ok_or(Problem::LauncherNotFound)?;
        Ok(Here {
            program: found.program,
            folder: found.folder.to_string_lossy().into_owned(),
        })
    }

    fn at<'a>(&'a self, here: &'a Here) -> Installed<'a> {
        Installed {
            key: self.key,
            recipe: self.recipe,
            folder: &here.folder,
            system: &*self.system,
        }
    }

    /// Discord and Spotify are closed with keys that a game of any other launcher could notice.
    fn ask_before_closing(&self, installed: &Installed, job: &Job<'_>) -> Result<()> {
        let names = installed.program_names();
        let kind = kind_of(self.recipe);
        let mut others = Vec::new();
        if kind == games::Kind::WithKeys {
            others = on_this_pc(&*self.system, &self.search);
            others.retain(|other| other.key != self.key);
        }
        let others: Vec<_> = others.iter().map(OnThisPc::closes).collect();
        let launcher = Closes {
            kind,
            names: &names,
            folder: Path::new(installed.folder),
        };
        ask_before_closing(&*self.system, launcher, &others, job.answers)
    }

    /// The copy of the current login and its encrypted version have to fit at the same time.
    fn check_space(&self, installed: &Installed) -> Result<()> {
        let files = installed.live_files()?;
        let sizes = files.iter().filter_map(|file| file.metadata().ok());
        let needed = 2 * sizes.map(|file| file.len()).sum::<u64>();
        let folder = self.system.folder(Folder::Local).unwrap_or_default();
        if self.system.free_space(&folder)? >= needed {
            return Ok(());
        }
        let drive = folder.to_string_lossy();
        let drive = drive.split_once(':').map_or("", |(drive, _)| drive);
        Err(Problem::DiskFull {
            drive: drive.to_uppercase(),
            needed,
        }
        .into())
    }

    fn check_saved(&self, installed: &Installed, target: &Account) -> Result<()> {
        let checked = if installed.has_session() {
            let saved = self.vault.open(self.key, &target.file)?;
            let login = installed.session()?.open(saved.path(), &target.id);
            login.map(drop)
        } else {
            let files = self.vault.files(self.key, &target.file)?;
            installed.check_files(&files)
        };
        checked.map_err(|error| match error {
            Error::Unexpected(_) => Problem::LoginUnusable.into(),
            error => error,
        })
    }

    fn write_login(&self, installed: &Installed, target: Option<&Account>) -> Result<()> {
        let saved = target.map(|target| self.vault.open(self.key, &target.file));
        let saved = saved.transpose()?;
        let saved = saved.as_ref().map(WorkFolder::path);
        let switch_files = installed.switch_files()?;
        if installed.has_session() {
            let session = installed.session()?;
            let login = target.zip(saved);
            let login = login.map(|(target, saved)| session.open(saved, &target.id));
            session.switch_to(login.transpose()?.as_ref())?;
        } else {
            if let Some(saved) = saved {
                installed.check_saved(saved)?;
            }
            // They are aside only if the job goes back.
            let goes_back = installed.has_files_aside()?;
            if goes_back {
                installed.take_back()?;
            }
            installed.replace_login(saved)?;
            if target.is_none() && !goes_back {
                installed.set_aside()?;
            }
        }
        delete_switch_files(&switch_files);
        Ok(())
    }

    fn tidy_up(&self, settled: bool) -> Result<()> {
        // A launcher that is gone has nothing to tidy up.
        let Ok(here) = self.here() else {
            return Ok(());
        };
        let installed = self.at(&here);
        installed.remove_unfinished()?;
        if settled {
            discard_aside(&installed)?;
        }
        Ok(())
    }

    /// Whether the registry has a value that neither the earlier account nor the target has.
    fn has_new_value(&self, installed: &Installed, note: &Note) -> Result<bool> {
        let places = installed.registry_places()?;
        let mut now = Vec::new();
        for place in places {
            now.extend(installed.registry_values(place)?);
        }
        now.retain(|(name, entry)| note.before.get(name) != Some(&Some(mark(entry))));
        let Some(target) = note.target.as_ref().filter(|_| !now.is_empty()) else {
            return Ok(!now.is_empty());
        };
        let saved = self.vault.open(self.key, &target.file)?;
        let target = saved_values(&read_dump(saved.path())?)?;
        Ok(now.iter().any(|value| !target.contains(value)))
    }
}

/// Deletes what an earlier job has moved aside.
fn discard_aside(installed: &Installed) -> Result<()> {
    if installed.has_session() {
        installed.session()?.discard_aside()?;
    }
    installed.discard_aside()
}

/// A launcher with a recipe that was found.
struct OnThisPc {
    key: &'static str,
    kind: games::Kind,
    names: Vec<String>,
    found: Found,
}

impl OnThisPc {
    fn closes(&self) -> Closes<'_> {
        Closes {
            kind: self.kind,
            names: &self.names,
            folder: &self.found.folder,
        }
    }
}

fn on_this_pc(system: &dyn System, search: &Search) -> Vec<OnThisPc> {
    let found = search.all(system);
    found
        .map(|(key, recipe, found)| OnThisPc {
            key,
            kind: kind_of(recipe),
            names: run::program_names(recipe),
            found,
        })
        .collect()
}

/// Whether nobody uses the PC, and no game of Steam, of the Xbox app or of one of these launchers
/// runs.
pub fn user_is_away(system: &dyn System, search: &Search) -> Result<bool> {
    // The search takes longer, and most of the time this is the answer.
    if games::user_is_here(system) {
        return Ok(false);
    }
    let launchers = on_this_pc(system, search);
    let launchers: Vec<_> = launchers.iter().map(OnThisPc::closes).collect();
    games::user_is_away(system, &launchers)
}

fn kind_of(recipe: &Recipe) -> games::Kind {
    match recipe.closing() {
        Closing::Electron => games::Kind::WithKeys,
        _ => games::Kind::Other,
    }
}

/// Stands for a registry value in the note of a job. The value itself can be a token, and the note is
/// not encrypted.
fn mark(entry: &Entry) -> String {
    sha1_hex(format!("{} {} {}", entry.kind, entry.is_empty, entry.text).as_bytes())
}

impl Launcher for RecipeLauncher {
    fn key(&self) -> &str {
        self.key
    }

    fn find(&self) -> Option<Found> {
        self.search.find(&*self.system, self.key, self.recipe)
    }

    fn accounts(&self) -> Result<Vec<Known>> {
        Ok(Vec::new())
    }

    fn signed_in(&self) -> Result<SignedIn> {
        self.at(&self.here()?).signed_in()
    }

    fn has_signed_out(&self, saved: &Account) -> Result<bool> {
        let here = self.here()?;
        let installed = self.at(&here);
        if installed.has_session() {
            return Ok(false);
        }
        match self.vault.files(self.key, &saved.file) {
            Ok(older) => Ok(installed.missing_file(&older)?.is_some()),
            // There is none yet, or it is damaged.
            Err(Error::Problem(Problem::LoginUnusable)) => Ok(false),
            Err(error) => Err(error),
        }
    }

    fn is_open(&self) -> Result<bool> {
        self.at(&self.here()?).runs_for(Owner::User)
    }

    fn closes_before_save(&self) -> bool {
        self.recipe.exit_before_save
    }

    fn can_name_half_a_login(&self) -> bool {
        let here = self.here();
        here.is_ok_and(|here| self.at(&here).has_id_in_several_files())
    }

    fn check(&mut self, target: Option<&Account>, job: &Job<'_>) -> Result<()> {
        let here = self.here()?;
        let installed = self.at(&here);
        if installed.shares_files() && installed.runs_for(Owner::OtherUser)? {
            return Err(Problem::OpenForOtherUser.into());
        }
        if let Some(target) = target {
            self.check_saved(&installed, target)?;
        }
        self.check_space(&installed)?;
        // `finish` could not delete it, for example because a virus scanner had it open. `write` would
        // take it for the login from before this job.
        discard_aside(&installed)?;
        // These fail here only if a recipe is wrong.
        installed.switch_files()?;
        installed.add_new_files()?;
        if installed.runs_for(Owner::User)? {
            self.ask_before_closing(&installed, job)?;
        }
        Ok(())
    }

    fn close(&mut self, _job: &Job<'_>) -> Result<()> {
        let here = self.here()?;
        self.riot_icon = self.at(&here).riot_icon();
        self.at(&here).close(&here.program)
    }

    fn save_current(&mut self, into: &Account, saving: Saving, _job: &Job<'_>) -> Result<Known> {
        let here = self.here()?;
        let icon = self.riot_icon.take();
        let installed = self.at(&here);
        let work = self.vault.work_folder()?;
        let id = if installed.has_session() {
            let session = installed.session()?;
            let login = session.signed_in()?;
            let login = login.ok_or_else(|| Error::unexpected("nobody is signed in"))?;
            session.save(work.path(), &login.id)?;
            login.id
        } else {
            let id = installed.id_to_save(into)?;
            installed.copy_login(work.path())?;
            installed.check_saved(work.path())?;
            // The launcher can be open while it is copied after a sign-in.
            if installed.unique_id()? != id {
                return Err(Error::unexpected("the account has changed"));
            }
            id
        };
        if !into.id.is_empty() && into.id != id {
            return Err(Error::unexpected("the login belongs to another account"));
        }
        if saving == Saving::BeforeSwitch && self.has_signed_out(into)? {
            return Err(Error::unexpected("the launcher has just signed out"));
        }
        self.vault.save(self.key, &into.file, work.path())?;
        // After a sign-in the client is still open.
        let icon = icon.or_else(|| installed.riot_icon());
        let icon = icon.filter(|(of, _)| *of == id).map(|(_, icon)| icon);
        let picture = installed.picture(&id, icon.as_deref());
        if let Some(Picture::File(from)) = &picture {
            // The login is saved. Without its picture the account shows a letter.
            let _ = self.pictures.copy(self.key, &into.file, from);
        }
        Ok(Known {
            // A login without a name is a good one too.
            name: installed.account_name().ok().flatten().unwrap_or_default(),
            picture,
            id,
            ..Known::default()
        })
    }

    fn before(&self) -> Result<Before> {
        let here = self.here()?;
        let installed = self.at(&here);
        let mut before = Before::new();
        for place in installed.registry_places()? {
            let values = installed.registry_values(place)?.into_iter();
            before.extend(values.map(|(name, entry)| (name, Some(mark(&entry)))));
        }
        Ok(before)
    }

    fn write(&mut self, target: Option<&Account>, _job: &Job<'_>) -> Result<()> {
        let here = self.here()?;
        let mut stopped = std::mem::take(&mut self.stopped);
        let installed = self.at(&here);
        let result = installed
            .stop_services(&mut stopped)
            .and_then(|()| self.write_login(&installed, target));
        self.stopped = stopped;
        result
    }

    fn start(&mut self, _quietly: bool, _job: &Job<'_>) -> Result<()> {
        // `finish` tries it again, and reports it.
        let _ = run::start_services(&*self.system, &mut self.stopped);
        let here = self.here()?;
        self.at(&here).start(&here.program)
    }

    fn new_sign_in(&mut self, _job: &Job<'_>) -> Result<Option<Known>> {
        Ok(None)
    }

    fn confirm(&mut self, target: &Account, _job: &Job<'_>) -> Result<Confirmation> {
        const FIRST_LOOK: Duration = Duration::from_secs(5);
        const AT_MOST: Duration = Duration::from_secs(15);
        let here = self.here()?;
        let installed = self.at(&here);
        self.system.sleep(FIRST_LOOK);
        let names_target = || {
            let now = installed.signed_in();
            Ok(matches!(now, Ok(SignedIn::Account(known)) if known.id == target.id))
        };
        let confirmed = wait_until(&*self.system, AT_MOST - FIRST_LOOK, names_target)?;
        Ok(if confirmed {
            Confirmation::Confirmed
        } else {
            Confirmation::NotConfirmed
        })
    }

    fn finish(&mut self, settled: bool) -> Result<()> {
        let tidied = self.tidy_up(settled);
        // More important than a file that is left.
        run::start_services(&*self.system, &mut self.stopped)?;
        tidied
    }

    fn used_since(&self, note: &Note) -> Result<bool> {
        let here = self.here()?;
        let installed = self.at(&here);
        if installed.runs_for(Owner::User)? {
            return Ok(true);
        }
        let started = SystemTime::from(note.started);
        for file in installed.live_files()? {
            if fsutil::changed(&file)? > started {
                return Ok(true);
            }
        }
        self.has_new_value(&installed, note)
    }

    fn forget(&mut self, account: &Account) -> Result<Forgotten> {
        self.vault.remove(self.key, &account.file)?;
        Ok(Forgotten::Gone)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::os::{
        Screen,
        fake::{Fake, Running},
    };

    #[test]
    fn nobody_is_away_while_a_game_of_a_launcher_runs() {
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("EpicGamesLauncher.exe");
        std::fs::write(&program, "").unwrap();
        let search = Search::new([("Epic Games".into(), program.clone())].into());
        let system = Fake::new("/pc");
        let away = |search: &Search| user_is_away(&system, search).unwrap();
        system.set_screen(Screen::Normal, Duration::ZERO);
        assert!(!away(&search));
        system.set_screen(Screen::Locked, Duration::ZERO);
        let launcher = system.run(Running::new(&program));
        assert!(away(&search));
        system.run(Running {
            parent: launcher,
            window: Some("Game".into()),
            ..Running::new("/games/game.exe")
        });
        assert!(!away(&search));
        assert!(away(&Search::new([].into())));
    }

    /// Then `write` can keep a half login from having a name.
    #[test]
    fn the_id_of_every_account_is_a_part_of_its_login() {
        let system = Fake::new("/pc");
        for key in CATALOG.names().into_iter().filter(|key| *key != "Steam") {
            let installed = Installed {
                key,
                recipe: CATALOG.recipe(key).unwrap(),
                folder: "/pc/Launcher",
                system: &system,
            };
            let parts = installed.parts().unwrap();
            let is_part = |path: &str| {
                let saved = installed.reader(None).saved_place(path, "saved");
                // Riot's ID is in one of several files, so its place is a pattern.
                let has_id = |part: &save::Part| match &part.place {
                    Place::Json { file, .. } => file == path,
                    Place::Files(file) => installed.names_account(Path::new(file)),
                    Place::Registry(_) => false,
                };
                saved.is_some() || parts.iter().any(has_id)
            };
            let is_in_login = match (installed.id_value(), installed.id_folder()) {
                (Some(id), _) => {
                    let places = installed.registry_places().unwrap();
                    let mut places = places.into_iter().filter_map(select::registry_path);
                    places.any(|place| place == id)
                }
                (None, Some(folder)) => is_part(&folder.to_string_lossy()),
                (None, None) => is_part(&installed.id_file().unwrap()),
            };
            assert!(is_in_login, "{key}");
        }
    }

    /// `id_folder` fills in only the folders of the system.
    #[test]
    fn no_database_with_an_id_has_a_variable_in_its_path() {
        for key in CATALOG.names() {
            let place = CATALOG.recipe(key).unwrap().unique_id_file.trim();
            if leveldb::is_reference(place) {
                let folder = leveldb::Reference::parse(place).unwrap().folder;
                assert!(folder.starts_with(r"%AppData%\"), "{key}");
                assert_eq!(folder.matches('%').count(), 2, "{key}");
            }
        }
    }
}
