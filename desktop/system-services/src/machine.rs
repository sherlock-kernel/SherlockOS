//! Sleep and power off, asked of logind (lot J-53, rule 9 of CONTRIBUTING): the game mode's
//! menu has no `systemctl` to run, it calls the manager of `org.freedesktop.login1` itself.
//!
//! **Sleep goes through the lock.** `Suspend` makes logind send `PrepareForSleep(true)`, and
//! the compositor, which holds a delay inhibitor for it, locks the session and darkens the
//! screens before it lets the machine sleep (`compositor/src/triggers.rs`): the same path as
//! the lid, the lock screen's « Veille » and the media key. Nothing here locks, or may skip the
//! lock: the machine is not asked to sleep by any other call.
//!
//! The calls are not interactive: the game mode has no polkit agent, so what polkit would
//! ask a password for (other people's sessions open) is refused, and the interface says so.

use zbus::Connection;

use crate::Result;

const SERVICE: &str = "org.freedesktop.login1";
const PATH: &str = "/org/freedesktop/login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";

/// What the machine does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Machine {
    /// Suspend to memory: the session locks first.
    Sleep,
    PowerOff,
    /// Restart, from the game mode's « Paramètres » (lot J-59).
    Reboot,
}

impl Machine {
    /// logind's method.
    pub fn method(self) -> &'static str {
        match self {
            Self::Sleep => "Suspend",
            Self::PowerOff => "PowerOff",
            Self::Reboot => "Reboot",
        }
    }

    /// logind's question for it.
    fn can(self) -> &'static str {
        match self {
            Self::Sleep => "CanSuspend",
            Self::PowerOff => "CanPowerOff",
            Self::Reboot => "CanReboot",
        }
    }
}

/// Whether logind lets `machine` be asked: its answer `CanSuspend` or `CanPowerOff` is `yes`,
/// `challenge` (polkit may ask) or anything but `na` (the machine cannot) and `no` (refused).
pub async fn offered(bus: &Connection, machine: Machine) -> Result<bool> {
    let reply = bus
        .call_method(Some(SERVICE), PATH, Some(MANAGER), machine.can(), &())
        .await?;
    let answer: String = reply.body().deserialize()?;
    Ok(!matches!(answer.as_str(), "na" | "no"))
}

/// Asks logind for `machine`, without a question to the user (`interactive` false). An error
/// is logind's or polkit's refusal, or no logind at all.
pub async fn run(bus: &Connection, machine: Machine) -> Result<()> {
    bus.call_method(
        Some(SERVICE),
        PATH,
        Some(MANAGER),
        machine.method(),
        &(false,),
    )
    .await?;
    Ok(())
}
