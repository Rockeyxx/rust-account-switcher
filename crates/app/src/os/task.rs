//! Windows Task Scheduler setup for the daily Steam login check.
//!
//! Building the task XML, parsing what Windows returns, and deciding whether the task needs an
//! update all work without Windows APIs so they are tested on Linux.

use std::fmt;

use super::toast::{escape_xml_attr, escape_xml_text};

/// Prefix of the task name. The Windows user's SID follows it so users on one PC do not collide.
pub const TASK_NAME_PREFIX: &str = "RASwitcher login check";
/// Start option passed to `raswitcher.exe` by the scheduled task.
pub const DAILY_ARGUMENT: &str = "--daily";
/// Local start time of the first run each day.
pub const START_BOUNDARY: &str = "2026-01-01T12:00:00";
/// Runs every 4 hours over a 9-hour window so it fires at 12:00, 16:00, and 20:00 local time.
pub const REPETITION_INTERVAL: &str = "PT4H";
pub const REPETITION_DURATION: &str = "PT9H";
/// No execution time limit, because "While you're away" waits up to 23 hours.
pub const EXECUTION_TIME_LIMIT: &str = "PT0S";
/// Normal process priority (5). Task Scheduler's default (7) is below normal, and "While you're
/// away" starts Steam, so Steam and games started from it would inherit the lower priority.
pub const TASK_PRIORITY: u32 = 5;

/// Defaults from Microsoft's Task Scheduler 1.2 XML schema. Windows omits fields from
/// `IRegisteredTask::Xml()` when they equal their schema default.
const DEFAULT_ENABLED: bool = true;
const DEFAULT_TRIGGER_ENABLED: bool = true;
const DEFAULT_DAYS_INTERVAL: u32 = 1;
const DEFAULT_STOP_AT_DURATION_END: bool = false;
const DEFAULT_RUN_LEVEL: &str = "LeastPrivilege";
const DEFAULT_MULTIPLE_INSTANCES: &str = "IgnoreNew";
const DEFAULT_DISALLOW_ON_BATTERIES: bool = true;
const DEFAULT_STOP_ON_BATTERIES: bool = true;
const DEFAULT_START_WHEN_AVAILABLE: bool = false;
const DEFAULT_RUN_ONLY_IF_NETWORK: bool = false;
const DEFAULT_RUN_ONLY_IF_IDLE: bool = false;
const DEFAULT_EXECUTION_TIME_LIMIT: &str = "PT72H";
const DEFAULT_PRIORITY: u32 = 7;

/// The task exists only while a Steam account is saved and either the warning or automatic
/// renewal is on.
pub fn should_have_daily_task(has_steam_account: bool, warn: bool, renew_away: bool) -> bool {
    has_steam_account && (warn || renew_away)
}

/// Validates a Windows SID string (such as `S-1-5-21-1000`).
pub fn is_valid_sid(sid: &str) -> bool {
    let mut parts = sid.split('-');
    if parts.next() != Some("S") {
        return false;
    }
    let mut count = 0;
    for part in parts {
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        count += 1;
    }
    count >= 2
}

/// Returns the per-user task name for the daily check.
pub fn task_name(user_sid: &str) -> Result<String, TaskError> {
    if !is_valid_sid(user_sid) {
        return Err(TaskError::InvalidSid);
    }
    Ok(format!("{TASK_NAME_PREFIX} {user_sid}"))
}

/// Desired definition of the scheduled task.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskConfig {
    pub name: String,
    pub user_sid: String,
    pub exe_path: String,
    pub arguments: String,
}

/// Fields read back from an existing task XML (and COM `Enabled()` flag).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaskSnapshot {
    pub enabled: Option<bool>,
    pub command: Option<String>,
    pub arguments: Option<String>,
    pub user_id: Option<String>,
    pub logon_type: Option<String>,
    pub run_level: Option<String>,
    pub start_boundary: Option<String>,
    pub days_interval: Option<u32>,
    pub repetition_interval: Option<String>,
    pub repetition_duration: Option<String>,
    pub stop_at_duration_end: Option<bool>,
    pub trigger_enabled: Option<bool>,
    pub trigger_count: usize,
    pub action_count: usize,
    pub multiple_instances: Option<String>,
    pub disallow_on_batteries: Option<bool>,
    pub stop_on_batteries: Option<bool>,
    pub start_when_available: Option<bool>,
    pub run_only_if_network: Option<bool>,
    pub run_only_if_idle: Option<bool>,
    pub execution_time_limit: Option<String>,
    pub priority: Option<u32>,
}

/// Action required to make the scheduled task match what the app wants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskAction {
    Keep,
    Register,
    Remove,
}

/// Failure when building, reading, registering, or removing the daily task.
/// Contains no task name, user SID, or file path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskError {
    InvalidSid,
    InvalidConfig,
    ExePath,
    Windows { hresult: i32 },
}

impl fmt::Display for TaskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSid => f.write_str("invalid user identifier"),
            Self::InvalidConfig => f.write_str("invalid task configuration"),
            Self::ExePath => f.write_str("could not determine program path"),
            Self::Windows { hresult } => write!(f, "windows task scheduler error 0x{hresult:08X}"),
        }
    }
}

