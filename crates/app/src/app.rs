//! What a start of the app leads to, before a window opens.

use std::{path::Path, sync::Arc, time::Duration};

use raswitcher_core::{
    error::{Problem, Result},
    jobs::Request,
    os::{Clock, System},
};

use crate::{
    copies::{Copies, Taken, end_others, take_or_tell},
    daily,
    os::autostart,
    real,
    start::{Message, Start},
    views::{Content, Kind, Launcher},
    worker::{Address, Backend, Done, Job, Stopped, Talk},
};

/// How long the old copy may take to end after it has started one with administrator rights.
const OLD_COPY: Duration = Duration::from_secs(30);

#[derive(Debug, PartialEq, Eq)]
pub enum Next<P> {
    /// Another copy does what was asked, or nothing is left to do. No means that a running copy did
    /// not end in time.
    End(bool),
    /// The place is missing if another copy seems to run but does not answer. The lock for jobs
    /// still protects the logins then.
    Window(Option<P>),
    /// Only the icon next to the clock.
    Icon(Option<P>),
    /// Only the check of the Steam logins, without a window.
    Daily(P),
    /// Only this job, with administrator rights. After it a normal copy starts.
    OneJob(Option<P>, Request),
    /// Only this problem, and then the app ends.
    Tell(Problem),
    /// The job for this copy is gone, so a normal one takes over.
    StartNormally,
}

/// Decides what this copy has to do. It asks the running one first.
pub fn next<C: Copies>(
    start: &Start,
    system: &Arc<dyn System>,
    copies: &C,
) -> Result<Next<C::Place>> {
    let clock = &**system;
    Ok(match start {
        Start::Quit => Next::End(end_others(copies, clock).is_some()),
        Start::Uninstall => {
            // The place keeps new copies away until everything is gone.
            let Some(_place) = end_others(copies, clock) else {
                return Ok(Next::End(false));
            };
            autostart::start_with_windows(clock, Path::new(""), false)?;
            Next::End(true)
        }
        Start::Resume { process, user } => return resume(*process, user, system, copies),
        Start::Daily => match take_or_tell(copies, clock, Some(&Message::Daily)) {
            Taken::Place(_) if daily::is_needless(clock, &real::jobs(system)?) => Next::End(true),
            Taken::Place(place) => Next::Daily(place),
            Taken::PassedOn => Next::End(true),
            Taken::NoAnswer => Next::End(false),
        },
        start => {
            let place = match take_or_tell(copies, clock, start.message().as_ref()) {
                Taken::Place(place) => Some(place),
                Taken::PassedOn => return Ok(Next::End(true)),
                Taken::NoAnswer => None,
            };
            if *start == Start::Tray {
                Next::Icon(place)
            } else {
                Next::Window(place)
            }
        }
    })
}

/// The user has agreed to administrator rights in the old copy.
fn resume<C: Copies>(
    process: u32,
    user: &str,
    system: &Arc<dyn System>,
    copies: &C,
) -> Result<Next<C::Place>> {
    // Somebody else has typed their password when Windows asked. The files of this user belong to
    // another account, so nothing may change.
    if system.user_id()? != user {
        return Ok(Next::Tell(Problem::NotAnAdministrator));
    }
    if !copies.wait_for_end(process, OLD_COPY)? {
        return Ok(Next::End(false));
    }
    let place = match take_or_tell(copies, &**system, Some(&Message::Show)) {
        Taken::Place(place) => Some(place),
        Taken::PassedOn => return Ok(Next::End(true)),
        Taken::NoAnswer => None,
    };
    Ok(match real::jobs(system)?.take_pending()? {
        Some(request) => Next::OneJob(place, request),
        None => Next::StartNormally,
    })
}

/// A window that knows no launchers and only tells one problem.
pub struct OnlyProblem {
    pub system: Arc<dyn System>,
    pub problem: Problem,
}

impl Backend for OnlyProblem {
    fn clock(&self) -> &dyn Clock {
        &*self.system
    }

    fn content(&self) -> Content {
        Content {
            launchers: vec![Launcher {
                id: String::new(),
                name: "the launcher".into(),
                kind: Kind::Recipe,
                icon: &[],
                accounts: vec![],
                signed_in: None,
                switches: 0,
                switch_seconds: 0.0,
            }],
            ..Content::default()
        }
    }

    fn first_job(&self) -> Result<Option<Job>, Problem> {
        Err(self.problem.clone())
    }

    fn relabel(
        &self,
        _: &Address,
        _: Option<String>,
        _: Option<crate::pictures::Picture>,
    ) -> Result<()> {
        Err(self.problem.clone().into())
    }

    fn save_settings(&self, _: crate::views::Settings) -> Result<()> {
        Err(self.problem.clone().into())
    }

    fn clear_stats(&self) -> Result<()> {
        Err(self.problem.clone().into())
    }

    fn choose_picture(&self) -> Option<Vec<u8>> {
        None
    }

