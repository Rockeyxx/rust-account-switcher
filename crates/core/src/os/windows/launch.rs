//! Starts programs with the user's normal rights.
//!
//! What the app starts must not depend on it: the program gets no handles, no console and no job of
//! the app, and where Windows allows it, the desktop counts as its parent. Otherwise ending the app
//! in Task Manager would end the launcher and the game as well.

use std::ffi::c_void;
use std::path::Path;

use ::windows::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_CANCELLED, ERROR_ELEVATION_REQUIRED, HANDLE, LUID,
    RPC_E_CHANGED_MODE,
};
use ::windows::Win32::Security::{
    AdjustTokenPrivileges, DuplicateTokenEx, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW,
    SE_IMPERSONATE_NAME, SE_INCREASE_QUOTA_NAME, SE_PRIVILEGE_ENABLED, SecurityImpersonation,
    TOKEN_ACCESS_MASK, TOKEN_ADJUST_DEFAULT, TOKEN_ADJUST_PRIVILEGES, TOKEN_ADJUST_SESSIONID,
    TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE, TOKEN_PRIVILEGES, TOKEN_QUERY, TokenPrimary,
};
use ::windows::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
    CoInitializeEx, CoUninitialize, IDispatch, IServiceProvider,
};
use ::windows::Win32::System::Threading::{
    CREATE_BREAKAWAY_FROM_JOB, CREATE_DEFAULT_ERROR_MODE, CREATE_NEW_CONSOLE,
    CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW, CREATE_PROCESS_LOGON_FLAGS, CreateProcessW,
    CreateProcessWithTokenW, DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT,
    InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST,
    PROC_THREAD_ATTRIBUTE_PARENT_PROCESS, PROCESS_CREATE_PROCESS, PROCESS_CREATION_FLAGS,
    PROCESS_INFORMATION, STARTF_USESHOWWINDOW, STARTUPINFOEXW, STARTUPINFOW,
    UpdateProcThreadAttribute,
};
use ::windows::Win32::System::Variant::VARIANT;
use ::windows::Win32::UI::Shell::{
    IShellBrowser, IShellDispatch2, IShellFolderViewDual, IShellWindows, SEE_MASK_FLAG_NO_UI,
    SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, SID_STopLevelBrowser,
    SVGIO_BACKGROUND, SWC_DESKTOP, SWFO_NEEDDISPATCH, ShellExecuteExW, ShellWindows,
};
use ::windows::Win32::UI::WindowsAndMessaging::{SHOW_WINDOW_CMD, SW_HIDE, SW_SHOWNORMAL};
use ::windows::core::{BSTR, Interface, PCWSTR};

use super::process::{open, shell};
use super::session::{Elevation, Token, is_another_user_signed_in};
use super::{Handle, Wide, failed};
use crate::error::{Error, Problem, Result};
use crate::os::Start;

pub(super) fn start(start: &Start) -> Result<()> {
    if !start.program.is_absolute() {
        // Windows would look for it in the current folder.
        return Err(Error::unexpected("a program without its folder"));
    }
    // The other ways below say nothing if there is no such file, or show a message of their own.
    std::fs::metadata(&start.program).map_err(Error::system(|| "find the program"))?;
    let launch = Launch::new(start)?;
    if gives_away_rights()? {
        return as_desktop_user(&launch);
    }
    match launch
        .like_the_desktop()
        .or_else(|error| match needs_elevation(&error) {
            true => Err(error),
            false => launch.create(None),
        }) {
        Err(error) if needs_elevation(&error) => open_with_windows(
            "open",
            &launch.file,
            &launch.args,
            &launch.folder,
            launch.show(),
        ),
        result => result,
    }
}

/// Whether the app has more rights than the programs that it starts should get.
fn gives_away_rights() -> Result<bool> {
    let own = Token::own()?;
    if !own.is_elevated()? {
        return Ok(false);
    }
    if own.elevation()? == Elevation::Raised {
        return Ok(true);
    }
    // These are the normal rights of this account, because Windows never asks it. But somebody can
    // have typed in the password of such an account for the app, and is not that user.
    match desktop_token() {
        Ok(desktop) => Ok(desktop.user()? != own.user()?),
        // Explorer can have ended for a moment. The start then fails if it is another user.
        Err(_) => is_another_user_signed_in(),
    }
}

fn needs_elevation(error: &Error) -> bool {
    error.os_code() == Some(ERROR_ELEVATION_REQUIRED.0 as i32)
}

/// From an app with administrator rights. If neither way works, the start fails.
fn as_desktop_user(launch: &Launch) -> Result<()> {
    let desktop = desktop_token()?;
    if desktop.elevation()? == Elevation::Raised {
        return Err(Error::unexpected("the desktop runs as administrator"));
    }
    ask_the_desktop(launch).or_else(|_| {
        let token = desktop.for_a_new_program()?;
        launch.create(Some(&token))
    })
}