impl std::error::Error for TaskError {}

/// Builds the Task Scheduler 1.2 XML for the daily check.
pub fn build_task_xml(config: &TaskConfig) -> Result<String, TaskError> {
    if !is_valid_sid(&config.user_sid) {
        return Err(TaskError::InvalidSid);
    }
    if config.exe_path.is_empty() || config.name.is_empty() {
        return Err(TaskError::InvalidConfig);
    }
    let user_sid = escape_xml_text(&config.user_sid);
    let command = escape_xml_text(&config.exe_path);
    let arguments = escape_xml_text(&config.arguments);
    let description = escape_xml_attr("Checks Steam logins once a day for RASwitcher.");

    Ok(format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Author>RASwitcher</Author>
    <Description>{description}</Description>
  </RegistrationInfo>
  <Triggers>
    <CalendarTrigger>
      <Repetition>
        <Interval>{REPETITION_INTERVAL}</Interval>
        <Duration>{REPETITION_DURATION}</Duration>
        <StopAtDurationEnd>false</StopAtDurationEnd>
      </Repetition>
      <StartBoundary>{START_BOUNDARY}</StartBoundary>
      <Enabled>true</Enabled>
      <ScheduleByDay>
        <DaysInterval>1</DaysInterval>
      </ScheduleByDay>
    </CalendarTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>{user_sid}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>LeastPrivilege</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>true</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>
    <IdleSettings>
      <StopOnIdleEnd>false</StopOnIdleEnd>
      <RestartOnIdle>false</RestartOnIdle>
    </IdleSettings>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <RunOnlyIfIdle>false</RunOnlyIfIdle>
    <WakeToRun>false</WakeToRun>
    <ExecutionTimeLimit>{EXECUTION_TIME_LIMIT}</ExecutionTimeLimit>
    <Priority>{TASK_PRIORITY}</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{command}</Command>
      <Arguments>{arguments}</Arguments>
    </Exec>
  </Actions>
</Task>"#
    ))
}

/// Decides whether the task should be left alone, created/updated, or removed.
pub fn decide_task_action(
    wanted: Option<&TaskConfig>,
    existing: Option<&TaskSnapshot>,
) -> TaskAction {
    match (wanted, existing) {
        (None, None) => TaskAction::Keep,
        (None, Some(_)) => TaskAction::Remove,
        (Some(_), None) => TaskAction::Register,
        (Some(config), Some(snapshot)) => {
            if task_matches(snapshot, config) {
                TaskAction::Keep
            } else {
                TaskAction::Register
            }
        }
    }
}

/// Checks whether an existing task already matches `config` and all design options.
pub fn task_matches(snapshot: &TaskSnapshot, config: &TaskConfig) -> bool {
    let command_matches = snapshot
        .command
        .as_deref()
        .map(unquote_command)
        .is_some_and(|cmd| cmd == config.exe_path);
    let start_matches = snapshot
        .start_boundary
        .as_deref()
        .is_some_and(is_local_noon_boundary);
    let user_matches = snapshot
        .user_id
        .as_deref()
        .is_some_and(|uid| uid.eq_ignore_ascii_case(&config.user_sid));

    snapshot.enabled.unwrap_or(DEFAULT_ENABLED)
        && snapshot.trigger_count == 1
        && snapshot.trigger_enabled.unwrap_or(DEFAULT_TRIGGER_ENABLED)
        && start_matches
        && snapshot.days_interval.unwrap_or(DEFAULT_DAYS_INTERVAL) == 1
        && snapshot.repetition_interval.as_deref() == Some(REPETITION_INTERVAL)
        && snapshot.repetition_duration.as_deref() == Some(REPETITION_DURATION)
        && !snapshot
            .stop_at_duration_end
            .unwrap_or(DEFAULT_STOP_AT_DURATION_END)
        && user_matches
        && snapshot.logon_type.as_deref() == Some("InteractiveToken")
        && snapshot.run_level.as_deref().unwrap_or(DEFAULT_RUN_LEVEL) == "LeastPrivilege"
        && snapshot
            .multiple_instances
            .as_deref()
            .unwrap_or(DEFAULT_MULTIPLE_INSTANCES)
            == "IgnoreNew"
        && !snapshot
            .disallow_on_batteries
            .unwrap_or(DEFAULT_DISALLOW_ON_BATTERIES)
        && !snapshot
            .stop_on_batteries
            .unwrap_or(DEFAULT_STOP_ON_BATTERIES)
        && snapshot
            .start_when_available
            .unwrap_or(DEFAULT_START_WHEN_AVAILABLE)
        && !snapshot
            .run_only_if_network
            .unwrap_or(DEFAULT_RUN_ONLY_IF_NETWORK)
        && !snapshot
            .run_only_if_idle
            .unwrap_or(DEFAULT_RUN_ONLY_IF_IDLE)
        && snapshot
            .execution_time_limit
            .as_deref()
            .unwrap_or(DEFAULT_EXECUTION_TIME_LIMIT)
            == EXECUTION_TIME_LIMIT
        && snapshot.priority.unwrap_or(DEFAULT_PRIORITY) == TASK_PRIORITY
        && snapshot.action_count == 1
        && command_matches
        && snapshot.arguments.as_deref() == Some(config.arguments.as_str())
}