    fn run(&self, _: &Job, _: &Talk) -> Result<Done, Stopped> {
        Err(self.problem.clone().into())
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use raswitcher_core::{
        error::Error,
        jobs::Task,
        os::{Folder, Folders, Session, fake::Fake},
    };

    use super::*;

    /// Another copy of the app, or none.
    #[derive(Default)]
    struct Others {
        runs: bool,
        /// It ends when it is asked to.
        ends: bool,
        /// The copy that has asked for administrator rights stays.
        old_one_stays: bool,
        heard: RefCell<Vec<Message>>,
    }

    impl Copies for Others {
        type Place = &'static str;

        fn take(&self) -> Result<Option<&'static str>> {
            let ended = self.ends && self.heard.borrow().contains(&Message::Quit);
            Ok((!self.runs || ended).then_some("place"))
        }

        fn tell(&self, message: &Message) -> Result<()> {
            if !self.runs {
                return Err(Error::unexpected("nobody listens"));
            }
            self.heard.borrow_mut().push(message.clone());
            Ok(())
        }

        fn wait_for_end(&self, process: u32, at_most: Duration) -> Result<bool> {
            assert_eq!((process, at_most), (OLD, OLD_COPY));
            Ok(!self.old_one_stays)
        }
    }

    struct Pc {
        fake: Arc<Fake>,
        system: Arc<dyn System>,
        _folder: tempfile::TempDir,
    }

    fn pc() -> Pc {
        let folder = tempfile::tempdir().unwrap();
        let fake = Arc::new(Fake::new(folder.path()));
        Pc {
            system: fake.clone(),
            fake,
            _folder: folder,
        }
    }

    /// No other copy runs.
    fn none() -> Others {
        Others::default()
    }

    fn second() -> Others {
        Others {
            runs: true,
            ..Others::default()
        }
    }

    #[test]
    fn the_first_copy_does_what_its_option_says() {
        for (start, wanted) in [
            (Start::Window, Next::Window(Some("place"))),
            (Start::Renew("a1".into()), Next::Window(Some("place"))),
            (Start::Tray, Next::Icon(Some("place"))),
            (Start::Daily, Next::Daily("place")),
            (Start::Quit, Next::End(true)),
            (Start::Uninstall, Next::End(true)),
        ] {
            assert_eq!(next(&start, &pc().system, &none()).unwrap(), wanted);
        }
    }

    #[test]
    fn the_second_copy_passes_everything_on_and_ends() {
        for (start, heard) in [
            (Start::Window, Some(Message::Show)),
            (Start::Renew("a1".into()), Some(Message::Renew("a1".into()))),
            (Start::Tray, None),
            (Start::Daily, Some(Message::Daily)),
        ] {
            let others = second();
            let next = next(&start, &pc().system, &others).unwrap();
            assert_eq!(next, Next::End(true), "{start:?}");
            assert_eq!(others.heard.into_inner(), Vec::from_iter(heard));
        }
    }

    #[test]
    fn the_uninstaller_changes_nothing_while_a_copy_runs() {
        for ends in [true, false] {
            let pc = pc();
            autostart::start_with_windows(&*pc.fake, Path::new("raswitcher.exe"), true).unwrap();
            let others = Others { ends, ..second() };
            let quit = next(&Start::Quit, &pc.system, &others).unwrap();
            assert_eq!(quit, Next::End(ends));
            assert!(autostart::starts_with_windows(&*pc.fake).unwrap());
            let uninstall = next(&Start::Uninstall, &pc.system, &others).unwrap();
            assert_eq!(uninstall, Next::End(ends));
            let stays = autostart::starts_with_windows(&*pc.fake).unwrap();
            assert_eq!(stays, !ends);
        }
    }

    /// The process ID of the copy that has asked for administrator rights.
    const OLD: u32 = 4711;

    /// The old copy has left this job.
    fn left(pc: &Pc) -> (Request, Start) {
        let request = Request::new(Task::Switch {
            launcher: "Steam".into(),
            account: "1".into(),
            wish: None,
        });
        real::jobs(&pc.system).unwrap().hand_over(&request).unwrap();
        (request, resumed(pc))
    }

    fn resumed(pc: &Pc) -> Start {
        Start::Resume {
            process: OLD,
            user: pc.fake.user_id().unwrap(),
        }
    }

    #[test]
    fn the_copy_with_rights_waits_for_the_old_one_and_does_its_job() {
        let pc = pc();
        let (request, start) = left(&pc);
        let wanted = Next::OneJob(Some("place"), request);
        assert_eq!(next(&start, &pc.system, &none()).unwrap(), wanted);
        // The job can never run twice.
        let again = next(&start, &pc.system, &none()).unwrap();
        assert_eq!(again, Next::StartNormally);
    }

    #[test]
    fn another_windows_user_changes_nothing() {
        let pc = pc();
        left(&pc);
        let start = Start::Resume {
            process: OLD,
            user: "S-1-5-21-2".into(),
        };
        let told = next(&start, &pc.system, &none()).unwrap();
        assert_eq!(told, Next::Tell(Problem::NotAnAdministrator));
        let folder = pc.fake.folder(Folder::Local).unwrap();
        assert!(folder.join("RASwitcher/pending.json").exists());
    }

    #[test]
    fn an_old_copy_that_never_ends_is_left_alone() {
        let pc = pc();
        let (request, start) = left(&pc);
        let others = Others {
            old_one_stays: true,
            ..none()
        };
        assert_eq!(next(&start, &pc.system, &others).unwrap(), Next::End(false));
        let jobs = real::jobs(&pc.system).unwrap();
        assert_eq!(jobs.take_pending().unwrap(), Some(request));
    }
}
