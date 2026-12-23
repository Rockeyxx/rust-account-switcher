//! Lists the running programs and closes those of a launcher.
//!
//! Windows gives the ID of a program that has ended to a new one. So a program counts as the same
//! only if its ID and its start time are the same. Before it is ended, the app holds a handle to it,
//! and as long as somebody holds one, Windows does not give the ID away.

use std::mem::offset_of;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use ::windows::Wdk::System::SystemInformation::{
    NtQuerySystemInformation, SystemProcessInformation,
};
use ::windows::Wdk::System::Threading::{NtQueryInformationProcess, ProcessBreakOnTermination};
use ::windows::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_INVALID_PARAMETER, FILETIME, HANDLE, HWND, LPARAM,
    STATUS_INFO_LENGTH_MISMATCH, STATUS_INVALID_INFO_CLASS, STATUS_NOT_IMPLEMENTED, UNICODE_STRING,
    WAIT_OBJECT_0, WPARAM,
};
use ::windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use ::windows::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
use ::windows::Win32::System::Threading::{
    GetCurrentProcess, GetProcessTimes, OpenProcess, PROCESS_ACCESS_RIGHTS, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
};
use ::windows::Win32::System::WindowsProgramming::SYSTEM_PROCESS_INFORMATION;
use ::windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use ::windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_ENABLEDPOPUP, GW_OWNER, GetShellWindow, GetWindow, GetWindowTextW,
    GetWindowThreadProcessId, IsWindowVisible, PostMessageW, SC_CLOSE, WM_CLOSE, WM_SYSCOMMAND,
};
use ::windows::core::{BOOL, PWSTR};

use super::{Handle, Windows, failed, number};
use crate::error::{Error, Problem, Result};
use crate::os::{Close, CloseMethod, Owner, Program, Programs, Session, Start, belongs_to};

/// How long programs may take after the close message, and after they were ended.
const PATIENCE: Duration = Duration::from_secs(5);
const PAUSE: Duration = Duration::from_millis(100);
/// How long the visible windows alone may take to close the programs. Some programs use hidden windows
/// for themselves and break if somebody else closes one. OBS Studio needs 0.6 seconds this way.
const VISIBLE_FIRST: Duration = Duration::from_secs(2);
/// Some programs with an icon next to the clock make a new hidden window when the first one closes.
/// The second message reaches that one.
const SECOND_MESSAGE: Duration = Duration::from_millis(200);

/// A running program, as Windows' own list describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Seen {
    id: u32,
    parent: u32,
    session: u32,
    /// In steps of 100 nanoseconds. Together with the ID it means one program only.
    started: u64,
    name: String,
}

impl Seen {
    fn is(&self, other: &Seen) -> bool {
        self.id == other.id && self.started == other.started
    }

    fn describe(&self, own_session: u32) -> Program {
        Program {
            id: self.id,
            parent: self.parent,
            name: self.name.clone(),
            owner: match self.session {
                session if session == own_session => Owner::User,
                // Windows runs its services there. Nobody signs in to it.
                0 => Owner::System,
                _ => Owner::OtherUser,
            },
        }
    }
}

// The list of all programs

/// All running programs. Windows names them in one answer, also those of other users, and needs no
/// rights to the programs themselves for that.
fn look() -> Result<Vec<Seen>> {
    let programs = parse(&process_information()?)
        .ok_or_else(|| Error::unexpected("the list of programs has another form"))?;
    // The place of the start time is not in Microsoft's documentation, so the app looks at itself.
    // SAFETY: this handle always means the own process, and nobody has to close it.
    let started = start_time(unsafe { GetCurrentProcess() })?;
    let own = std::process::id();
    if !programs.iter().any(|p| p.id == own && p.started == started) {
        return Err(Error::unexpected("the list of programs is not complete"));
    }
    Ok(programs)
}