fn unquote_command(cmd: &str) -> &str {
    cmd.strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(cmd)
}

/// Accepts `YYYY-MM-DDT12:00:00` with no timezone suffix so Task Scheduler uses local time.
fn is_local_noon_boundary(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 19
        && value.ends_with("T12:00:00")
        && bytes[0..4].iter().all(u8::is_ascii_digit)
        && bytes[4] == b'-'
        && bytes[5..7].iter().all(u8::is_ascii_digit)
        && bytes[7] == b'-'
        && bytes[8..10].iter().all(u8::is_ascii_digit)
}

/// Parses the subset of Task Scheduler XML needed to compare a task against `TaskConfig`.
pub fn parse_task_xml(xml: &str) -> TaskSnapshot {
    let mut snapshot = TaskSnapshot::default();
    let mut stack: Vec<String> = Vec::new();
    let mut text = String::new();
    let mut rest = xml;

    while let Some(lt) = rest.find('<') {
        text.push_str(&rest[..lt]);
        rest = &rest[lt + 1..];

        if let Some(comment) = rest.strip_prefix("!--") {
            match comment.find("-->") {
                Some(end) => rest = &comment[end + 3..],
                None => break,
            }
            continue;
        }
        if rest.starts_with('?') {
            match rest.find("?>") {
                Some(end) => rest = &rest[end + 2..],
                None => break,
            }
            continue;
        }
        if rest.starts_with('!') {
            match rest.find('>') {
                Some(end) => rest = &rest[end + 1..],
                None => break,
            }
            continue;
        }
        let Some(gt) = rest.find('>') else {
            break;
        };
        let raw_tag = rest[..gt].trim();
        rest = &rest[gt + 1..];

        if let Some(closing) = raw_tag.strip_prefix('/') {
            let name = local_name(closing.trim());
            record_element(&mut snapshot, &stack, &unescape_xml(text.trim()));
            text.clear();
            if stack.last().map(String::as_str) == Some(name) {
                stack.pop();
            }
        } else if let Some(self_closing) = raw_tag.strip_suffix('/') {
            let name = local_name(first_token(self_closing));
            text.clear();
            count_open_element(&mut snapshot, &stack, name);
        } else {
            let name = local_name(first_token(raw_tag));
            text.clear();
            count_open_element(&mut snapshot, &stack, name);
            stack.push(name.to_owned());
        }
    }

    snapshot
}

fn first_token(s: &str) -> &str {
    s.split_whitespace().next().unwrap_or("")
}

fn local_name(tag: &str) -> &str {
    tag.rsplit_once(':').map_or(tag, |(_, name)| name)
}

fn count_open_element(snapshot: &mut TaskSnapshot, stack: &[String], name: &str) {
    let parent = stack.last().map(String::as_str);
    let grandparent = stack
        .len()
        .checked_sub(2)
        .and_then(|i| stack.get(i))
        .map(String::as_str);
    if grandparent == Some("Task") && parent == Some("Triggers") {
        snapshot.trigger_count += 1;
    } else if grandparent == Some("Task") && parent == Some("Actions") && !name.is_empty() {
        snapshot.action_count += 1;
    }
}