/// The rights of the program that shows the desktop. These are the user's normal ones.
fn desktop_token() -> Result<Token> {
    let desktop = shell().ok_or_else(|| Error::unexpected("there is no desktop"))?;
    Token::of(desktop)
}

/// A program with everything that Windows wants to know.
struct Launch {
    file: Wide,
    folder: Wide,
    /// Only the arguments.
    args: Wide,
    /// The program and its arguments.
    line: String,
    hidden: bool,
}

impl Launch {
    fn new(start: &Start) -> Result<Self> {
        let program = start
            .program
            .to_str()
            .ok_or_else(|| Error::unexpected("a program whose name is not valid text"))?;
        // Never the app's own folder: the program would keep it open.
        let folder = start.program.parent().unwrap_or(Path::new(r"C:\"));
        let args = command_line(&start.args);
        let line = format!("{} {args}", quoted(program));
        Ok(Self {
            file: Wide::new(program)?,
            folder: Wide::new(folder)?,
            args: Wide::new(&args)?,
            line: line.trim_end().into(),
            hidden: start.hidden,
        })
    }

    fn show(&self) -> SHOW_WINDOW_CMD {
        if self.hidden { SW_HIDE } else { SW_SHOWNORMAL }
    }

    fn flags(&self) -> PROCESS_CREATION_FLAGS {
        let console = match self.hidden {
            true => CREATE_NO_WINDOW,
            false => CREATE_NEW_CONSOLE,
        };
        console | CREATE_NEW_PROCESS_GROUP | CREATE_DEFAULT_ERROR_MODE
    }

    fn startup(&self) -> STARTUPINFOW {
        let mut startup = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            ..Default::default()
        };
        if self.hidden {
            startup.dwFlags = STARTF_USESHOWWINDOW;
            startup.wShowWindow = SW_HIDE.0 as u16;
        }
        startup
    }

    /// Starts the program as if the desktop had done it, also with its rights and its job.
    fn like_the_desktop(&self) -> Result<()> {
        let desktop = shell().ok_or_else(|| Error::unexpected("there is no desktop"))?;
        let desktop = open(desktop, PROCESS_CREATE_PROCESS)?
            .ok_or_else(|| Error::unexpected("the desktop has ended"))?;
        let mut parent = Parent::new(&desktop)?;
        let startup = STARTUPINFOEXW {
            StartupInfo: STARTUPINFOW {
                cb: size_of::<STARTUPINFOEXW>() as u32,
                ..self.startup()
            },
            lpAttributeList: parent.list(),
        };
        let mut line = Wide::new(&self.line)?;
        let mut made = PROCESS_INFORMATION::default();
        // SAFETY: all texts, the list and the handle in it live until after the call. The flag says
        // that `startup` is the longer form, of which the function gets the first field.
        unsafe {
            CreateProcessW(
                self.file.ptr(),
                Some(line.ptr_mut()),
                None,
                None,
                false,
                self.flags() | EXTENDED_STARTUPINFO_PRESENT,
                None,
                self.folder.ptr(),
                (&raw const startup).cast(),
                &mut made,
            )
        }
        .map_err(failed("CreateProcess"))?;
        close_both(&made);
        Ok(())
    }

    /// Starts the program from the app itself, with its rights or with the ones of the token.
    fn create(&self, token: Option<&Handle>) -> Result<()> {
        // Outside the app's job, if that allows it. Such a job could end all of its programs.
        match self.create_with(token, CREATE_BREAKAWAY_FROM_JOB) {
            Err(error) if error.os_code() == Some(ERROR_ACCESS_DENIED.0 as i32) => {
                self.create_with(token, PROCESS_CREATION_FLAGS(0))
            }
            result => result,
        }
    }

    fn create_with(&self, token: Option<&Handle>, more: PROCESS_CREATION_FLAGS) -> Result<()> {
        let startup = self.startup();
        let mut line = Wide::new(&self.line)?;
        let mut made = PROCESS_INFORMATION::default();
        let (file, folder, flags) = (self.file.ptr(), self.folder.ptr(), self.flags() | more);
        let line = Some(line.ptr_mut());
        match token {
            // SAFETY: all texts live until after the call, and the program gets no handles.
            None => unsafe {
                CreateProcessW(
                    file, line, None, None, false, flags, None, folder, &startup, &mut made,
                )
            }
            .map_err(failed("CreateProcess"))?,
            // SAFETY: the same, and the token is open until after the call.
            Some(token) => unsafe {
                CreateProcessWithTokenW(
                    token.0,
                    CREATE_PROCESS_LOGON_FLAGS(0),
                    file,
                    line,
                    flags,
                    None,
                    folder,
                    &startup,
                    &mut made,
                )
            }
            .map_err(failed("CreateProcessWithToken"))?,
        }
        close_both(&made);
        Ok(())
    }
}

/// The app keeps nothing of the programs that it starts.
fn close_both(made: &PROCESS_INFORMATION) {
    drop([Handle(made.hProcess), Handle(made.hThread)]);
}

/// The part of the start information that names another parent for the new program.
struct Parent<'a> {
    /// Numbers of 8 bytes, because Windows wants the list at such an address.
    list: Vec<u64>,
    /// The list keeps the address of this.
    _desktop: &'a Handle,
}

