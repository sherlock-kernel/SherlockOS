//! `org.sherlockos.ICloud1.Dav` on the session bus, beside `org.sherlockos.ICloud1` at the same
//! path (lot IC-11): calendars and contacts (lot IC-12), with the app-specific password.
//!
//! Methods: `Connect(s password)` (the app-specific password as typed, checked with Apple
//! before it is kept), `Disconnect()`, `Refresh()`, `Calendars() → a(sss)` (identifier, name,
//! colour `#RRGGBB`), `Events(x from, x to) → a(ssssxxb)` (calendar, uid, title, place, start,
//! end, all day: the occurrences that meet `[from, to)`, instants in seconds since the epoch; a
//! day's event starts and ends at 00:00 UTC of its first day and of the day after its last),
//! `Contacts() → a(sssasas)` (uid, name, organisation, addresses, numbers; by name).
//! Properties, each announced by `PropertiesChanged`: `State` (s: `off`, `connecting`, `ready`,
//! `offline`), `Error` (s), `Updated` (t), `ContactCount` (u). The signal `Changed()` says the
//! calendars, the events or the contacts changed.
//!
//! The password crosses the user's own bus once, to this service; it is never a property, never
//! logged, never sent back.

use std::sync::mpsc::Sender;
use std::sync::{Mutex, PoisonError};

use zeroize::Zeroizing;

use crate::dav::{Ask, Data, Shared};

pub const INTERFACE: &str = "org.sherlockos.ICloud1.Dav";

/// The object served.
pub struct DavObject {
    asks: Mutex<Sender<Ask>>,
    shared: Shared,
}

impl DavObject {
    pub fn new(asks: Sender<Ask>, shared: Shared) -> Self {
        Self {
            asks: Mutex::new(asks),
            shared,
        }
    }

    fn send(&self, ask: Ask) {
        let asks = self.asks.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = asks.send(ask);
    }
}

#[zbus::interface(name = "org.sherlockos.ICloud1.Dav")]
impl DavObject {
    fn connect(&self, password: String) {
        let password = Zeroizing::new(password);
        if password.len() <= icloud::MAX_APP_PASSWORD {
            self.send(Ask::Connect(password));
        }
    }

    fn disconnect(&self) {
        self.send(Ask::Disconnect);
    }

    fn refresh(&self) {
        self.send(Ask::Refresh);
    }

    fn calendars(&self) -> Vec<(String, String, String)> {
        self.shared.read(|d| {
            d.calendars
                .iter()
                .map(|c| (c.id.clone(), c.name.clone(), c.color.clone()))
                .collect()
        })
    }

    #[allow(clippy::type_complexity)]
    fn events(&self, from: i64, to: i64) -> Vec<(String, String, String, String, i64, i64, bool)> {
        let zones = self.shared.zones.clone();
        self.shared.read(|d| {
            d.events_between(from, to, zones.as_ref())
                .into_iter()
                .map(|e| {
                    (
                        e.calendar, e.uid, e.title, e.location, e.start, e.end, e.all_day,
                    )
                })
                .collect()
        })
    }

    #[allow(clippy::type_complexity)]
    fn contacts(&self) -> Vec<(String, String, String, Vec<String>, Vec<String>)> {
        self.shared.read(|d| {
            d.contacts
                .iter()
                .map(|c| {
                    (
                        c.uid.clone(),
                        c.name.clone(),
                        c.organization.clone(),
                        c.emails.clone(),
                        c.phones.clone(),
                    )
                })
                .collect()
        })
    }

    #[zbus(property)]
    fn state(&self) -> String {
        self.shared.read(|d| d.state.id().to_owned())
    }

    #[zbus(property)]
    fn error(&self) -> String {
        self.shared.read(|d| d.error.clone())
    }

    #[zbus(property)]
    fn updated(&self) -> u64 {
        self.shared.read(|d| d.updated)
    }

    #[zbus(property)]
    fn contact_count(&self) -> u32 {
        self.shared
            .read(|d| u32::try_from(d.contacts.len()).unwrap_or(u32::MAX))
    }

    #[zbus(signal)]
    async fn changed(emitter: &zbus::object_server::SignalEmitter<'_>) -> zbus::Result<()>;
}

/// Serves `DavObject` at `crate::bus::PATH` on `bus`.
pub fn serve(
    bus: &zbus::blocking::Connection,
    asks: Sender<Ask>,
    shared: Shared,
) -> zbus::Result<()> {
    bus.object_server()
        .at(crate::bus::PATH, DavObject::new(asks, shared))?;
    Ok(())
}

/// Keeps `data` for the bus and tells it what changed.
pub fn publish(bus: &zbus::blocking::Connection, shared: &Shared, data: &Data) {
    let before = shared.set(data);
    if before == *data {
        return;
    }
    let told = zbus::block_on(async {
        let object = bus
            .inner()
            .object_server()
            .interface::<_, DavObject>(crate::bus::PATH)
            .await?;
        let emitter = object.signal_emitter();
        let dav = object.get().await;
        if before.state != data.state {
            dav.state_changed(emitter).await?;
        }
        if before.error != data.error {
            dav.error_changed(emitter).await?;
        }
        if before.updated != data.updated {
            dav.updated_changed(emitter).await?;
        }
        if before.contacts.len() != data.contacts.len() {
            dav.contact_count_changed(emitter).await?;
        }
        if before.calendars != data.calendars
            || before.events != data.events
            || before.contacts != data.contacts
        {
            DavObject::changed(emitter).await?;
        }
        zbus::Result::Ok(())
    });
    if let Err(error) = told {
        tracing::warn!(%error, "icloud: the calendars on the bus");
    }
}
