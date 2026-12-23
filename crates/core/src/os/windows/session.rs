//! The Windows user, their rights, the screen, and the lock for the time of a job.

use std::time::Duration;

use ::windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HLOCAL, LocalFree};
use ::windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use ::windows::Win32::Security::{
    GetTokenInformation, TOKEN_ACCESS_MASK, TOKEN_DUPLICATE, TOKEN_ELEVATION, TOKEN_ELEVATION_TYPE,
    TOKEN_INFORMATION_CLASS, TOKEN_QUERY, TOKEN_USER, TokenElevation, TokenElevationType,
    TokenElevationTypeFull, TokenElevationTypeLimited, TokenUser,
};
use ::windows::Win32::System::Power::{
    PowerCreateRequest, PowerRequestSystemRequired, PowerSetRequest,
};
use ::windows::Win32::System::RemoteDesktop::{
    WTS_CURRENT_SESSION, WTSFreeMemory, WTSINFOEXW, WTSQuerySessionInformationW, WTSSessionInfoEx,
    WTSUserName,
};
use ::windows::Win32::System::SystemInformation::GetTickCount;
use ::windows::Win32::System::Threading::{
    CreateMutexW, GetCurrentProcess, OpenProcessToken, POWER_REQUEST_CONTEXT_SIMPLE_STRING,
    PROCESS_QUERY_LIMITED_INFORMATION, REASON_CONTEXT, REASON_CONTEXT_0,
};
use ::windows::Win32::System::WindowsProgramming::GetUserNameW;
use ::windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use ::windows::Win32::UI::Shell::{
    QUNS_BUSY, QUNS_NOT_PRESENT, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
    SHQueryUserNotificationState,
};
use ::windows::core::PWSTR;

use super::process::open;
use super::{Handle, Wide, Windows, failed};
use crate::error::{Error, Result};
use crate::os::{JobGuard, Screen, Session};

/// The rights of a program and the user behind it.
pub(super) struct Token(Handle);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Elevation {
    /// Windows never asks this user: a normal account, or one that always has all rights.
    Never,
    /// The normal rights of an administrator.
    Normal,
    /// An administrator after Windows has asked.
    Raised,
}

impl Token {
    pub(super) fn own() -> Result<Self> {
        Self::own_with(TOKEN_QUERY)
    }

    pub(super) fn own_with(rights: TOKEN_ACCESS_MASK) -> Result<Self> {
        // SAFETY: this handle always means the own process, and nobody has to close it.
        Self::open(unsafe { GetCurrentProcess() }, rights)
    }

    pub(super) fn of(program: u32) -> Result<Self> {
        let program = open(program, PROCESS_QUERY_LIMITED_INFORMATION)?
            .ok_or_else(|| Error::unexpected("the program has ended"))?;
        Self::open(program.0, TOKEN_QUERY | TOKEN_DUPLICATE)
    }

    fn open(program: HANDLE, rights: TOKEN_ACCESS_MASK) -> Result<Self> {
        let mut token = HANDLE::default();
        // SAFETY: the handle of the program is open, and the function writes one handle, which is
        // ours.
        unsafe { OpenProcessToken(program, rights, &mut token) }
            .map_err(failed("OpenProcessToken"))?;
        Ok(Self(Handle(token)))
    }

    pub(super) fn handle(&self) -> &Handle {
        &self.0
    }

    /// One answer of fixed size. `T` has to be the type that belongs to `what`.
    fn ask<T: Default>(&self, what: TOKEN_INFORMATION_CLASS) -> Result<T> {
        let mut answer = T::default();
        let size = size_of::<T>() as u32;
        let mut written = 0;
        // SAFETY: the function writes at most `size` bytes into the answer. Both types that are
        // used here consist of one number, so any bytes are valid.
        unsafe {
            GetTokenInformation(
                self.0.0,
                what,
                Some((&raw mut answer).cast()),
                size,
                &mut written,
            )
        }
        .map_err(failed("GetTokenInformation"))?;
        Ok(answer)
    }

    pub(super) fn is_elevated(&self) -> Result<bool> {
        let answer: TOKEN_ELEVATION = self.ask(TokenElevation)?;
        Ok(answer.TokenIsElevated != 0)
    }