impl<'a> Parent<'a> {
    fn new(desktop: &'a Handle) -> Result<Self> {
        let mut size = 0;
        // SAFETY: without a list, the function only says how long it has to be. It counts that as an
        // error.
        let _ = unsafe { InitializeProcThreadAttributeList(None, 1, None, &mut size) };
        let mut list = vec![0_u64; size.div_ceil(8)];
        let pointer = LPPROC_THREAD_ATTRIBUTE_LIST(list.as_mut_ptr().cast());
        // SAFETY: the list is as long as Windows has asked for.
        unsafe { InitializeProcThreadAttributeList(Some(pointer), 1, None, &mut size) }
            .map_err(failed("InitializeProcThreadAttributeList"))?;
        let mut parent = Self {
            list,
            _desktop: desktop,
        };
        let address: *const HANDLE = &raw const desktop.0;
        // SAFETY: the list is ready, and the handle stays at its address as long as the list lives.
        unsafe {
            UpdateProcThreadAttribute(
                parent.list(),
                0,
                PROC_THREAD_ATTRIBUTE_PARENT_PROCESS as usize,
                Some(address.cast()),
                size_of::<HANDLE>(),
                None,
                None,
            )
        }
        .map_err(failed("UpdateProcThreadAttribute"))?;
        Ok(parent)
    }

    fn list(&mut self) -> LPPROC_THREAD_ATTRIBUTE_LIST {
        LPPROC_THREAD_ATTRIBUTE_LIST(self.list.as_mut_ptr().cast::<c_void>())
    }
}

impl Drop for Parent<'_> {
    fn drop(&mut self) {
        // SAFETY: a value of this type exists only after its list was made ready.
        unsafe { DeleteProcThreadAttributeList(self.list()) };
    }
}

impl Token {
    /// A copy that a new program can run with.
    fn for_a_new_program(&self) -> Result<Handle> {
        allow_new_programs()?;
        let mut copy = HANDLE::default();
        let rights = TOKEN_ACCESS_MASK(
            TOKEN_QUERY.0
                | TOKEN_DUPLICATE.0
                | TOKEN_ASSIGN_PRIMARY.0
                | TOKEN_ADJUST_DEFAULT.0
                | TOKEN_ADJUST_SESSIONID.0,
        );
        // SAFETY: the token is open, and the function writes one handle, which is ours.
        unsafe {
            DuplicateTokenEx(
                self.handle().0,
                rights,
                None,
                SecurityImpersonation,
                TokenPrimary,
                &mut copy,
            )
        }
        .map_err(failed("DuplicateToken"))?;
        Ok(Handle(copy))
    }
}

/// An administrator has the rights to start programs for others, but they can be turned off at first.
/// If the account does not have them, the start fails afterwards.
fn allow_new_programs() -> Result<()> {
    let own = Token::own_with(TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY)?;
    for name in [SE_IMPERSONATE_NAME, SE_INCREASE_QUOTA_NAME] {
        let mut privilege = LUID::default();
        // SAFETY: the name is a fixed text, and the function writes one number.
        unsafe { LookupPrivilegeValueW(PCWSTR::null(), name, &mut privilege) }
            .map_err(failed("LookupPrivilegeValue"))?;
        let wanted = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            Privileges: [LUID_AND_ATTRIBUTES {
                Luid: privilege,
                Attributes: SE_PRIVILEGE_ENABLED,
            }],
        };
        // SAFETY: the list has the one entry that it says it has.
        unsafe { AdjustTokenPrivileges(own.handle().0, false, Some(&wanted), 0, None, None) }
            .map_err(failed("AdjustTokenPrivileges"))?;
    }
    Ok(())
}

/// Windows' functions for objects of other programs. They have to be turned on for each thread.
pub(super) struct Com {
    on: bool,
}

impl Com {
    pub(super) fn new() -> Result<Self> {
        // SAFETY: the matching call is in `drop`. The value cannot leave the thread, because the
        // objects that are made with it cannot either.
        let result =
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        // The thread has turned them on in another way already. That works too.
        let other = result == RPC_E_CHANGED_MODE;
        if !other {
            result.ok().map_err(failed("CoInitialize"))?;
        }
        Ok(Self { on: !other })
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.on {
            // SAFETY: `new` has turned them on in this thread.
            unsafe { CoUninitialize() };
        }
    }
}

