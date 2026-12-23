//! The Windows service `GamingServices`. It reads the Xbox profile only when it starts, and games
//! from the Xbox app need it.

use std::time::Duration;

use crate::error::{Error, Problem, Result};
use crate::games;
use crate::os::{ServiceState, System, wait_until};

const NAME: &str = "GamingServices";
const WITHIN: Duration = Duration::from_secs(20);

/// Stops the service, does `change`, and starts the service again. After a failure the service can
/// still be stopped, so `finish` of the launcher has to call [`start`].
///
/// A service that is not on this PC is left out.
pub fn stopped_during(system: &dyn System, change: impl FnOnce() -> Result<()>) -> Result<()> {
    stop(system)?;
    change()?;
    // Windows or another program can have started it. Then it has read the values too early.
    let state = system.service(NAME)?;
    if !matches!(state, ServiceState::Stopped | ServiceState::Missing) {
        return Err(Error::unexpected("GamingServices started in between"));
    }
    start(system)
}

/// Never stops the service under a running game.
fn stop(system: &dyn System) -> Result<()> {
    games::refuse_while_xbox_game_runs(system)?;
    reach(system, ServiceState::Stopped, || system.stop_service(NAME))
}

/// It is no error if the service runs already.
pub fn start(system: &dyn System) -> Result<()> {
    reach(system, ServiceState::Running, || system.start_service(NAME))
}

/// For `finish`: a service that stays stopped is a problem of its own.
pub fn start_at_the_end(system: &dyn System) -> Result<()> {
    start(system).map_err(|_| Problem::ServiceDidNotStart.into())
}

/// Asks for this state once and waits for it. While the service is starting or stopping, Windows
/// refuses other requests, so that is waited out first. A missing service is fine too.
fn reach(system: &dyn System, wanted: ServiceState, ask: impl Fn() -> Result<()>) -> Result<()> {
    let mut asked = false;
    let reached = wait_until(system, WITHIN, || {
        let state = system.service(NAME)?;
        if state == wanted || state == ServiceState::Missing {
            return Ok(true);
        }
        if state != ServiceState::Changing && !asked {
            ask()?;
            asked = true;
        }
        Ok(false)
    })?;
    if reached {
        Ok(())
    } else {
        Err(Error::unexpected("GamingServices takes too long"))
    }
}