    pub(super) fn elevation(&self) -> Result<Elevation> {
        let answer: TOKEN_ELEVATION_TYPE = self.ask(TokenElevationType)?;
        Ok(match answer {
            _ if answer == TokenElevationTypeFull => Elevation::Raised,
            _ if answer == TokenElevationTypeLimited => Elevation::Normal,
            _ => Elevation::Never,
        })
    }

    /// The ID of the user, such as `S-1-5-21-...`.
    pub(super) fn user(&self) -> Result<String> {
        let mut size = 0;
        // SAFETY: without a buffer, the function only says how long it has to be. It counts that as
        // an error.
        let _ = unsafe { GetTokenInformation(self.0.0, TokenUser, None, 0, &mut size) };
        // Numbers of 8 bytes, because the answer begins with an address.
        let mut answer = vec![0_u64; (size as usize).max(size_of::<TOKEN_USER>()).div_ceil(8)];
        // SAFETY: the buffer has the length that Windows has asked for.
        unsafe {
            GetTokenInformation(
                self.0.0,
                TokenUser,
                Some(answer.as_mut_ptr().cast()),
                (answer.len() * 8) as u32,
                &mut size,
            )
        }
        .map_err(failed("GetTokenInformation"))?;
        let mut text = PWSTR::null();
        // SAFETY: the answer begins with a `TOKEN_USER`, whose address points into the same buffer.
        // The text is copied before it is freed.
        unsafe {
            let user = &*answer.as_ptr().cast::<TOKEN_USER>();
            ConvertSidToStringSidW(user.User.Sid, &mut text)
                .map_err(failed("ConvertSidToStringSid"))?;
            let id = text.to_string();
            LocalFree(Some(HLOCAL(text.0.cast())));
            id.map_err(|_| Error::unexpected("the ID of the user is not valid text"))
        }
    }
}

/// Whether somebody else than the app's own user has signed in to this session. Nobody signs in to
/// the session of the services.
pub(super) fn is_another_user_signed_in() -> Result<bool> {
    let mut name = PWSTR::null();
    let mut size = 0;
    // SAFETY: Windows returns a text with a zero at its end, which the app has to free. It is copied
    // before that.
    let signed_in = unsafe {
        WTSQuerySessionInformationW(None, WTS_CURRENT_SESSION, WTSUserName, &mut name, &mut size)
            .map_err(failed("WTSQuerySessionInformation"))?;
        let copy = name.to_string();
        WTSFreeMemory(name.0.cast());
        copy.map_err(|_| Error::unexpected("the name of the user is not valid text"))?
    };
    // The longest name that Windows allows, with the zero at the end.
    let mut own = [0_u16; 257];
    let mut length = own.len() as u32;
    // SAFETY: the buffer is as long as the function is told. It counts the zero as well.
    unsafe { GetUserNameW(Some(PWSTR(own.as_mut_ptr())), &mut length) }
        .map_err(failed("GetUserName"))?;
    let own = String::from_utf16_lossy(&own[..(length as usize).saturating_sub(1)]);
    Ok(!signed_in.is_empty() && signed_in.to_lowercase() != own.to_lowercase())
}

impl Session for Windows {
    fn screen(&self) -> Screen {
        if is_locked() {
            return Screen::Locked;
        }
        // SAFETY: the function takes nothing and returns a number.
        match unsafe { SHQueryUserNotificationState() } {
            // A screen saver, or another user has the screen.
            Ok(QUNS_NOT_PRESENT) => Screen::Locked,
            Ok(QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE) => Screen::Full,
            _ => Screen::Normal,
        }
    }