/// Lets the program that shows the desktop start another one. That program then has the user's
/// normal rights, and Windows asks the user if it needs more. Microsoft describes this way:
/// <https://devblogs.microsoft.com/oldnewthing/20131118-00/?p=2643>
fn ask_the_desktop(launch: &Launch) -> Result<()> {
    let _com = Com::new()?;
    let text = |wide: &Wide| {
        let text = String::from_utf16_lossy(&wide.0);
        text.trim_end_matches('\0').to_owned()
    };
    let desktop = desktop_object().map_err(failed("find the desktop"))?;
    // SAFETY: all values are owned here and live until after the call.
    unsafe {
        desktop.ShellExecute(
            &BSTR::from(text(&launch.file)),
            &VARIANT::from(text(&launch.args).as_str()),
            &VARIANT::from(text(&launch.folder).as_str()),
            &VARIANT::from("open"),
            &VARIANT::from(launch.show().0),
        )
    }
    .map_err(failed("ShellExecute of the desktop"))
}

fn desktop_object() -> ::windows::core::Result<IShellDispatch2> {
    // The desktop itself, in the list of the open folders.
    let place = VARIANT::from(0_i32);
    let mut window = 0;
    // SAFETY: `Com` is on in this thread. Every object is counted by its own type, and the
    // functions write only into the variables above.
    unsafe {
        let folders: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
        let desktop = folders.FindWindowSW(
            &place,
            &VARIANT::default(),
            SWC_DESKTOP,
            &mut window,
            SWFO_NEEDDISPATCH,
        )?;
        let browser: IShellBrowser = desktop
            .cast::<IServiceProvider>()?
            .QueryService(&SID_STopLevelBrowser)?;
        let folder: IDispatch = browser
            .QueryActiveShellView()?
            .GetItemObject(SVGIO_BACKGROUND)?;
        folder.cast::<IShellFolderViewDual>()?.Application()?.cast()
    }
}

/// Windows' normal function to open something. It can ask the user for administrator rights.
///
/// Fails with `AdministratorRefused` if the user says no.
pub(super) fn open_with_windows(
    verb: &str,
    file: &Wide,
    args: &Wide,
    folder: &Wide,
    show: SHOW_WINDOW_CMD,
) -> Result<()> {
    let _com = Com::new()?;
    let verb = Wide::new(verb)?;
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI | SEE_MASK_NOCLOSEPROCESS,
        lpVerb: verb.ptr(),
        lpFile: file.ptr(),
        lpParameters: args.ptr(),
        lpDirectory: folder.ptr(),
        nShow: show.0,
        ..Default::default()
    };
    // SAFETY: the texts live until after the call, and the size of the structure is right.
    let result = unsafe { ShellExecuteExW(&mut info) }.map_err(failed("ShellExecute"));
    match result {
        Err(error) if error.os_code() == Some(ERROR_CANCELLED.0 as i32) => {
            Err(Problem::AdministratorRefused.into())
        }
        Err(error) => Err(error),
        Ok(()) if info.hProcess.is_invalid() => {
            Err(Error::unexpected("Windows has started no program"))
        }
        Ok(()) => {
            drop(Handle(info.hProcess));
            Ok(())
        }
    }
}

/// The arguments in one text, so that the program reads them as they were.
pub(super) fn command_line(args: &[String]) -> String {
    let args: Vec<String> = args.iter().map(|arg| quoted(arg)).collect();
    args.join(" ")
}

/// By the rules of `CommandLineToArgvW`: a backslash is special only in front of a quote.
fn quoted(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '\n', '\u{b}', '"']) {
        return arg.into();
    }
    let mut text = String::from('"');
    let mut backslashes = 0;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                text.extend(std::iter::repeat_n('\\', backslashes + 1));
                backslashes = 0;
            }
            _ => backslashes = 0,
        }
        text.push(c);
    }
    text.extend(std::iter::repeat_n('\\', backslashes));
    text.push('"');
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_are_quoted_by_the_rules_of_windows() {
        for (arg, expected) in [
            ("", r#""""#),
            ("-silent", "-silent"),
            (r"C:\Steam\", r"C:\Steam\"),
            ("two words", r#""two words""#),
            (r"C:\Program Files\", r#""C:\Program Files\\""#),
            (r#"say "hi""#, r#""say \"hi\"""#),
            (r#"a\"b"#, r#""a\\\"b""#),
        ] {
            assert_eq!(quoted(arg), expected);
        }
        assert_eq!(command_line(&["-a".into(), "b c".into()]), r#"-a "b c""#);
        assert_eq!(command_line(&[]), "");
    }
}
