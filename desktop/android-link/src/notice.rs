//! A pairing asked by a phone, shown (lot AN-03): a notification « « Galaxy S24 » veut
//! s'associer » with the eight characters both screens show, « Associer » and « Refuser ». It
//! lasts as long as the request (30 s); closed without an answer, the request runs out. Control
//! Room's « Téléphone » page shows the same request with the same buttons (lot AN-05).

use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, PoisonError};

use futures_lite::StreamExt;
use sherlock_ui::android as texts;
use zbus::Connection;
use zbus::zvariant::Value;

use crate::service::{Command, Entry, Event};

const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const APP: &str = "sherlockos-android";
const ICON: &str = "phone";
const ACCEPT: &str = "accept";
const REFUSE: &str = "refuse";
/// As long as a request (`kdeconnect::pair::TIMEOUT`).
const EXPIRES_MS: i32 = 30_000;
/// « Le serveur a fermé la notification à la demande de l'utilisateur ».
const DISMISSED: u32 = 2;

/// The notifications open, by device.
#[derive(Debug, Clone, Default)]
pub struct Notices {
    open: Arc<Mutex<HashMap<String, u32>>>,
}

impl Notices {
    /// Shows the request of `entry`; the answer goes to `events`. On a thread of its own.
    pub fn ask(&self, bus: &Connection, entry: &Entry, events: Sender<Event>) {
        let (bus, entry, open) = (bus.clone(), entry.clone(), self.open.clone());
        std::thread::spawn(move || {
            let answer = zbus::block_on(show(&bus, &entry, &open));
            open.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&entry.id);
            match answer {
                Ok(Some(true)) => {
                    let _ = events.send(Event::Command(Command::Accept(entry.id)));
                }
                Ok(Some(false)) => {
                    let _ = events.send(Event::Command(Command::Refuse(entry.id)));
                }
                Ok(None) => {}
                Err(error) => tracing::info!(%error, "the pairing could not be shown"),
            }
        });
    }

    /// The request is over: its notification goes.
    pub fn close(&self, bus: &Connection, device_id: &str) {
        let id = self
            .open
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(device_id);
        if let Some(id) = id {
            let bus = bus.clone();
            std::thread::spawn(move || {
                let _ = zbus::block_on(bus.call_method(
                    Some(SERVICE),
                    PATH,
                    Some(SERVICE),
                    "CloseNotification",
                    &(id,),
                ));
            });
        }
    }
}

/// The notification, until it is answered (`Some(true)` accepted, `Some(false)` refused or
/// dismissed) or runs out (`None`).
async fn show(
    bus: &Connection,
    entry: &Entry,
    open: &Mutex<HashMap<String, u32>>,
) -> zbus::Result<Option<bool>> {
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(SERVICE)?
        .path(PATH)?
        .build();
    let mut signals = zbus::MessageStream::for_match_rule(rule, bus, Some(16)).await?;
    let summary = sherlock_ui::t!("android-pair-asked", name = entry.name.as_str());
    let body = sherlock_ui::t!("android-pair-asked-body", key = entry.key.as_str());
    let actions: &[&str] = &[
        ACCEPT,
        texts::PAIR_ACCEPT.get(),
        REFUSE,
        texts::PAIR_REFUSE.get(),
    ];
    let hints: HashMap<&str, Value<'_>> = HashMap::from([("urgency", Value::U8(2))]);
    let reply = bus
        .call_method(
            Some(SERVICE),
            PATH,
            Some(SERVICE),
            "Notify",
            &(
                APP,
                0u32,
                ICON,
                summary.as_str(),
                body.as_str(),
                actions,
                hints,
                EXPIRES_MS,
            ),
        )
        .await?;
    let id: u32 = reply.body().deserialize()?;
    open.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(entry.id.clone(), id);
    while let Some(message) = signals.next().await {
        let Ok(message) = message else { continue };
        let header = message.header();
        match header.member().map(|m| m.as_str()) {
            Some("ActionInvoked") => {
                if let Ok((got, key)) = message.body().deserialize::<(u32, String)>()
                    && got == id
                {
                    return Ok(Some(key == ACCEPT));
                }
            }
            Some("NotificationClosed") => {
                if let Ok((got, reason)) = message.body().deserialize::<(u32, u32)>()
                    && got == id
                {
                    return Ok((reason == DISMISSED).then_some(false));
                }
            }
            _ => {}
        }
    }
    Ok(None)
}