/// The answer of Windows, and the address where it was. The texts in it are named by addresses.
struct Information {
    /// Numbers of 8 bytes, because Windows wants the buffer at such an address.
    buffer: Vec<u64>,
}

fn process_information() -> Result<Information> {
    let mut size = 512 * 1024;
    loop {
        let mut buffer = vec![0_u64; size / 8];
        let mut needed = 0;
        // SAFETY: the buffer is as long as the function is told, and lives until after the call.
        let status = unsafe {
            NtQuerySystemInformation(
                SystemProcessInformation,
                buffer.as_mut_ptr().cast(),
                (buffer.len() * 8) as u32,
                &mut needed,
            )
        };
        if status == STATUS_INFO_LENGTH_MISMATCH && size < 256 * 1024 * 1024 {
            // New programs may have started until the next call.
            size = (size * 2).max(needed as usize + 64 * 1024);
            continue;
        }
        status.ok().map_err(failed("list the programs"))?;
        return Ok(Information { buffer });
    }
}

impl Information {
    fn bytes<const N: usize>(&self, at: usize) -> Option<[u8; N]> {
        let mut bytes = [0; N];
        for (i, byte) in bytes.iter_mut().enumerate() {
            let at = at.checked_add(i)?;
            *byte = self.buffer.get(at / 8)?.to_ne_bytes()[at % 8];
        }
        Some(bytes)
    }

    fn u16(&self, at: usize) -> Option<u16> {
        self.bytes(at).map(u16::from_ne_bytes)
    }

    fn u32(&self, at: usize) -> Option<u32> {
        self.bytes(at).map(u32::from_ne_bytes)
    }

    fn u64(&self, at: usize) -> Option<u64> {
        self.bytes(at).map(u64::from_ne_bytes)
    }

    fn text(&self, at: usize) -> Option<String> {
        let length = usize::from(self.u16(at + offset_of!(UNICODE_STRING, Length))?) / 2;
        if length == 0 {
            return Some(String::new());
        }
        let address = self.u64(at + offset_of!(UNICODE_STRING, Buffer))? as usize;
        let start = address.checked_sub(self.buffer.as_ptr() as usize)?;
        let units: Option<Vec<u16>> = (0..length).map(|i| self.u16(start + i * 2)).collect();
        Some(String::from_utf16_lossy(&units?))
    }
}

/// The start time is the fourth number of 8 bytes in the part that Microsoft calls reserved.
const STARTED: usize = offset_of!(SYSTEM_PROCESS_INFORMATION, Reserved1) + 24;
/// The ID of the program that started this one.
const PARENT: usize = offset_of!(SYSTEM_PROCESS_INFORMATION, Reserved2);

/// Nothing if the answer does not have the expected form.
fn parse(information: &Information) -> Option<Vec<Seen>> {
    let mut programs = Vec::new();
    let mut at = 0;
    loop {
        let field = |offset: usize| at + offset;
        let id = information.u64(field(offset_of!(
            SYSTEM_PROCESS_INFORMATION,
            UniqueProcessId
        )))?;
        programs.push(Seen {
            id: id.try_into().ok()?,
            parent: information.u64(field(PARENT))?.try_into().ok()?,
            session: information.u32(field(offset_of!(SYSTEM_PROCESS_INFORMATION, SessionId)))?,
            started: information.u64(field(STARTED))?,
            name: information.text(field(offset_of!(SYSTEM_PROCESS_INFORMATION, ImageName)))?,
        });
        match information.u32(field(offset_of!(
            SYSTEM_PROCESS_INFORMATION,
            NextEntryOffset
        )))? {
            0 => break,
            next => at += next as usize,
        }
    }
    // 0 is no program. Windows counts there the time in which nothing runs.
    programs.retain(|p| p.id != 0);
    Some(programs)
}

fn own_session() -> Result<u32> {
    let mut session = 0;
    // SAFETY: the function writes one number.
    unsafe { ProcessIdToSessionId(std::process::id(), &mut session) }
        .map_err(failed("ProcessIdToSessionId"))?;
    Ok(session)
}

