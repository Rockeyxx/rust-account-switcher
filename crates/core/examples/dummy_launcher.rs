//! A small program that acts as a launcher in `tests/windows_layer.rs`. The tests copy it, so that
//! it has a name of its own in each of them. It ends by itself after a minute.
//!
//! ```text
//! --window <title>    has a minimized window with this title
//! --front <title>     has a normal window with this title, which wants to be in front
//! --login <folder>    signs in with the login in this folder, see `Login`
//! --key <path>        the registry key of the login, below HKEY_CURRENT_USER
//! --tray              has only a hidden window, as a program next to the clock does
//! --helper            has a hidden window besides, as programs made with Qt do. If anybody closes that
//!                     one, it can never close by itself any more
//! --dialog            its window waits for a question in front of it, and breaks in the same way if it
//!                     is closed before the question
//! --hides             the X of its window only hides it, and its hidden window closes it
//! --close <time>      closes so many milliseconds after it was asked, or `never`. Otherwise at once
//! --child <program>   starts another copy that never closes by itself
//! --quits-for <file>  closes as soon as this file exists
//! --make <file>       makes this file and ends. This is the launcher's own quit command
//! --report <folder>   writes there what it was started with, and later whether it closed by itself
//! ```
//!
//! Somebody else can start it who does not know these options, such as the app. So it also takes
//! them from the lines of a file next to it, which has the same name with `.args` at the end.
//!
//! Only here and in `os/windows` is `unsafe` allowed, because the standard library has no windows.
#![allow(unsafe_code)]
// Otherwise Windows gives it a console, whose window would count as one of the launcher.
#![windows_subsystem = "windows"]

#[cfg(windows)]
fn main() {
    launcher::main();
}

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
mod launcher {
    use std::fs::File;
    use std::os::windows::fs::OpenOptionsExt;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::time::{Duration, Instant};
    use std::{env, fs, thread};

