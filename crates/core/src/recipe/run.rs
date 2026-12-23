//! Closes and starts a launcher the way its recipe says, together with its Windows service.

use std::path::Path;
use std::time::Duration;

use super::Installed;
use super::catalog::{Closing, Recipe, split_args};
use super::install::package;
use crate::error::{Error, Problem, Result};
use crate::os::{
    Close, CloseMethod, Hive, Key, Owner, Program, ServiceState, Start, System, Value, running,
    wait_until,
};
use crate::paths;

const SERVICE_STOPS_IN: Duration = Duration::from_secs(20);
const PROGRAM_APPEARS_IN: Duration = Duration::from_secs(15);

/// Below this key, Windows has one key for each service.
const SERVICES: &str = r"SYSTEM\CurrentControlSet\Services";

/// The file names of a launcher's programs. The recipe of Battle.net leaves out `.exe`.
pub fn program_names(recipe: &Recipe) -> Vec<String> {
    let names = recipe.exes_to_end.iter().map(|name| name.trim());
    names
        .filter(|name| !name.is_empty())
        .map(|name| {
            let (_, name) = paths::split(name);
            if name.to_lowercase().ends_with(".exe") {
                name.to_owned()
            } else {
                format!("{name}.exe")
            }
        })
        .collect()
}

impl Installed<'_> {
    pub fn program_names(&self) -> Vec<String> {
        program_names(self.recipe)
    }

    /// The running programs of the launcher, for all Windows users and with its services.
    pub fn programs(&self) -> Result<Vec<Program>> {
        running(self.system, &self.program_names(), Path::new(self.folder))
    }

    pub fn runs_for(&self, owner: Owner) -> Result<bool> {
        Ok(self.programs()?.iter().any(|p| p.owner == owner))
    }

    /// Ends the launcher's programs. Its service has to end by itself then, because only an
    /// administrator can stop it.
    pub fn close(&self, program: &Path) -> Result<()> {
        let method = match self.recipe.closing() {
            Closing::TaskKill => CloseMethod::End,
            Closing::Electron => CloseMethod::AltF4 {
                open: self.start_command(program),
            },
            Closing::Combined | Closing::Close => {
                let args = split_args(&self.recipe.extras.quit_args);
                CloseMethod::Ask {
                    quit: (!args.is_empty()).then(|| Start {
                        program: program.to_owned(),
                        args,
                        hidden: true,
                    }),
                }
            }
        };
        self.system.close(&Close {
            names: self.program_names(),
            folder: self.folder.into(),
            method,
        })?;
        // `stop_services` ends it later, when the note of the job is on the disk.
        if self.system.is_elevated() || self.waits_for_services()? {
            Ok(())
        } else {
            Err(Problem::NeedsAdministrator.into())
        }
    }

    fn waits_for_services(&self) -> Result<bool> {
        wait_until(self.system, SERVICE_STOPS_IN, || {
            Ok(!self.runs_for(Owner::System)?)
        })
    }

    /// Stops the services of the launcher that still run, and adds their names to `stopped`.
    pub fn stop_services(&self, stopped: &mut Vec<String>) -> Result<()> {
        for program in self.programs()? {
            if program.owner != Owner::System {
                continue;
            }
            let Some(service) = service_of(self.system, &program.name)? else {
                continue;
            };
            if self.system.service(&service)? == ServiceState::Running {
                if !stopped.contains(&service) {
                    stopped.push(service.clone());
                }
                self.system.stop_service(&service)?;
            }
        }
        if self.waits_for_services()? {
            Ok(())
        } else {
            Err(Error::unexpected("the service of the launcher runs on"))
        }
    }

    /// Opens the launcher, and waits until one of its programs runs.
    pub fn start(&self, program: &Path) -> Result<()> {
        if !self.runs_for(Owner::User)? {
            self.apply_overrides()?;
        }
        match package(self.recipe) {
            Some(family) => self.system.open_package(family)?,
            None => self.system.start(&self.start_command(program))?,
        }
        let appears = || Ok(self.runs_for(Owner::User)? || self.runs_itself(program)?);
        if wait_until(self.system, PROGRAM_APPEARS_IN, appears)? {
            Ok(())
        } else {
            Err(Problem::DidNotStart.into())
        }
    }

    /// Some recipes do not name the program that they start, such as the one of Magic Arena.
    fn runs_itself(&self, program: &Path) -> Result<bool> {
        let name = program.file_name().unwrap_or_default().to_string_lossy();
        let mut same_name = self.system.programs()?;
        same_name.retain(|p| p.owner == Owner::User && p.name.eq_ignore_ascii_case(&name));
        let mut files = same_name.iter().map(|p| self.system.program_file(p.id));
        Ok(files.any(|file| file.as_deref() == Some(program)))
    }

    /// Apps of the Microsoft Store are opened by Windows' own `explorer.exe`.
    fn start_command(&self, program: &Path) -> Start {
        let program = match package(self.recipe) {
            Some(_) => self.recipe.usual_program(self.system).map(Into::into),
            None => None,
        }
        .unwrap_or_else(|| program.to_owned());
        Start {
            program,
            args: split_args(&self.recipe.exe_extra_args),
            hidden: false,
        }
    }
}