// One program

/// Nothing if no program has this ID any more.
pub(super) fn open(id: u32, rights: PROCESS_ACCESS_RIGHTS) -> Result<Option<Handle>> {
    // SAFETY: the function only takes numbers. The handle that it returns is ours.
    match unsafe { OpenProcess(rights, false, id) } {
        Ok(handle) => Ok(Some(Handle(handle))),
        Err(error) if number(error.code()) == ERROR_INVALID_PARAMETER.0 as i32 => Ok(None),
        Err(error) => Err(failed("OpenProcess")(error)),
    }
}

fn is_denied(error: &Error) -> bool {
    error.os_code() == Some(ERROR_ACCESS_DENIED.0 as i32)
}

fn start_time(program: HANDLE) -> Result<u64> {
    let mut started = FILETIME::default();
    let mut other = [FILETIME::default(); 3];
    let [ended, kernel, user] = &mut other;
    // SAFETY: the function writes four times into variables that live until after the call.
    unsafe { GetProcessTimes(program, &mut started, ended, kernel, user) }
        .map_err(failed("GetProcessTimes"))?;
    Ok(u64::from(started.dwHighDateTime) << 32 | u64::from(started.dwLowDateTime))
}

/// The program's file, if Windows names it.
pub(super) fn file_of(program: &Handle) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    // The longest path that Windows allows.
    let mut path = vec![0_u16; 32768];
    let mut length = path.len() as u32;
    // SAFETY: the buffer is as long as the function is told.
    unsafe {
        QueryFullProcessImageNameW(
            program.0,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut length,
        )
    }
    .ok()?;
    let path = path.get(..length as usize)?;
    Some(std::ffi::OsString::from_wide(path).into())
}

fn has_ended(program: &Handle) -> bool {
    // SAFETY: the handle is open and was opened with the right to wait. The call returns at once.
    unsafe { WaitForSingleObject(program.0, 0) == WAIT_OBJECT_0 }
}

/// Windows stops with a blue screen when such a program ends.
fn is_critical(program: &Handle) -> Result<bool> {
    let mut critical = 0_u32;
    let mut written = 0;
    // SAFETY: the function writes one number, and is told its size.
    let status = unsafe {
        NtQueryInformationProcess(
            program.0,
            ProcessBreakOnTermination,
            (&raw mut critical).cast(),
            size_of::<u32>() as u32,
            &mut written,
        )
    };
    match status {
        // Wine does not know the question, and has no such programs.
        STATUS_NOT_IMPLEMENTED | STATUS_INVALID_INFO_CLASS => Ok(false),
        status => status
            .ok()
            .map(|()| critical != 0)
            .map_err(failed("NtQueryInformationProcess")),
    }
}

// Windows on the screen

/// The windows that belong to no other window, also the hidden ones, each with its program.
pub(super) fn top_windows() -> Vec<(HWND, u32)> {
    unsafe extern "system" fn note(window: HWND, list: LPARAM) -> BOOL {
        // SAFETY: `EnumWindows` passes on the address of the list below, which nobody else uses
        // during that call.
        let list = unsafe { &mut *(list.0 as *mut Vec<(HWND, u32)>) };
        // SAFETY: Windows checks whether the window still exists.
        let owned = unsafe { GetWindow(window, GW_OWNER) }.is_ok();
        if !owned && let Some(program) = program_of(window) {
            list.push((window, program));
        }
        true.into()
    }
    let mut list = Vec::new();
    // SAFETY: `note` gets the address of `list` only during this call. An error means that this
    // session has no windows.
    let _ = unsafe { EnumWindows(Some(note), LPARAM(&raw mut list as isize)) };
    list
}

pub(super) fn program_of(window: HWND) -> Option<u32> {
    let mut program = 0;
    // SAFETY: the function writes one number, and checks whether the window still exists.
    let thread = unsafe { GetWindowThreadProcessId(window, Some(&mut program)) };
    (thread != 0 && program != 0).then_some(program)
}