fn record_element(snapshot: &mut TaskSnapshot, stack: &[String], value: &str) {
    let path: Vec<&str> = stack.iter().map(String::as_str).collect();
    match path.as_slice() {
        ["Task", "Settings", "Enabled"] => snapshot.enabled = parse_xml_bool(value),
        ["Task", "Settings", "MultipleInstancesPolicy"] => {
            snapshot.multiple_instances = Some(value.to_owned());
        }
        ["Task", "Settings", "DisallowStartIfOnBatteries"] => {
            snapshot.disallow_on_batteries = parse_xml_bool(value);
        }
        ["Task", "Settings", "StopIfGoingOnBatteries"] => {
            snapshot.stop_on_batteries = parse_xml_bool(value);
        }
        ["Task", "Settings", "StartWhenAvailable"] => {
            snapshot.start_when_available = parse_xml_bool(value);
        }
        ["Task", "Settings", "RunOnlyIfNetworkAvailable"] => {
            snapshot.run_only_if_network = parse_xml_bool(value);
        }
        ["Task", "Settings", "RunOnlyIfIdle"] => {
            snapshot.run_only_if_idle = parse_xml_bool(value);
        }
        ["Task", "Settings", "ExecutionTimeLimit"] => {
            snapshot.execution_time_limit = Some(value.to_owned());
        }
        ["Task", "Settings", "Priority"] => {
            snapshot.priority = value.parse().ok();
        }
        ["Task", "Principals", "Principal", "UserId"] => {
            snapshot.user_id = Some(value.to_owned());
        }
        ["Task", "Principals", "Principal", "LogonType"] => {
            snapshot.logon_type = Some(value.to_owned());
        }
        ["Task", "Principals", "Principal", "RunLevel"] => {
            snapshot.run_level = Some(value.to_owned());
        }
        ["Task", "Triggers", "CalendarTrigger", "StartBoundary"] => {
            snapshot.start_boundary = Some(value.to_owned());
        }
        ["Task", "Triggers", "CalendarTrigger", "Enabled"] => {
            snapshot.trigger_enabled = parse_xml_bool(value);
        }
        [
            "Task",
            "Triggers",
            "CalendarTrigger",
            "ScheduleByDay",
            "DaysInterval",
        ] => {
            snapshot.days_interval = value.parse().ok();
        }
        [
            "Task",
            "Triggers",
            "CalendarTrigger",
            "Repetition",
            "Interval",
        ] => {
            snapshot.repetition_interval = Some(value.to_owned());
        }
        [
            "Task",
            "Triggers",
            "CalendarTrigger",
            "Repetition",
            "Duration",
        ] => {
            snapshot.repetition_duration = Some(value.to_owned());
        }
        [
            "Task",
            "Triggers",
            "CalendarTrigger",
            "Repetition",
            "StopAtDurationEnd",
        ] => {
            snapshot.stop_at_duration_end = parse_xml_bool(value);
        }
        ["Task", "Actions", "Exec", "Command"] => {
            snapshot.command = Some(value.to_owned());
        }
        ["Task", "Actions", "Exec", "Arguments"] => {
            snapshot.arguments = Some(value.to_owned());
        }
        _ => {}
    }
}

fn parse_xml_bool(value: &str) -> Option<bool> {
    if value.eq_ignore_ascii_case("true") || value == "1" {
        Some(true)
    } else if value.eq_ignore_ascii_case("false") || value == "0" {
        Some(false)
    } else {
        None
    }
}

