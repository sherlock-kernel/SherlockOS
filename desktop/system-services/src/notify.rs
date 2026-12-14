//! A desktop notification (`org.freedesktop.Notifications.Notify`) on the session bus: what
//! the screenshots of the compositor send to confirm one, and a notification a click on which
//! the sender hears of (`send_clickable`, lot Q-286).

use std::collections::HashMap;

use futures_lite::StreamExt;
use zbus::Connection;
use zbus::zvariant::Value;

use crate::Result;

pub const SERVICE: &str = "org.freedesktop.Notifications";
pub const PATH: &str = "/org/freedesktop/Notifications";

/// Sends a notification from `app`, shown for the server's default time. Returns its id.
pub async fn send(bus: &Connection, app: &str, summary: &str, body: &str) -> Result<u32> {
    let actions: Vec<&str> = Vec::new();
    let hints: HashMap<&str, Value<'_>> = HashMap::new();
    let reply = bus
        .call_method(
            Some(SERVICE),
            PATH,
            Some(SERVICE),
            "Notify",
            &(app, 0u32, "", summary, body, actions, hints, -1i32),
        )
        .await?;
    Ok(reply.body().deserialize()?)
}

/// The action key of a click on the notification itself.
pub const DEFAULT_ACTION: &str = "default";

/// Sends a notification from `app` that a click opens something (lot Q-286): its `default`
/// action, labelled `open` (the bubble shows no button for it), and the `desktop-entry` of the
/// application it opens, whose window the notification daemon brings forward. Waits until the
/// notification closes: `Ok(true)` when it was clicked.
pub async fn send_clickable(
    bus: &Connection,
    app: &str,
    summary: &str,
    body: &str,
    open: &str,
    desktop_entry: Option<&str>,
) -> Result<bool> {
    // Listening before `Notify`: a click cannot come before the stream is there. The daemon
    // sends its signals to this connection alone.
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(SERVICE)?
        .path(PATH)?
        .build();
    let mut signals = zbus::MessageStream::for_match_rule(rule, bus, Some(16)).await?;
    // A slice: an array would go out as a structure, not as `as`.
    let actions: &[&str] = &[DEFAULT_ACTION, open];
    let mut hints: HashMap<&str, Value<'_>> = HashMap::new();
    if let Some(entry) = desktop_entry {
        hints.insert("desktop-entry", Value::from(entry));
    }
    let reply = bus
        .call_method(
            Some(SERVICE),
            PATH,
            Some(SERVICE),
            "Notify",
            &(app, 0u32, "", summary, body, actions, hints, -1i32),
        )
        .await?;
    let id: u32 = reply.body().deserialize()?;
    while let Some(message) = signals.next().await {
        let Ok(message) = message else {
            continue;
        };
        let header = message.header();
        match header.member().map(|m| m.as_str()) {
            Some("ActionInvoked") => {
                if let Ok((got, key)) = message.body().deserialize::<(u32, String)>()
                    && got == id
                {
                    return Ok(key == DEFAULT_ACTION);
                }
            }
            Some("NotificationClosed") => {
                if let Ok((got, _)) = message.body().deserialize::<(u32, u32)>()
                    && got == id
                {
                    return Ok(false);
                }
            }
            _ => {}
        }
    }
    Ok(false)
}