fn title(window: HWND) -> Option<String> {
    let mut text = [0_u16; 512];
    // SAFETY: the function gets the buffer with its length, and checks whether the window exists.
    let length = unsafe { GetWindowTextW(window, &mut text) };
    let text = String::from_utf16_lossy(text.get(..length.try_into().ok()?)?);
    (!text.trim().is_empty()).then_some(text)
}

/// The program that shows the desktop and the taskbar.
pub(super) fn shell() -> Option<u32> {
    // SAFETY: the function takes nothing. Without a desktop it returns no window.
    program_of(unsafe { GetShellWindow() })
}

/// The visible windows of these programs that the user could close now. For a window that waits for a
/// question in front of it, this is the question.
fn windows_to_close(programs: &[u32]) -> Vec<HWND> {
    let own = top_windows()
        .into_iter()
        .filter(|(_, program)| programs.contains(program));
    own.filter_map(|(window, _)| {
        // SAFETY: these functions only read, and check whether the window still exists.
        unsafe {
            if !IsWindowVisible(window).as_bool() {
                None
            } else if IsWindowEnabled(window).as_bool() {
                Some(window)
            } else {
                let front = GetWindow(window, GW_ENABLEDPOPUP).ok()?;
                (front != window && IsWindowVisible(front).as_bool()).then_some(front)
            }
        }
    })
    .collect()
}

/// Sends Windows' normal close message to all windows of these programs, as the X in the corner of
/// a window does. Says whether there was any window.
pub(super) fn ask_to_close(programs: &[u32]) -> bool {
    let mut reached = false;
    for (window, program) in top_windows() {
        if programs.contains(&program) {
            reached = true;
            for (message, detail) in [(WM_SYSCOMMAND, SC_CLOSE as usize), (WM_CLOSE, 0)] {
                // SAFETY: the message carries no address. It is put into the queue of the window,
                // so the call does not wait for the program.
                let _ = unsafe { PostMessageW(Some(window), message, WPARAM(detail), LPARAM(0)) };
            }
        }
    }
    reached
}

// Closing

/// Programs, such as those of a launcher, and everything that they have started.
pub(super) struct Family<'a> {
    /// Whether a program is meant itself, and not only because one of the others has started it.
    is_own: &'a dyn Fn(&Seen) -> bool,
    /// Whether the programs that they have started are members too.
    takes_started: bool,
    session: u32,
    members: Vec<Member>,
}

struct Member {
    seen: Seen,
    state: State,
}

enum State {
    /// As long as the app holds it, no other program gets its ID, also after it has ended.
    Held(Handle),
    /// It had ended before the app could hold it, at this time or earlier. A child that started later
    /// belongs to another program that has got the ID.
    Ended(u64),
}

impl Member {
    fn runs(&self) -> bool {
        matches!(&self.state, State::Held(handle) if !has_ended(handle))
    }

    fn could_have_started(&self, child: &Seen) -> bool {
        let in_time = match self.state {
            State::Held(_) => true,
            State::Ended(at) => child.started <= at,
        };
        in_time && could_be_parent(&self.seen, child)
    }
}

impl<'a> Family<'a> {
    fn new(is_own: &'a dyn Fn(&Seen) -> bool) -> Result<Self> {
        Ok(Self {
            is_own,
            takes_started: true,
            session: own_session()?,
            members: Vec::new(),
        })
    }

