//! A small program that acts as a launcher in `tests/windows_layer.rs`. The tests copy it, so that
//! it has a name of its own in each of them. It ends by itself after a minute.
//!
//! ```text
//! --window <title>    has a minimized window with this title
//! --tray              has only a hidden window, as a program next to the clock does
//! --close <time>      closes so many milliseconds after it was asked, or `never`. Otherwise at once
//! --child <program>   starts another copy that never closes by itself
//! --quits-for <file>  closes as soon as this file exists
//! --make <file>       makes this file and ends. This is the launcher's own quit command
//! --report <folder>   writes there what it was started with, and later whether it closed by itself
//! ```
//!
//! Only here and in `os/windows` is `unsafe` allowed, because the standard library has no windows.
#![allow(unsafe_code)]

#[cfg(windows)]
fn main() {
    launcher::main();
}

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
mod launcher {
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::time::{Duration, Instant};
    use std::{env, fs, thread};

    use raswitcher_core::os::Session;
    use raswitcher_core::os::windows::Windows;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, SC_CLOSE,
        SW_SHOWMINNOACTIVE, ShowWindow, WINDOW_EX_STYLE, WM_CLOSE, WM_SYSCOMMAND,
        WS_OVERLAPPEDWINDOW,
    };
    use windows::core::{HSTRING, w};

    const LIFE: Duration = Duration::from_secs(60);

    #[derive(Default)]
    struct Options {
        window: Option<String>,
        tray: bool,
        /// Nothing means never.
        close: Option<Duration>,
        child: Option<PathBuf>,
        quits_for: Option<PathBuf>,
        make: Option<PathBuf>,
        report: Option<PathBuf>,
    }

    fn options() -> Options {
        let mut options = Options {
            close: Some(Duration::ZERO),
            ..Options::default()
        };
        let mut args = env::args().skip(1);
        while let Some(arg) = args.next() {
            let mut next = || args.next().expect("the option needs a value");
            match arg.as_str() {
                "--window" => options.window = Some(next()),
                "--tray" => options.tray = true,
                "--close" => options.close = next().parse().ok().map(Duration::from_millis),
                "--child" => options.child = Some(next().into()),
                "--quits-for" => options.quits_for = Some(next().into()),
                "--make" => options.make = Some(next().into()),
                "--report" => options.report = Some(next().into()),
                // The tests check that any argument arrives as it was.
                _ => {}
            }
        }
        options
    }

    pub fn main() {
        let options = options();
        if let Some(file) = &options.make {
            fs::write(file, "").unwrap();
            return;
        }
        if let Some(title) = &options.window {
            let window = make_window(title);
            // SAFETY: the window was just made by this thread.
            let _ = unsafe { ShowWindow(window, SW_SHOWMINNOACTIVE) };
        }
        if options.tray {
            make_window("RASwitcher-test hidden");
        }
        if let Some(child) = &options.child {
            start(child);
        }
        if let Some(folder) = &options.report {
            report(folder);
        }
        let end = Instant::now() + LIFE;
        let mut asked: Option<Instant> = None;
        while Instant::now() < end {
            if close_was_asked() || options.quits_for.as_deref().is_some_and(Path::exists) {
                asked.get_or_insert_with(Instant::now);
            }
            if let (Some(asked), Some(time)) = (asked, options.close)
                && asked.elapsed() >= time
            {
                if let Some(folder) = &options.report {
                    fs::write(folder.join("closed"), "").unwrap();
                }
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[expect(
        clippy::zombie_processes,
        reason = "the launcher ends before its child"
    )]
    fn start(child: &Path) {
        let mut child = Command::new(child);
        child.args(["--close", "never"]).spawn().unwrap();
    }

    /// The last file says that the others are complete.
    fn report(folder: &Path) {
        let args: Vec<String> = env::args().skip(1).collect();
        let current = env::current_dir().unwrap();
        fs::write(folder.join("args"), args.join("\n")).unwrap();
        fs::write(folder.join("folder"), current.to_str().unwrap()).unwrap();
        fs::write(folder.join("elevated"), Windows.is_elevated().to_string()).unwrap();
        fs::write(folder.join("ready"), std::process::id().to_string()).unwrap();
    }

    fn make_window(title: &str) -> HWND {
        // SAFETY: the class is one that Windows has itself, and both texts live until after the call.
        unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                &HSTRING::from(title),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                200,
                100,
                None,
                None,
                None,
                None,
            )
        }
        .unwrap()
    }

    /// Reads all waiting messages. The one that closes a window is not passed on to it.
    fn close_was_asked() -> bool {
        let mut asked = false;
        let mut message = MSG::default();
        // SAFETY: the function writes one message, which is passed on as it is.
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            let menu = message.message == WM_SYSCOMMAND && message.wParam.0 == SC_CLOSE as usize;
            if menu || message.message == WM_CLOSE {
                asked = true;
            } else {
                // SAFETY: as above.
                unsafe { DispatchMessageW(&message) };
            }
        }
        asked
    }
}
