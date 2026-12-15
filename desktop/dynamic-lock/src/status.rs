//! The dynamic lock's state on the session bus (ADR 0074), read-only: `org.sherlockos.DynamicLock1`
//! at `/org/sherlockos/DynamicLock`, its property `State` (`presence::State::key`). Control Room
//! reads it; nothing can be asked of the service through it.

use zbus::blocking::Connection;

use crate::presence::State;

/// The service's name on the session bus: a second service finds the first and stops.
pub const NAME: &str = "org.sherlockos.DynamicLock";
pub const PATH: &str = "/org/sherlockos/DynamicLock";
pub const INTERFACE: &str = "org.sherlockos.DynamicLock1";

/// What the bus shows.
pub struct Status {
    state: State,
}

#[zbus::interface(name = "org.sherlockos.DynamicLock1")]
impl Status {
    /// `off`, `no-adapter`, `bluetooth-off`, `not-paired`, `forgotten`, `disconnected`,
    /// `waiting`, `near`, `weak`, `out-of-range` or `leaving`.
    #[zbus(property)]
    fn state(&self) -> String {
        self.state.key().to_owned()
    }
}

/// Serves the state on `bus` and takes its name; `Ok(false)` when another service has it.
pub fn serve(bus: &Connection, state: State) -> zbus::Result<bool> {
    bus.object_server().at(PATH, Status { state })?;
    match bus.request_name_with_flags(NAME, zbus::fdo::RequestNameFlags::DoNotQueue.into()) {
        Ok(zbus::fdo::RequestNameReply::PrimaryOwner) => Ok(true),
        Ok(_) | Err(zbus::Error::NameTaken) => Ok(false),
        Err(err) => Err(err),
    }
}

/// Shows `state`, and says it changed.
pub fn show(bus: &Connection, state: State) -> zbus::Result<()> {
    let status = bus.object_server().interface::<_, Status>(PATH)?;
    if status.get().state == state {
        return Ok(());
    }
    status.get_mut().state = state;
    zbus::block_on(status.get().state_changed(status.signal_emitter()))
}