    /// Looks for new members. A launcher can start another program while it closes.
    ///
    /// Fails with `RunsAsAdministrator` if there is one that the app may not end.
    pub(super) fn update(&mut self) -> Result<()> {
        let all = look()?;
        // The app may have been started by the launcher, and the desktop by a program of it. What
        // these two have started does not belong to the launcher either.
        let spared = [Some(std::process::id()), shell()];
        loop {
            let new = all.iter().find(|seen| {
                seen.session == self.session
                    && !spared.contains(&Some(seen.id))
                    && !self.members.iter().any(|m| m.seen.is(seen))
                    && ((self.is_own)(seen) || self.takes_started && self.has_started(seen, &all))
            });
            let Some(new) = new else {
                return Ok(());
            };
            self.members.push(Member {
                state: match hold(new)? {
                    Some(handle) => State::Held(handle),
                    None => State::Ended(now()),
                },
                seen: new.clone(),
            });
        }
    }

    /// The ID of the parent can be old: if another program has it now, that one counts, and only if
    /// it is older than the child.
    fn has_started(&self, child: &Seen, all: &[Seen]) -> bool {
        match all.iter().find(|p| could_be_parent(p, child)) {
            Some(parent) => self.members.iter().any(|m| m.seen.is(parent)),
            None => self.members.iter().any(|m| m.could_have_started(child)),
        }
    }

    /// The launcher's own programs, without what they have started.
    pub(super) fn launcher(&self) -> Vec<u32> {
        let own = self
            .members
            .iter()
            .filter(|m| m.runs() && (self.is_own)(&m.seen));
        own.map(|m| m.seen.id).collect()
    }

    pub(super) fn running(&self) -> Vec<u32> {
        let running = self.members.iter().filter(|m| m.runs());
        running.map(|m| m.seen.id).collect()
    }

    /// Whether all have ended before the time was over.
    pub(super) fn wait(&mut self, at_most: Duration) -> Result<bool> {
        self.until_ended(at_most, |_| {})
    }

    fn end(&mut self) -> Result<()> {
        // The oldest first, so that a launcher does not start its helpers again.
        let ended = self.until_ended(PATIENCE, |family| {
            family.members.sort_by_key(|m| m.seen.started);
            for member in family.members.iter().filter(|m| m.runs()) {
                if let State::Held(handle) = &member.state {
                    // SAFETY: the handle was opened with this right, and it can only mean the
                    // program that `hold` has checked. A program that is ending anyway refuses,
                    // so the result says nothing. The caller looks whether it has ended.
                    let _ = unsafe { TerminateProcess(handle.0, 1) };
                }
            }
        })?;
        if ended {
            return Ok(());
        }
        let left = self.members.iter().filter(|m| m.runs());
        Err(Problem::did_not_close(left.map(|m| m.seen.name.clone())).into())
    }

    fn until_ended(&mut self, at_most: Duration, each_time: impl Fn(&mut Self)) -> Result<bool> {
        let end = Instant::now() + at_most;
        loop {
            self.update()?;
            if self.running().is_empty() {
                return Ok(true);
            }
            if Instant::now() >= end {
                return Ok(false);
            }
            each_time(self);
            std::thread::sleep(PAUSE);
        }
    }
}

/// Whether the recipe or the app names this program as one of the launcher.
fn is_named(seen: &Seen, close: &Close) -> bool {
    let program = seen.describe(seen.session);
    belongs_to(&program, &close.names, &close.folder, || {
        file_of(&look_into(seen)?)
    })
}

/// Opens a program to read from it. Another one can have the ID by now, and then this is nothing.
fn look_into(seen: &Seen) -> Option<Handle> {
    let program = open(seen.id, PROCESS_QUERY_LIMITED_INFORMATION).ok()??;
    (start_time(program.0).ok()? == seen.started).then_some(program)
}

/// Ends the programs of this Windows user that `is_own` picks. What they have started stays.
pub(super) fn end(is_own: impl Fn(&Handle) -> bool) -> Result<()> {
    let is_own = |seen: &Seen| look_into(seen).is_some_and(|program| is_own(&program));
    let mut family = Family::new(&is_own)?;
    family.takes_started = false;
    family.end()
}

fn could_be_parent(parent: &Seen, child: &Seen) -> bool {
    parent.id == child.parent && parent.started <= child.started
}