    fn idle_for(&self) -> Duration {
        let mut last = LASTINPUTINFO {
            cbSize: size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        // SAFETY: the function writes one number into a structure whose size is right.
        if !unsafe { GetLastInputInfo(&mut last) }.as_bool() {
            return Duration::ZERO;
        }
        // SAFETY: the function takes nothing. Both numbers start again at 0 after 49 days.
        let now = unsafe { GetTickCount() };
        Duration::from_millis(now.wrapping_sub(last.dwTime).into())
    }

    fn user_id(&self) -> Result<String> {
        Token::own()?.user()
    }

    fn is_elevated(&self) -> bool {
        Token::own()
            .and_then(|own| own.is_elevated())
            .unwrap_or(false)
    }

    fn can_elevate(&self) -> bool {
        let kind = Token::own().and_then(|own| own.elevation());
        self.is_elevated() || kind.is_ok_and(|kind| kind == Elevation::Normal)
    }

    fn restart_as_administrator(&self, args: &[String]) -> Result<()> {
        super::restart::restart_as_administrator(args)
    }

    fn begin_job(&self) -> Result<Option<Box<dyn JobGuard>>> {
        let lock = begin(r"Global\RASwitcher-job")?;
        Ok(lock.map(|job| Box::new(job) as Box<dyn JobGuard>))
    }
}

struct Job {
    /// The name in Windows is the lock. It is gone as soon as nobody holds a handle to it, also
    /// after a crash, and the guard may move to another thread.
    _lock: Handle,
    /// The PC could still go to sleep if this did not work. The job is safe without it.
    _awake: Option<Handle>,
}

impl JobGuard for Job {}

fn begin(name: &str) -> Result<Option<Job>> {
    let name = Wide::new(name)?;
    // SAFETY: the name lives until after the call, and the handle is ours. Nothing is called before
    // the error number is read.
    let (lock, exists) = unsafe {
        let lock = CreateMutexW(None, false, name.ptr());
        (lock, GetLastError() == ERROR_ALREADY_EXISTS)
    };
    let lock = Handle(lock.map_err(failed("CreateMutex"))?);
    if exists {
        return Ok(None);
    }
    Ok(Some(Job {
        _lock: lock,
        _awake: stay_awake().ok(),
    }))
}

/// The PC does not go to sleep by itself until the handle is closed. The screen still turns off.
fn stay_awake() -> Result<Handle> {
    let mut reason = Wide::new("An account is being switched")?;
    let context = REASON_CONTEXT {
        // `POWER_REQUEST_CONTEXT_VERSION`
        Version: 0,
        Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
        Reason: REASON_CONTEXT_0 {
            SimpleReasonString: reason.ptr_mut(),
        },
    };
    // SAFETY: the text lives until after the call, and the flag says that the reason is a text.
    let request = unsafe { PowerCreateRequest(&context) }.map_err(failed("PowerCreateRequest"))?;
    let request = Handle(request);
    // SAFETY: the handle is open.
    unsafe { PowerSetRequest(request.0, PowerRequestSystemRequired) }
        .map_err(failed("PowerSetRequest"))?;
    Ok(request)
}

fn is_locked() -> bool {
    /// `WTS_SESSIONSTATE_LOCK`
    const LOCKED: i32 = 0;
    let mut answer = PWSTR::null();
    let mut size = 0;
    // SAFETY: Windows returns a buffer that the app has to free. It is read only if it is long
    // enough for the structure, and the level says which form that has.
    unsafe {
        let asked = WTSQuerySessionInformationW(
            None,
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            &mut answer,
            &mut size,
        );
        if asked.is_err() || answer.is_null() {
            return false;
        }
        let long_enough = size as usize >= size_of::<WTSINFOEXW>();
        let locked = long_enough && {
            let info = answer.0.cast::<WTSINFOEXW>().read_unaligned();
            info.Level == 1 && info.Data.WTSInfoExLevel1.SessionFlags == LOCKED
        };
        WTSFreeMemory(answer.0.cast());
        locked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_test_runs_for_the_user_who_is_signed_in() {
        assert!(!is_another_user_signed_in().unwrap());
    }

    #[test]
    fn only_one_copy_can_hold_the_lock_and_dropping_gives_it_back() {
        // Not the real name, because the app could run on this PC.
        let name = format!(r"Global\RASwitcher-test-job-{}", std::process::id());
        let first = begin(&name).unwrap().unwrap();
        assert!(begin(&name).unwrap().is_none());
        // The job may end on another thread than the one where it began.
        std::thread::spawn(move || drop(first)).join().unwrap();
        assert!(begin(&name).unwrap().is_some());
    }
}