fn unescape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp + 1..];
        let Some(semi) = rest.find(';') else {
            out.push('&');
            out.push_str(rest);
            return out;
        };
        let entity = &rest[..semi];
        rest = &rest[semi + 1..];
        match entity {
            "amp" => out.push('&'),
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "quot" => out.push('"'),
            "apos" => out.push('\''),
            other => {
                let decoded = if let Some(hex) = other.strip_prefix("#x") {
                    u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
                } else if let Some(dec) = other.strip_prefix('#') {
                    dec.parse::<u32>().ok().and_then(char::from_u32)
                } else {
                    None
                };
                match decoded {
                    Some(ch) => out.push(ch),
                    None => {
                        out.push('&');
                        out.push_str(other);
                        out.push(';');
                    }
                }
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(windows)]
pub use imp::{remove_daily_task, sync_daily_task};

#[cfg(windows)]
#[allow(unsafe_code)]
mod imp {
    use std::ffi::c_void;

    use windows::{
        Win32::{
            Foundation::{
                CloseHandle, HANDLE, HLOCAL, LocalFree, RPC_E_CHANGED_MODE, S_FALSE, S_OK,
            },
            Security::{
                Authorization::ConvertSidToStringSidW, GetTokenInformation, TOKEN_QUERY,
                TOKEN_USER, TokenUser,
            },
            System::{
                Com::{
                    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
                    CoUninitialize,
                },
                TaskScheduler::{
                    ITaskFolder, ITaskService, TASK_CREATE_OR_UPDATE, TASK_LOGON_INTERACTIVE_TOKEN,
                    TaskScheduler,
                },
                Threading::{GetCurrentProcess, OpenProcessToken},
                Variant::VARIANT,
            },
        },
        core::{BSTR, PWSTR},
    };

    use super::{
        DAILY_ARGUMENT, TaskAction, TaskConfig, TaskError, TaskSnapshot, build_task_xml,
        decide_task_action, parse_task_xml, task_name,
    };

    const HRESULT_FILE_NOT_FOUND: i32 = 0x80070002_u32 as i32;
    const HRESULT_PATH_NOT_FOUND: i32 = 0x80070003_u32 as i32;

    struct ComGuard {
        should_uninitialize: bool,
    }

    impl ComGuard {
        fn init() -> Result<Self, TaskError> {
            // SAFETY: CoInitializeEx initializes COM on the current thread.
            let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            if hr == S_OK || hr == S_FALSE {
                Ok(Self {
                    should_uninitialize: true,
                })
            } else if hr == RPC_E_CHANGED_MODE {
                Ok(Self {
                    should_uninitialize: false,
                })
            } else {
                Err(TaskError::Windows { hresult: hr.0 })
            }
        }
    }

    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.should_uninitialize {
                // SAFETY: Paired with a successful CoInitializeEx on this thread.
                unsafe { CoUninitialize() };
            }
        }
    }

    struct HandleGuard(HANDLE);

    impl Drop for HandleGuard {
        fn drop(&mut self) {
            // SAFETY: Owns the token handle returned by OpenProcessToken.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }

    struct LocalMemGuard(PWSTR);

    impl Drop for LocalMemGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: Buffer allocated by ConvertSidToStringSidW.
                unsafe {
                    let _ = LocalFree(Some(HLOCAL(self.0.0.cast::<c_void>())));
                }
            }
        }
    }

    fn map_err(err: windows::core::Error) -> TaskError {
        TaskError::Windows {
            hresult: err.code().0,
        }
    }

    fn is_not_found(hresult: i32) -> bool {
        hresult == HRESULT_FILE_NOT_FOUND || hresult == HRESULT_PATH_NOT_FOUND
    }

    pub(super) fn current_user_sid() -> Result<String, TaskError> {
        let mut token = HANDLE::default();
        // SAFETY: Opens the current process token for query access only.
        unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) }
            .map_err(map_err)?;
        let _token_guard = HandleGuard(token);

        let mut needed = 0u32;
        // SAFETY: First call queries the required buffer size.
        let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &raw mut needed) };
        if (needed as usize) < size_of::<TOKEN_USER>() {
            return Err(TaskError::InvalidSid);
        }

        // Allocate `u64` elements so the buffer meets `TOKEN_USER`'s alignment requirement.
        let mut buf = vec![0u64; (needed as usize).div_ceil(size_of::<u64>())];
        // SAFETY: `buf` is at least `needed` bytes long and aligned for TOKEN_USER.
        unsafe {
            GetTokenInformation(
                token,
                TokenUser,
                Some(buf.as_mut_ptr().cast::<c_void>()),
                needed,
                &raw mut needed,
            )
        }
        .map_err(map_err)?;

        // SAFETY: `buf` is `u64`-aligned and populated with a TOKEN_USER by GetTokenInformation.
        let token_user = unsafe { &*(buf.as_ptr().cast::<TOKEN_USER>()) };
        let mut sid_ptr = PWSTR::null();
        // SAFETY: `token_user.User.Sid` stays valid while `buf` is alive.
        unsafe { ConvertSidToStringSidW(token_user.User.Sid, &raw mut sid_ptr) }
            .map_err(map_err)?;
        let _sid_guard = LocalMemGuard(sid_ptr);

        // SAFETY: ConvertSidToStringSidW writes a NUL-terminated UTF-16 string.
        let sid = unsafe { sid_ptr.to_string() }.map_err(|_| TaskError::InvalidSid)?;
        Ok(sid)
    }

    fn connect_root_folder() -> Result<ITaskFolder, TaskError> {
        let empty = VARIANT::default();
        // SAFETY: COM is initialized by ComGuard in every caller.
        let service: ITaskService =
            unsafe { CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER) }
                .map_err(map_err)?;
        unsafe { service.Connect(&empty, &empty, &empty, &empty) }.map_err(map_err)?;
        unsafe { service.GetFolder(&BSTR::from(r"\")) }.map_err(map_err)
    }

    pub(super) fn read_task(
        folder: &ITaskFolder,
        name: &str,
    ) -> Result<Option<TaskSnapshot>, TaskError> {
        // SAFETY: Valid COM folder and BSTR task name.
        let task = match unsafe { folder.GetTask(&BSTR::from(name)) } {
            Ok(task) => task,
            Err(err) if is_not_found(err.code().0) => return Ok(None),
            Err(err) => return Err(map_err(err)),
        };
        let xml_bstr = unsafe { task.Xml() }.map_err(map_err)?;
        let xml = String::from_utf16_lossy(&xml_bstr);
        let enabled = unsafe { task.Enabled() }.map_err(map_err)?.as_bool();
        let mut snapshot = parse_task_xml(&xml);
        snapshot.enabled = Some(enabled);
        Ok(Some(snapshot))
    }

    pub(super) fn register_task(
        folder: &ITaskFolder,
        config: &TaskConfig,
    ) -> Result<(), TaskError> {
        let xml = build_task_xml(config)?;
        let empty = VARIANT::default();
        // SAFETY: Valid COM folder, XML text, and InteractiveToken logon type.
        unsafe {
            folder.RegisterTask(
                &BSTR::from(config.name.as_str()),
                &BSTR::from(xml.as_str()),
                TASK_CREATE_OR_UPDATE.0,
                &empty,
                &empty,
                TASK_LOGON_INTERACTIVE_TOKEN,
                &empty,
            )
        }
        .map_err(map_err)?;
        Ok(())
    }

    pub(super) fn delete_task(folder: &ITaskFolder, name: &str) -> Result<(), TaskError> {
        // SAFETY: Valid COM folder and task name.
        match unsafe { folder.DeleteTask(&BSTR::from(name), 0) } {
            Ok(()) => Ok(()),
            Err(err) if is_not_found(err.code().0) => Ok(()),
            Err(err) => Err(map_err(err)),
        }
    }

    #[cfg(test)]
    pub(super) fn read_task_standalone(name: &str) -> Result<Option<TaskSnapshot>, TaskError> {
        let _com = ComGuard::init()?;
        let folder = connect_root_folder()?;
        read_task(&folder, name)
    }

    pub(super) fn sync_named_task(
        name: &str,
        wanted: Option<&TaskConfig>,
    ) -> Result<TaskAction, TaskError> {
        let _com = ComGuard::init()?;
        let folder = connect_root_folder()?;
        let existing = read_task(&folder, name)?;
        let action = decide_task_action(wanted, existing.as_ref());
        match action {
            TaskAction::Keep => {}
            TaskAction::Register => {
                if let Some(config) = wanted {
                    register_task(&folder, config)?;
                }
            }
            TaskAction::Remove => delete_task(&folder, name)?,
        }
        Ok(action)
    }

    /// Creates, updates, or removes the current user's daily task so it matches `wanted`.
    /// Does not write anything when the task already fits.
    pub fn sync_daily_task(wanted: bool) -> Result<(), TaskError> {
        let sid = current_user_sid()?;
        let name = task_name(&sid)?;
        let config = if wanted {
            let exe = std::env::current_exe().map_err(|_| TaskError::ExePath)?;
            let exe_raw = exe.to_string_lossy();
            let exe_path = super::super::strip_verbatim_prefix(&exe_raw).into_owned();
            Some(TaskConfig {
                name: name.clone(),
                user_sid: sid,
                exe_path,
                arguments: DAILY_ARGUMENT.into(),
            })
        } else {
            None
        };
        sync_named_task(&name, config.as_ref()).map(|_| ())
    }

    /// Removes the current user's daily task if it exists.
    pub fn remove_daily_task() -> Result<(), TaskError> {
        sync_daily_task(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_config() -> TaskConfig {
        TaskConfig {
            name: task_name("S-1-5-21-1000").unwrap(),
            user_sid: "S-1-5-21-1000".into(),
            exe_path: r"C:\Apps\Test Folder\RASwitcher\raswitcher.exe".into(),
            arguments: DAILY_ARGUMENT.into(),
        }
    }

    #[test]
    fn task_exists_only_with_steam_and_warning_or_auto_renew() {
        assert!(!should_have_daily_task(false, true, true));
        assert!(!should_have_daily_task(true, false, false));
        assert!(should_have_daily_task(true, true, false));
        assert!(should_have_daily_task(true, false, true));
        assert!(should_have_daily_task(true, true, true));
    }

    #[test]
    fn validates_sids_and_builds_per_user_task_name() {
        assert_eq!(
            task_name("S-1-5-21-100-200-300").unwrap(),
            "RASwitcher login check S-1-5-21-100-200-300"
        );
        for bad in ["", "test", r"S-1-5\other", "S-1-", "S-1-abc", "S-1"] {
            assert_eq!(task_name(bad).unwrap_err(), TaskError::InvalidSid, "{bad}");
        }
    }

    #[test]
    fn built_xml_round_trips_and_matches_config() {
        let config = sample_config();
        let xml = build_task_xml(&config).unwrap();
        let snapshot = parse_task_xml(&xml);
        assert!(task_matches(&snapshot, &config), "{snapshot:#?}");
        assert_eq!(
            decide_task_action(Some(&config), Some(&snapshot)),
            TaskAction::Keep
        );
        assert_eq!(
            decide_task_action(None, Some(&snapshot)),
            TaskAction::Remove
        );
        assert_eq!(
            decide_task_action(Some(&config), None),
            TaskAction::Register
        );
        assert_eq!(decide_task_action(None, None), TaskAction::Keep);
    }

    #[test]
    fn escapes_and_unescapes_paths_with_spaces_xml_chars_and_unicode() {
        let config = TaskConfig {
            exe_path: r"C:\Games & Apps\café [1]\raswitcher.exe".into(),
            ..sample_config()
        };
        let xml = build_task_xml(&config).unwrap();
        assert!(xml.contains(r"<Command>C:\Games &amp; Apps\café [1]\raswitcher.exe</Command>"));
        let snapshot = parse_task_xml(&xml);
        assert_eq!(snapshot.command.as_deref(), Some(config.exe_path.as_str()));
        assert!(task_matches(&snapshot, &config));
    }

    #[test]
    fn detects_drift_in_every_required_setting() {
        let config = sample_config();
        let base = parse_task_xml(&build_task_xml(&config).unwrap());

        let cases = [
            (
                "disabled",
                TaskSnapshot {
                    enabled: Some(false),
                    ..base.clone()
                },
            ),
            (
                "wrong exe",
                TaskSnapshot {
                    command: Some(r"C:\other\raswitcher.exe".into()),
                    ..base.clone()
                },
            ),
            (
                "wrong args",
                TaskSnapshot {
                    arguments: Some("--tray".into()),
                    ..base.clone()
                },
            ),
            (
                "wrong user",
                TaskSnapshot {
                    user_id: Some("S-1-5-21-9999".into()),
                    ..base.clone()
                },
            ),
            (
                "highest run level",
                TaskSnapshot {
                    run_level: Some("HighestAvailable".into()),
                    ..base.clone()
                },
            ),
            (
                "wrong logon",
                TaskSnapshot {
                    logon_type: Some("Password".into()),
                    ..base.clone()
                },
            ),
            (
                "wrong time",
                TaskSnapshot {
                    start_boundary: Some("2026-01-01T08:00:00".into()),
                    ..base.clone()
                },
            ),
            (
                "utc boundary",
                TaskSnapshot {
                    start_boundary: Some("2026-01-01T12:00:00Z".into()),
                    ..base.clone()
                },
            ),
            (
                "wrong interval",
                TaskSnapshot {
                    repetition_interval: Some("PT6H".into()),
                    ..base.clone()
                },
            ),
            (
                "wrong duration",
                TaskSnapshot {
                    repetition_duration: Some("PT12H".into()),
                    ..base.clone()
                },
            ),
            (
                "wrong days interval",
                TaskSnapshot {
                    days_interval: Some(2),
                    ..base.clone()
                },
            ),
            (
                "stop at duration",
                TaskSnapshot {
                    stop_at_duration_end: Some(true),
                    ..base.clone()
                },
            ),
            (
                "extra trigger",
                TaskSnapshot {
                    trigger_count: 2,
                    ..base.clone()
                },
            ),
            (
                "extra action",
                TaskSnapshot {
                    action_count: 2,
                    ..base.clone()
                },
            ),
            (
                "trigger disabled",
                TaskSnapshot {
                    trigger_enabled: Some(false),
                    ..base.clone()
                },
            ),
            (
                "parallel instances",
                TaskSnapshot {
                    multiple_instances: Some("Parallel".into()),
                    ..base.clone()
                },
            ),
            (
                "disallow battery",
                TaskSnapshot {
                    disallow_on_batteries: Some(true),
                    ..base.clone()
                },
            ),
            (
                "stop battery",
                TaskSnapshot {
                    stop_on_batteries: Some(true),
                    ..base.clone()
                },
            ),
            (
                "no catchup",
                TaskSnapshot {
                    start_when_available: Some(false),
                    ..base.clone()
                },
            ),
            (
                "needs network",
                TaskSnapshot {
                    run_only_if_network: Some(true),
                    ..base.clone()
                },
            ),
            (
                "needs idle",
                TaskSnapshot {
                    run_only_if_idle: Some(true),
                    ..base.clone()
                },
            ),
            (
                "time limit",
                TaskSnapshot {
                    execution_time_limit: Some("PT72H".into()),
                    ..base.clone()
                },
            ),
            (
                "below-normal priority",
                TaskSnapshot {
                    priority: Some(7),
                    ..base.clone()
                },
            ),
        ];

        for (label, snapshot) in cases {
            assert_eq!(
                decide_task_action(Some(&config), Some(&snapshot)),
                TaskAction::Register,
                "{label}"
            );
        }
    }

    #[test]
    fn accepts_quoted_command_and_different_calendar_date_at_local_noon() {
        let config = sample_config();
        let mut snapshot = parse_task_xml(&build_task_xml(&config).unwrap());
        snapshot.command = Some(format!(r#""{}""#, config.exe_path));
        snapshot.start_boundary = Some("2027-05-19T12:00:00".into());
        snapshot.trigger_enabled = None; // Task Scheduler omits `<Enabled>true</Enabled>` sometimes.
        assert_eq!(
            decide_task_action(Some(&config), Some(&snapshot)),
            TaskAction::Keep
        );
    }

    #[test]
    fn matches_xml_omitting_windows_schema_defaults() {
        // Mirrors the XML returned by Windows Server 2025 (with a made-up SID), where fields
        // matching Task Scheduler 1.2 schema defaults are omitted.
        let config = TaskConfig {
            exe_path: r"C:\Program Files\RASwitcher Test\raswitcher.exe".into(),
            ..sample_config()
        };
        let xml = r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Triggers>
    <CalendarTrigger>
      <Repetition>
        <Interval>PT4H</Interval>
        <Duration>PT9H</Duration>
      </Repetition>
      <StartBoundary>2026-01-01T12:00:00</StartBoundary>
      <ScheduleByDay>
        <DaysInterval>1</DaysInterval>
      </ScheduleByDay>
    </CalendarTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>S-1-5-21-1000</UserId>
      <LogonType>InteractiveToken</LogonType>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <StartWhenAvailable>true</StartWhenAvailable>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>5</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>C:\Program Files\RASwitcher Test\raswitcher.exe</Command>
      <Arguments>--daily</Arguments>
    </Exec>
  </Actions>
</Task>"#;
        let snapshot = parse_task_xml(xml);
        assert_eq!(snapshot.run_level, None);
        assert_eq!(snapshot.stop_at_duration_end, None);
        assert_eq!(snapshot.trigger_enabled, None);
        assert_eq!(snapshot.run_only_if_network, None);
        assert_eq!(snapshot.run_only_if_idle, None);
        assert_eq!(
            decide_task_action(Some(&config), Some(&snapshot)),
            TaskAction::Keep
        );

        // Other fields whose schema defaults already match what we want may also be omitted.
        let minimal_defaults = TaskSnapshot {
            enabled: None,
            days_interval: None,
            multiple_instances: None,
            ..snapshot
        };
        assert_eq!(
            decide_task_action(Some(&config), Some(&minimal_defaults)),
            TaskAction::Keep
        );
    }

    #[test]
    fn rejects_missing_fields_whose_defaults_differ() {
        let config = sample_config();
        let base = parse_task_xml(&build_task_xml(&config).unwrap());

        let cases = [
            (
                "missing disallow_on_batteries (default true)",
                TaskSnapshot {
                    disallow_on_batteries: None,
                    ..base.clone()
                },
            ),
            (
                "missing stop_on_batteries (default true)",
                TaskSnapshot {
                    stop_on_batteries: None,
                    ..base.clone()
                },
            ),
            (
                "missing start_when_available (default false)",
                TaskSnapshot {
                    start_when_available: None,
                    ..base.clone()
                },
            ),
            (
                "missing execution_time_limit (default PT72H)",
                TaskSnapshot {
                    execution_time_limit: None,
                    ..base.clone()
                },
            ),
            (
                "missing priority (default 7)",
                TaskSnapshot {
                    priority: None,
                    ..base.clone()
                },
            ),
            (
                "missing logon_type",
                TaskSnapshot {
                    logon_type: None,
                    ..base.clone()
                },
            ),
            (
                "missing user_id",
                TaskSnapshot {
                    user_id: None,
                    ..base.clone()
                },
            ),
            (
                "missing start_boundary",
                TaskSnapshot {
                    start_boundary: None,
                    ..base.clone()
                },
            ),
            (
                "missing repetition_interval",
                TaskSnapshot {
                    repetition_interval: None,
                    ..base.clone()
                },
            ),
            (
                "missing repetition_duration",
                TaskSnapshot {
                    repetition_duration: None,
                    ..base.clone()
                },
            ),
            (
                "missing command",
                TaskSnapshot {
                    command: None,
                    ..base.clone()
                },
            ),
            (
                "missing arguments",
                TaskSnapshot {
                    arguments: None,
                    ..base.clone()
                },
            ),
        ];

        for (label, snapshot) in cases {
            assert_eq!(
                decide_task_action(Some(&config), Some(&snapshot)),
                TaskAction::Register,
                "{label}"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_creates_reads_updates_and_removes_test_task() {
        let sid = match imp::current_user_sid() {
            Ok(sid) => sid,
            Err(err) => panic!("current_user_sid failed: {err}"),
        };
        let test_name = format!("RASwitcher-unit-test-{}-{sid}", std::process::id());

        struct Cleanup(String);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = imp::sync_named_task(&self.0, None);
            }
        }
        let _cleanup = Cleanup(test_name.clone());

        let first = TaskConfig {
            name: test_name.clone(),
            user_sid: sid.clone(),
            exe_path: r"C:\Program Files\RASwitcher Test\raswitcher.exe".into(),
            arguments: DAILY_ARGUMENT.into(),
        };
        let second = TaskConfig {
            exe_path: r"C:\Program Files\RASwitcher café\raswitcher.exe".into(),
            ..first.clone()
        };

        // Create.
        assert_eq!(
            imp::sync_named_task(&test_name, Some(&first)).unwrap(),
            TaskAction::Register
        );

        let snapshot = imp::read_task_standalone(&test_name).unwrap().unwrap();
        if super::super::is_wine() {
            // Wine's Task Scheduler drops triggers, principal, and exec details when serializing
            // task XML, so verify the settings it preserves plus clean removal.
            assert_eq!(snapshot.enabled, Some(true));
            assert_eq!(snapshot.multiple_instances.as_deref(), Some("IgnoreNew"));
            assert_eq!(snapshot.disallow_on_batteries, Some(false));
            assert_eq!(snapshot.stop_on_batteries, Some(false));
            assert_eq!(snapshot.start_when_available, Some(true));
            assert_eq!(snapshot.run_only_if_network, Some(false));
            assert_eq!(snapshot.run_only_if_idle, Some(false));
            assert_eq!(
                snapshot.execution_time_limit.as_deref(),
                Some(EXECUTION_TIME_LIMIT)
            );
            assert_eq!(snapshot.priority, Some(TASK_PRIORITY));
        } else {
            // Read back on real Windows: must match and stay unchanged.
            assert!(
                task_matches(&snapshot, &first),
                "first snapshot mismatch: {snapshot:#?}"
            );
            assert_eq!(
                imp::sync_named_task(&test_name, Some(&first)).unwrap(),
                TaskAction::Keep
            );

            // Change path (with Unicode): must update once and then stay unchanged.
            assert_eq!(
                imp::sync_named_task(&test_name, Some(&second)).unwrap(),
                TaskAction::Register
            );
            assert_eq!(
                imp::sync_named_task(&test_name, Some(&second)).unwrap(),
                TaskAction::Keep
            );
        }

        // Remove: must delete once and then be a no-op.
        assert_eq!(
            imp::sync_named_task(&test_name, None).unwrap(),
            TaskAction::Remove
        );
        assert_eq!(
            imp::sync_named_task(&test_name, None).unwrap(),
            TaskAction::Keep
        );
    }
}