/// In the form of the start times.
fn now() -> u64 {
    // SAFETY: the function takes nothing.
    let now = unsafe { GetSystemTimePreciseAsFileTime() };
    u64::from(now.dwHighDateTime) << 32 | u64::from(now.dwLowDateTime)
}

/// Holds a program with the right to end it. Nothing if it has ended in the meantime, also if a new
/// program has its ID. Fails if the app cannot or may not end it, because then it still runs.
fn hold(seen: &Seen) -> Result<Option<Handle>> {
    let rights = PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE;
    let handle = match open(seen.id, rights) {
        Ok(Some(handle)) => handle,
        Ok(None) => return Ok(None),
        Err(error) if is_denied(&error) => {
            // Even an administrator may not end the programs that Windows protects.
            let problem = match Windows.is_elevated() {
                true => Problem::did_not_close([seen.name.clone()]),
                false => Problem::RunsAsAdministrator,
            };
            return Err(problem.into());
        }
        Err(error) => return Err(error),
    };
    if start_time(handle.0)? != seen.started || has_ended(&handle) {
        return Ok(None);
    }
    match is_critical(&handle)? {
        true => Err(Problem::did_not_close([seen.name.clone()]).into()),
        false => Ok(Some(handle)),
    }
}

impl Programs for Windows {
    fn programs(&self) -> Result<Vec<Program>> {
        let session = own_session()?;
        Ok(look()?.iter().map(|p| p.describe(session)).collect())
    }

    fn program_file(&self, id: u32) -> Option<PathBuf> {
        file_of(&open(id, PROCESS_QUERY_LIMITED_INFORMATION).ok()??)
    }

    fn window_title(&self, id: u32) -> Option<String> {
        let own = top_windows()
            .into_iter()
            .filter(|(_, program)| *program == id);
        // SAFETY: the function only reads, and checks whether the window still exists.
        let visible = own.filter(|(window, _)| unsafe { IsWindowVisible(*window) }.as_bool());
        visible.map(|(window, _)| window).find_map(title)
    }

    fn needs_administrator_to_end(&self, id: u32) -> bool {
        !self.is_elevated() && open(id, PROCESS_TERMINATE).is_err_and(|error| is_denied(&error))
    }

    fn close(&self, close: &Close) -> Result<()> {
        let is_own = |seen: &Seen| is_named(seen, close);
        let mut family = Family::new(&is_own)?;
        family.update()?;
        if family.running().is_empty() {
            return Ok(());
        }
        let ended = match &close.method {
            CloseMethod::End => false,
            CloseMethod::Ask { quit } => {
                // If the launcher's own command cannot be started, its windows are asked.
                let quits = quit.as_ref().is_some_and(|quit| self.start(quit).is_ok());
                (!quits && ask_visible(&mut family)?)
                    || ((quits || ask_twice(&family)) && family.wait(PATIENCE)?)
            }
            CloseMethod::AltF4 { open } => super::electron::close(&mut family, open)?,
        };
        if ended { Ok(()) } else { family.end() }
    }

    fn start(&self, start: &Start) -> Result<()> {
        super::launch::start(start)
    }
}

/// Asks each visible window once, also those that appear meanwhile. Says whether the programs have
/// ended. Without a visible window it returns at once.
fn ask_visible(family: &mut Family<'_>) -> Result<bool> {
    let end = Instant::now() + VISIBLE_FIRST;
    let mut asked = Vec::new();
    loop {
        family.update()?;
        let running = family.running();
        if running.is_empty() {
            return Ok(true);
        }
        for window in windows_to_close(&running) {
            if !asked.contains(&window) {
                // SAFETY: the message carries no address, and the call does not wait for the program.
                let _ = unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
                asked.push(window);
            }
        }
        if asked.is_empty() || Instant::now() >= end {
            return Ok(false);
        }
        std::thread::sleep(PAUSE);
    }
}

