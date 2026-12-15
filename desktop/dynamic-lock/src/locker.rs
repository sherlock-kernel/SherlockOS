//! The lock, through logind: `LockSession` on the session of this program, the call of
//! `loginctl lock-session` that the bar and the launcher send, which logind allows the session's
//! owner. The compositor locks on logind's `Lock` signal (ADR 0023).
//!
//! This is the only call this crate makes to logind's sessions. There is no unlock here, and none
//! may be added (ADR 0074): a test reads the sources for one.

use std::future::Future;

use zbus::Connection;

const LOGIND: &str = "org.freedesktop.login1";
const MANAGER_PATH: &str = "/org/freedesktop/login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";

/// Why the session could not be locked.
#[derive(Debug, thiserror::Error)]
#[error("logind did not lock the session: {0}")]
pub struct Error(#[from] zbus::Error);

/// What locks the session. The service takes one, the tests a fake.
pub trait Locker {
    fn lock(&self) -> impl Future<Output = Result<(), Error>> + Send;
}

/// logind on the system bus.
#[derive(Debug, Clone)]
pub struct Logind {
    bus: Connection,
    /// The session: `$XDG_SESSION_ID`, else empty, the caller's own (as `loginctl` documents).
    session: String,
}

impl Logind {
    pub fn new(bus: Connection, session: Option<String>) -> Self {
        Self {
            bus,
            session: session.unwrap_or_default(),
        }
    }
}

impl Locker for Logind {
    async fn lock(&self) -> Result<(), Error> {
        self.bus
            .call_method(
                Some(LOGIND),
                MANAGER_PATH,
                Some(MANAGER),
                "LockSession",
                &(self.session.as_str(),),
            )
            .await?;
        Ok(())
    }
}
