//! Windows services: their state, and the request to stop or to start. A service is never ended by
//! force.

use ::windows::Win32::Foundation::{
    ERROR_SERVICE_ALREADY_RUNNING, ERROR_SERVICE_CANNOT_ACCEPT_CTRL, ERROR_SERVICE_DOES_NOT_EXIST,
    ERROR_SERVICE_NOT_ACTIVE, WIN32_ERROR,
};
use ::windows::Win32::System::Services::{
    CloseServiceHandle, ControlService, OpenSCManagerW, OpenServiceW, QueryServiceStatus,
    SC_HANDLE, SC_MANAGER_CONNECT, SERVICE_CONTINUE_PENDING, SERVICE_CONTROL_STOP,
    SERVICE_PAUSE_PENDING, SERVICE_QUERY_STATUS, SERVICE_START, SERVICE_START_PENDING,
    SERVICE_STATUS, SERVICE_STOP, SERVICE_STOP_PENDING, SERVICE_STOPPED, StartServiceW,
};
use ::windows::core::PCWSTR;

use super::{Wide, Windows, failed};
use crate::error::{Error, Result};
use crate::os::{ServiceState, Services};

/// Closes the handle when it is dropped.
struct Service(SC_HANDLE);

impl Drop for Service {
    fn drop(&mut self) {
        // SAFETY: the handle was opened for this value, and nobody else closes it.
        let _ = unsafe { CloseServiceHandle(self.0) };
    }
}

/// Asks only for the right that is needed, because a normal user gets no others.
fn open(name: &str, rights: u32) -> Result<Service> {
    let name = Wide::new(name)?;
    // SAFETY: without names, it is the list of the running services on this PC. The handle is ours.
    let services = unsafe { OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT.0) }
        .map(Service)
        .map_err(failed("OpenSCManager"))?;
    // SAFETY: the name lives until after the call, and the handle is ours.
    unsafe { OpenServiceW(services.0, name.ptr(), rights) }
        .map(Service)
        .map_err(failed("OpenService"))
}

fn is(error: &Error, code: WIN32_ERROR) -> bool {
    error.os_code() == Some(code.0 as i32)
}

impl Services for Windows {
    fn service(&self, name: &str) -> Result<ServiceState> {
        let service = match open(name, SERVICE_QUERY_STATUS.0) {
            Err(error) if is(&error, ERROR_SERVICE_DOES_NOT_EXIST) => {
                return Ok(ServiceState::Missing);
            }
            service => service?,
        };
        let mut status = SERVICE_STATUS::default();
        // SAFETY: the function writes one structure.
        unsafe { QueryServiceStatus(service.0, &mut status) }
            .map_err(failed("QueryServiceStatus"))?;
        Ok(match status.dwCurrentState {
            SERVICE_STOPPED => ServiceState::Stopped,
            SERVICE_START_PENDING
            | SERVICE_STOP_PENDING
            | SERVICE_PAUSE_PENDING
            | SERVICE_CONTINUE_PENDING => ServiceState::Changing,
            // Also while it is paused.
            _ => ServiceState::Running,
        })
    }

    fn stop_service(&self, name: &str) -> Result<()> {
        let service = open(name, SERVICE_STOP.0)?;
        let mut status = SERVICE_STATUS::default();
        // SAFETY: the function writes one structure.
        let result = unsafe { ControlService(service.0, SERVICE_CONTROL_STOP, &mut status) };
        match result.map_err(failed("ControlService")) {
            Err(error) if is(&error, ERROR_SERVICE_NOT_ACTIVE) => Ok(()),
            // It is stopping already.
            Err(error)
                if is(&error, ERROR_SERVICE_CANNOT_ACCEPT_CTRL)
                    && status.dwCurrentState == SERVICE_STOP_PENDING =>
            {
                Ok(())
            }
            result => result,
        }
    }

    fn start_service(&self, name: &str) -> Result<()> {
        let service = open(name, SERVICE_START.0)?;
        // SAFETY: the handle is open, and the service gets no arguments.
        let result = unsafe { StartServiceW(service.0, None) };
        match result.map_err(failed("StartService")) {
            Err(error) if is(&error, ERROR_SERVICE_ALREADY_RUNNING) => Ok(()),
            result => result,
        }
    }
}
