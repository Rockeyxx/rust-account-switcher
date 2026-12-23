#![cfg_attr(windows, windows_subsystem = "windows")]

use std::{error::Error, path::Path, process::ExitCode, sync::Arc, thread};

use raswitcher::{
    app::{Next, OnlyProblem, next},
    clock::PcClock,
    copies::end_others,
    daily::RealShell,
    os::{Held, Pipe, autostart, launchers, remove_daily_task, system},
    real::Real,
    start::Start,
    update::Source,
    window::{Opening, Window},
    worker::{Backend, Nothing},
};
use raswitcher_core::{
    error::Error as CoreError,
    log::Detail,
    os::{self, System},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn main() -> ExitCode {
    let options: Vec<_> = std::env::args_os().skip(1).collect();
    let options: Vec<_> = options.iter().map(|o| o.to_str().unwrap_or("?")).collect();
    match run(&Start::of(&options)) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            // Windows shows this only in tests.
            eprintln!("raswitcher: {}", told(&*error));
            ExitCode::FAILURE
        }
    }
}

/// The text of an error of `core` can hold the folder of the user, so only its kind is told.
fn told(error: &(dyn Error + 'static)) -> String {
    match error.downcast_ref().map(<Detail as From<&CoreError>>::from) {
        Some(Detail::Text(kind)) => kind.into(),
        Some(Detail::Number(code)) => format!("error {code} of the system"),
        // An error alone never becomes this one.
        Some(Detail::Programs(_)) | None => error.to_string(),
    }
}

/// Says no if a running copy did not end in time.
fn run(start: &Start) -> Result<bool> {
    #[cfg(feature = "demo")]
    if *start == Start::Demo {
        return demo();
    }
    let Some(system) = system() else {
        Window::new(Arc::new(Nothing(PcClock::new(0))))?.run(Opening::Window)?;
        return Ok(true);
    };
    let pipe = Pipe::of(&system.user_id()?);
    if *start == Start::Uninstall {
        // Keep the place of the running copy held until the task and autostart entry are gone.
        let Some(_place) = end_others(&pipe, &*system) else {
            return Ok(false);
        };
        let task = remove_daily_task();
        let autostart = autostart::start_with_windows(&*system, Path::new(""), false);
        task?;
        autostart?;
        return Ok(true);
    }
    match next(start, &system, &pipe)? {
        Next::End(in_time) => return Ok(in_time),
        Next::Window(place) => {
            let opening = match start {
                Start::Renew(code) => Opening::Renew(code.clone()),
                _ => Opening::Window,
            };
            open_normally(&system, opening, place)?;
        }
        Next::Daily(place) => open_normally(&system, Opening::Daily, Some(place))?,
        Next::Icon(place) => open_normally(&system, Opening::Icon, place)?,
        Next::OneJob(place, request) => {
            let real = real(&system)?;
            let job = real.job_of(request);
            open(Arc::new(real), Opening::OneJob(Some(job)), place)?;
            start_normally(&*system)?;
        }
        Next::Tell(problem) => {
            let window = OnlyProblem { system, problem };
            open(Arc::new(window), Opening::OneJob(None), None)?;
        }
        Next::StartNormally => start_normally(&*system)?,
    }
    Ok(true)
}

fn real(system: &Arc<dyn System>) -> Result<Real> {
    let program = std::env::current_exe()?;
    let real = Real::new(Arc::clone(system), Box::new(launchers), program)?;
    Ok(real.with_updates(Source::of_this_build(&**system)))
}

fn open_normally(system: &Arc<dyn System>, opening: Opening, place: Option<Held>) -> Result<()> {
    let real = Arc::new(real(system)?.with_shell(Box::new(RealShell)));
    if place.is_some() {
        let real = Arc::clone(&real);
        // The installer of an update can still be there for a moment, and the window does not wait.
        thread::spawn(move || real.empty_update_folder());
    }
    open(real, opening, place)
}

/// Returns when the app has nothing left to do. The place is free after that, so a new copy can
/// start.
fn open(backend: Arc<dyn Backend>, opening: Opening, place: Option<Held>) -> Result<()> {
    let window = Window::new(backend)?;
    let _listening = match place {
        Some(place) => Some(place.listen(window.listener())?),
        None => None,
    };
    window.run(opening)?;
    Ok(())
}

/// A copy with administrator rights does only its one job.
fn start_normally(system: &dyn System) -> Result<()> {
    system.start(&os::Start {
        program: std::env::current_exe()?,
        args: vec![],
        hidden: false,
    })?;
    Ok(())
}

#[cfg(feature = "demo")]
fn demo() -> Result<bool> {
    use raswitcher::demo::{Demo, show_problems_with_f9};
    let window = Window::new(Arc::new(Demo::accounts().with_variables()))?;
    show_problems_with_f9(&window);
    window.run_demo()?;
    Ok(true)
}