/// Starts these services again, and takes the ones that run from the list.
pub fn start_services(system: &dyn System, stopped: &mut Vec<String>) -> Result<()> {
    while let Some(service) = stopped.last() {
        let state = |wanted| Ok(system.service(service)? == wanted);
        if state(ServiceState::Stopped)? {
            system.start_service(service)?;
        }
        if !wait_until(system, SERVICE_STOPS_IN, || state(ServiceState::Running))? {
            return Err(Problem::ServiceDidNotStart.into());
        }
        stopped.pop();
    }
    Ok(())
}

/// The name of the Windows service that runs this program, such as `OVRService` for
/// `OVRServiceLauncher.exe`.
fn service_of(system: &dyn System, program: &str) -> Result<Option<String>> {
    let services = system.keys_below(&Key::new(Hive::LocalMachine, SERVICES))?;
    for service in services {
        let key = Key::new(Hive::LocalMachine, format!(r"{SERVICES}\{service}"));
        // Some keys are closed to normal users.
        let Ok(Some(Value::Text(command) | Value::ExpandText(command))) =
            system.value(&key, "ImagePath")
        else {
            continue;
        };
        if starts_program(&command, program) {
            return Ok(Some(service));
        }
    }
    Ok(None)
}

/// Whether a command line such as `"C:\Games\service.exe" -run` starts this program.
fn starts_program(command: &str, program: &str) -> bool {
    let command = command.to_lowercase();
    let program = format!("\\{}", program.to_lowercase());
    command.match_indices(&program).any(|(at, _)| {
        let behind = &command[at + program.len()..];
        behind.is_empty() || behind.starts_with(['"', ' '])
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::fake::{Call, Fake, Running};
    use crate::os::{Clock, Registry, Services};
    use crate::recipe::catalog::CATALOG;

    const PROGRAM: &str = "/pc/launcher/launcher.exe";

    fn installed<'a>(recipe: &'a Recipe, system: &'a Fake) -> Installed<'a> {
        Installed {
            key: "Example",
            recipe,
            folder: "/pc/launcher",
            system,
        }
    }

    fn with_service() -> (Fake, Recipe) {
        let fake = Fake::new("/pc");
        for (name, command) in [
            ("Other", r#""C:\Other\not service.exe""#),
            ("Made Up", r#""C:\Made Up\Service.exe" -run"#),
        ] {
            let key = Key::new(Hive::LocalMachine, format!(r"{SERVICES}\{name}"));
            let command = Value::ExpandText(command.into());
            fake.set_value(&key, "ImagePath", &command).unwrap();
        }
        fake.set_service("Made Up", ServiceState::Running);
        fake.run(Running {
            owner: Owner::System,
            ..Running::new("/pc/launcher/service.exe")
        });
        let recipe = Recipe {
            exes_to_end: vec!["launcher.exe".into(), "service.exe".into()],
            ..Recipe::default()
        };
        (fake, recipe)
    }

    #[test]
    fn every_recipe_names_programs() {
        let fake = Fake::new("/pc");
        for key in CATALOG.names() {
            let recipe = CATALOG.recipe(key).unwrap();
            let names = installed(recipe, &fake).program_names();
            assert!(!names.is_empty(), "{key}");
            for name in names {
                assert!(
                    name.ends_with(".exe") && !name.ends_with(".exe.exe"),
                    "{key}"
                );
            }
        }
        let battle_net = CATALOG.recipe("BattleNet").unwrap();
        assert_eq!(
            installed(battle_net, &fake).program_names(),
            ["Battle.net.exe"]
        );
    }

    #[test]
    fn a_service_that_ends_by_itself_needs_no_administrator() {
        let (fake, recipe) = with_service();
        fake.after(Duration::from_secs(19), |fake| fake.end("service.exe"));
        installed(&recipe, &fake).close(Path::new(PROGRAM)).unwrap();
    }

    #[test]
    fn a_service_that_runs_on_is_stopped_only_by_an_administrator() {
        let (fake, recipe) = with_service();
        let launcher = installed(&recipe, &fake);
        let started = fake.now();
        assert!(matches!(
            launcher.close(Path::new(PROGRAM)),
            Err(Error::Problem(Problem::NeedsAdministrator))
        ));
        assert_eq!(fake.now() - started, SERVICE_STOPS_IN);

        fake.set_rights(true, true);
        launcher.close(Path::new(PROGRAM)).unwrap();
        assert_eq!(fake.service("Made Up").unwrap(), ServiceState::Running);

        fake.before(Call::StopService, |fake| {
            fake.after(Duration::from_secs(3), |fake| fake.end("service.exe"));
            Ok(())
        });
        let mut stopped = Vec::new();
        launcher.stop_services(&mut stopped).unwrap();
        launcher.stop_services(&mut stopped).unwrap();
        assert_eq!(stopped, ["Made Up"]);
        assert_eq!(fake.service("Made Up").unwrap(), ServiceState::Stopped);

        start_services(&fake, &mut stopped).unwrap();
        assert!(stopped.is_empty());
        assert_eq!(fake.service("Made Up").unwrap(), ServiceState::Running);
    }

    #[test]
    fn a_service_that_could_not_be_started_is_tried_again() {
        let (fake, _) = with_service();
        fake.set_service("Made Up", ServiceState::Stopped);
        fake.fail(Call::StartService, 1, 5);
        let mut stopped = vec!["Made Up".into()];
        start_services(&fake, &mut stopped).unwrap_err();
        assert_eq!(stopped, ["Made Up"]);
        start_services(&fake, &mut stopped).unwrap();
        assert_eq!(fake.service("Made Up").unwrap(), ServiceState::Running);
    }

    #[test]
    fn a_launcher_that_does_not_appear_did_not_start() {
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("starter.exe");
        std::fs::write(&program, "").unwrap();
        let fake = Fake::new(folder.path());
        let recipe = Recipe {
            exes_to_end: vec!["launcher.exe".into()],
            ..Recipe::default()
        };
        // The recipe does not name this program, but it runs.
        let launcher = installed(&recipe, &fake);
        launcher.start(&program).unwrap();

        fake.on_start("starter.exe", |fake| {
            fake.end("starter.exe");
            Ok(())
        });
        fake.end("starter.exe");
        assert!(matches!(
            launcher.start(&program),
            Err(Error::Problem(Problem::DidNotStart))
        ));
    }

    #[test]
    fn a_service_is_found_by_its_program() {
        for (command, found) in [
            (r"C:\Made Up\service.exe", true),
            (r"C:\Made Up\Service.exe -run", true),
            (r#""C:\Made Up\service.exe""#, true),
            (r"C:\service.exe\other.exe", false),
            (r"C:\Made Up\my service.exe", false),
            (r"C:\Made Up\service.exe.old", false),
        ] {
            assert_eq!(starts_program(command, "service.exe"), found, "{command}");
        }
    }
}