/// Reaches the programs that have only an icon next to the clock, and those that did not close.
fn ask_twice(family: &Family<'_>) -> bool {
    let first = ask_to_close(&family.running());
    std::thread::sleep(SECOND_MESSAGE);
    ask_to_close(&family.running()) || first
}

#[cfg(test)]
mod tests {
    use ::windows::Win32::System::Threading::GetProcessId;

    use super::*;

    fn seen(id: u32, parent: u32, started: u64) -> Seen {
        Seen {
            id,
            parent,
            session: 1,
            started,
            name: String::new(),
        }
    }

    /// Whether a child counts, if this launcher ended at the time 200 and `all` still runs.
    fn counts(launcher: &Seen, child: &Seen, all: &[Seen]) -> bool {
        let family = Family {
            is_own: &|_| false,
            takes_started: true,
            session: 1,
            members: vec![Member {
                seen: launcher.clone(),
                state: State::Ended(200),
            }],
        };
        family.has_started(child, all)
    }

    #[test]
    fn a_child_is_younger_than_its_parent() {
        let launcher = seen(8, 4, 100);
        let family = [launcher.clone()];
        assert!(counts(&launcher, &seen(12, 8, 150), &family));
        // It was started by an earlier program with the ID 8.
        assert!(!counts(&launcher, &seen(12, 8, 50), &family));
        // The launcher has ended, and its child runs on.
        assert!(counts(&launcher, &seen(12, 8, 150), &[]));
    }

    #[test]
    fn a_new_program_with_an_old_id_has_children_of_its_own() {
        let launcher = seen(8, 4, 100);
        let new = [seen(8, 4, 220)];
        assert!(!counts(&launcher, &seen(12, 8, 250), &new));
        // The new program has ended as well.
        assert!(!counts(&launcher, &seen(12, 8, 250), &[]));
        // This one is from the time before.
        assert!(counts(&launcher, &seen(12, 8, 150), &new));
    }

    #[test]
    fn a_program_that_got_the_id_of_another_one_is_not_held() {
        let own = std::process::id();
        let all = look().unwrap();
        let program = all.iter().find(|p| p.id == own).unwrap();
        assert!(hold(program).unwrap().is_some());
        let older = Seen {
            started: program.started - 1,
            ..program.clone()
        };
        assert!(hold(&older).unwrap().is_none());
    }

    #[test]
    fn only_the_program_that_is_meant_ends() {
        use std::process::{Child, Command, Stdio};
        // The inner one waits until somebody writes to it, and the outer one waits for the inner one.
        let start = || {
            let mut program = Command::new("cmd.exe");
            program.args(["/c", "cmd.exe /c set /p answer="]);
            let program = program.stdin(Stdio::piped()).stdout(Stdio::null());
            program.spawn().unwrap()
        };
        let runs = |program: &mut Child| program.try_wait().unwrap().is_none();
        let [mut meant, mut other] = [start(), start()];
        let id = meant.id();
        let begin = Instant::now();
        let started = loop {
            let all = look().unwrap();
            if let Some(started) = all.into_iter().find(|p| p.parent == id) {
                break hold(&started).unwrap().unwrap();
            }
            assert!(begin.elapsed() < 4 * PATIENCE);
            std::thread::sleep(PAUSE);
        };
        // SAFETY: the handle is open.
        end(|program| unsafe { GetProcessId(program.0) } == id).unwrap();
        assert!(!runs(&mut meant));
        assert!(!has_ended(&started), "what it has started stays");
        assert!(runs(&mut other), "another one with the same name stays");
        // Both read the end of their input now and end.
        for mut program in [meant, other] {
            drop(program.stdin.take());
            program.wait().unwrap();
        }
    }

    #[test]
    fn an_answer_that_ends_too_early_is_refused() {
        let mut information = process_information().unwrap();
        assert!(parse(&information).is_some());
        information.buffer.truncate(20);
        assert!(parse(&information).is_none());
    }
}