    use raswitcher_core::os::windows::Windows;
    use raswitcher_core::os::{Hive, Key, Registry, Session, Value};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, VK_F4};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, SC_CLOSE,
        SW_HIDE, SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE, SW_SHOWNORMAL, SetWindowTextW, ShowWindow,
        WINDOW_EX_STYLE, WM_CLOSE, WM_SYSCOMMAND, WM_SYSKEYDOWN, WS_OVERLAPPEDWINDOW,
    };
    use windows::core::{HSTRING, w};

    const LIFE: Duration = Duration::from_secs(60);

    #[derive(Default)]
    struct Options {
        window: Option<String>,
        front: Option<String>,
        login: Option<PathBuf>,
        key: String,
        tray: bool,
        helper: bool,
        dialog: bool,
        hides: bool,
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
        let file = env::current_exe().unwrap().with_extension("args");
        let more = fs::read_to_string(file).unwrap_or_default();
        let more: Vec<_> = more.lines().map(String::from).collect();
        let mut args = env::args().skip(1).chain(more);
        while let Some(arg) = args.next() {
            let mut next = || args.next().expect("the option needs a value");
            match arg.as_str() {
                "--window" => options.window = Some(next()),
                "--front" => options.front = Some(next()),
                "--login" => options.login = Some(next().into()),
                "--key" => options.key = next(),
                "--tray" => options.tray = true,
                "--helper" => options.helper = true,
                "--dialog" => options.dialog = true,
                "--hides" => options.hides = true,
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
        let mut main = None;
        let mut dialog = None;
        if let Some(title) = &options.window {
            let window = make_window(title);
            main = Some(window);
            // SAFETY: the window was just made by this thread.
            let _ = unsafe { ShowWindow(window, SW_SHOWMINNOACTIVE) };
        }
        if let Some(title) = &options.front {
            let window = make_window(title);
            // SAFETY: as above.
            let _ = unsafe { ShowWindow(window, SW_SHOWNORMAL) };
        }
        let mut login = options.login.as_deref().map(|folder| {
            let window = make_window("nobody");
            // SAFETY: as above.
            let _ = unsafe { ShowWindow(window, SW_SHOWMINNOACTIVE) };
            Login::new(folder, &options.key, window)
        });
        if options.tray {
            make_window("RASwitcher-test hidden");
        }
        let helper = options
            .helper
            .then(|| make_window("RASwitcher-test helper"));
        if options.dialog {
            let window = make_owned_window("RASwitcher-test question", main);
            // SAFETY: both windows were just made by this thread.
            unsafe {
                let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
                let _ = EnableWindow(main.unwrap(), false);
            }
            dialog = Some(window);
        }
        let mut broken = false;
        if let Some(child) = &options.child {
            start(child);
        }
        if let Some(folder) = &options.report {
            report(folder);
        }
        let end = Instant::now() + LIFE;
        let mut asked: Option<Instant> = None;
        while Instant::now() < end {
            if let Some(login) = &mut login {
                login.take_password();
            }
            let mut closes = false;
            for window in asked_to_close() {
                if Some(window) == dialog {
                    // SAFETY: both windows belong to this thread.
                    unsafe {
                        let _ = EnableWindow(main.unwrap(), true);
                        DestroyWindow(window).unwrap();
                    }
                    dialog = None;
                } else if Some(window) == helper || (Some(window) == main && dialog.is_some()) {
                    broken = true;
                } else if options.hides && Some(window) == main {
                    // SAFETY: as above.
                    let _ = unsafe { ShowWindow(window, SW_HIDE) };
                } else {
                    closes = true;
                }
            }
            if closes || options.quits_for.as_deref().is_some_and(Path::exists) {
                asked.get_or_insert_with(Instant::now);
            }
            if let (Some(asked), Some(time)) = (asked, options.close)
                && asked.elapsed() >= time
                && !broken
            {
                if let Some(folder) = &options.report {
                    fs::write(folder.join("closed"), "").unwrap();
                }
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
    }

    /// A login as real launchers have it. `login.dat` holds a name and a number, the registry and
    /// `settings.ini` hold the name again, and `server` stands for the launcher's server, which knows
    /// the newest number of each account. Every start uses the login up and gets the next number. So a
    /// copy that was not taken at the end, or that is not complete, does not work any more.
    struct Login {
        folder: PathBuf,
        key: Key,
        window: HWND,
        /// Nobody else can write the file while the launcher runs.
        open: Option<File>,
    }

    impl Login {
        fn new(folder: &Path, key: &str, window: HWND) -> Self {
            let mut login = Self {
                folder: folder.into(),
                key: Key::new(Hive::CurrentUser, key),
                window,
                open: None,
            };
            if let Some((user, number)) = login.accepted() {
                login.sign_in(&user, number + 1);
            }
            login
        }

        /// The account and its number, if the login is complete and the newest one.
        fn accepted(&self) -> Option<(String, u32)> {
            let read = |name: &str| fs::read_to_string(self.folder.join(name)).ok();
            let login = read("login.dat")?;
            let (user, number) = login.split_once(' ')?;
            let registry = Windows.value(&self.key, "User").unwrap();
            let newest = read(&format!("server/{user}"));
            let good = registry == Some(Value::Text(user.into()))
                && read("settings.ini").as_deref() == Some(user)
                && newest.as_deref() == Some(number);
            good.then(|| (user.into(), number.parse().unwrap()))
        }

        /// The file `password` is what the user types into the window.
        fn take_password(&mut self) {
            let typed = self.folder.join("password");
            if let Ok(user) = fs::read_to_string(&typed)
                && !user.is_empty()
            {
                let newest = fs::read_to_string(self.folder.join("server").join(&user));
                let number = newest.map_or(0, |number| number.parse().unwrap());
                self.sign_in(&user, number + 1);
                fs::remove_file(typed).unwrap();
            }
        }

        fn sign_in(&mut self, user: &str, number: u32) {
            self.open = None;
            let file = self.folder.join("login.dat");
            let new = self.folder.join("login.new");
            fs::create_dir_all(self.folder.join("server")).unwrap();
            fs::write(self.folder.join("server").join(user), number.to_string()).unwrap();
            fs::write(self.folder.join("settings.ini"), user).unwrap();
            let name = Value::Text(user.into());
            Windows.set_value(&self.key, "User", &name).unwrap();
            fs::write(&new, format!("{user} {number}")).unwrap();
            fs::rename(&new, &file).unwrap();
            const FILE_SHARE_READ: u32 = 1;
            let mut options = File::options();
            self.open = Some(
                options
                    .read(true)
                    .share_mode(FILE_SHARE_READ)
                    .open(file)
                    .unwrap(),
            );
            // SAFETY: the window belongs to this thread, and the text lives until after the call.
            unsafe { SetWindowTextW(self.window, &HSTRING::from(user)) }.unwrap();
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
        make_owned_window(title, None)
    }

    fn make_owned_window(title: &str, owner: Option<HWND>) -> HWND {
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
                owner,
                None,
                None,
                None,
            )
        }
        .unwrap()
    }

    /// Reads all waiting messages, and returns the windows that were asked to close. The message is
    /// not passed on to them.
    fn asked_to_close() -> Vec<HWND> {
        let mut asked = Vec::new();
        let mut message = MSG::default();
        // SAFETY: the function writes one message, which is passed on as it is.
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            let menu = message.message == WM_SYSCOMMAND && message.wParam.0 == SC_CLOSE as usize;
            // The window itself would answer Alt+F4, and this program would not notice.
            let keys = message.message == WM_SYSKEYDOWN && message.wParam.0 == usize::from(VK_F4.0);
            if menu || keys || message.message == WM_CLOSE {
                asked.push(message.hwnd);
            } else {
                // SAFETY: as above.
                unsafe { DispatchMessageW(&message) };
            }
        }
        asked
    }
}
