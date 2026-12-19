//! The desktop's notifications (`org.freedesktop.Notifications`), as the phone's are shown:
//! the iPhone's application as the sender's name, the title, the message, the buttons.

use std::collections::HashMap;

use futures::stream::{BoxStream, StreamExt};
use zbus::Connection;
use zbus::zvariant::Value;

use crate::ancs::Category;
use crate::center::Shown;
use crate::text;

pub const SERVICE: &str = "org.freedesktop.Notifications";
pub const PATH: &str = "/org/freedesktop/Notifications";
/// The icon of the phone's notifications, from the icon theme.
pub const ICON: &str = "phone";
/// The action that opens the desktop's reply field (KDE's `inline-reply`, lot AN-04b), and the
/// daemon's capability of it.
pub const INLINE_REPLY: &str = "inline-reply";
/// The keys of ANCS's buttons.
pub const POSITIVE: &str = "positive";
pub const NEGATIVE: &str = "negative";

/// A desktop notification to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spec {
    pub replaces: u32,
    pub app_name: String,
    pub summary: String,
    pub body: String,
    /// Each button's key and label.
    pub actions: Vec<(String, String)>,
    /// 0 low, 1 normal, 2 critical.
    pub urgency: u8,
    pub quiet: bool,
    /// Stays after a button (an incoming call's).
    pub resident: bool,
}

/// The notification of the phone's `shown`, its application named, the phone's name
/// (`phone`) where it has none.
pub fn spec_of(shown: &Shown, phone: &str) -> Spec {
    let n = &shown.notification;
    let app_name = if shown.app_name.is_empty() {
        phone.to_owned()
    } else {
        shown.app_name.clone()
    };
    let summary = if n.title.is_empty() {
        app_name.clone()
    } else {
        n.title.clone()
    };
    let body = [n.subtitle.as_str(), n.message.as_str()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let mut actions = Vec::new();
    if let Some(label) = &n.positive {
        actions.push((POSITIVE.to_owned(), label.clone()));
    }
    if let Some(label) = &n.negative {
        actions.push((NEGATIVE.to_owned(), label.clone()));
    }
    let urgency = if shown.category == Category::IncomingCall {
        2
    } else if shown.pre_existing {
        0
    } else {
        1
    };
    Spec {
        replaces: shown.replaces,
        app_name,
        summary,
        body: text::escape_markup(&body),
        actions,
        urgency,
        quiet: shown.quiet,
        resident: shown.category == Category::IncomingCall,
    }
}

/// Shows `spec`: the desktop's id of it.
pub async fn notify(session: &Connection, spec: &Spec) -> zbus::Result<u32> {
    let actions: Vec<&str> = spec
        .actions
        .iter()
        .flat_map(|(key, label)| [key.as_str(), label.as_str()])
        .collect();
    let mut hints: HashMap<&str, Value<'_>> = HashMap::new();
    hints.insert("urgency", Value::from(spec.urgency));
    if spec.quiet {
        hints.insert("suppress-sound", Value::from(true));
    }
    if spec.resident {
        hints.insert("resident", Value::from(true));
    }
    let reply = session
        .call_method(
            Some(SERVICE),
            PATH,
            Some(SERVICE),
            "Notify",
            &(
                spec.app_name.as_str(),
                spec.replaces,
                ICON,
                spec.summary.as_str(),
                spec.body.as_str(),
                actions,
                hints,
                -1i32,
            ),
        )
        .await?;
    reply.body().deserialize()
}

/// Closes the desktop notification `id`.
pub async fn close(session: &Connection, id: u32) -> zbus::Result<()> {
    session
        .call_method(Some(SERVICE), PATH, Some(SERVICE), "CloseNotification", &id)
        .await?;
    Ok(())
}

/// Whether the desktop's notifications take a reply typed in the bubble (`inline-reply`): ours
/// do (lot AN-04b); without it, « Répondre » opens « Téléphone ».
pub async fn inline_reply(session: &Connection) -> bool {
    let reply = session
        .call_method(Some(SERVICE), PATH, Some(SERVICE), "GetCapabilities", &())
        .await;
    reply
        .and_then(|r| r.body().deserialize::<Vec<String>>())
        .is_ok_and(|all| all.iter().any(|c| c == INLINE_REPLY))
}

/// What the desktop says of its notifications.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    /// A button (or `default`) of the notification.
    Action(u32, String),
    Closed(u32),
    /// The text typed in its reply field.
    Replied(u32, String),
}

/// The desktop's `ActionInvoked` and `NotificationClosed`, as they come.
pub async fn said(session: &Connection) -> zbus::Result<BoxStream<'static, Said>> {
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(SERVICE)?
        .path(PATH)?
        .build();
    let stream = zbus::MessageStream::for_match_rule(rule, session, Some(64)).await?;
    Ok(stream
        .filter_map(|message| async move {
            let message = message.ok()?;
            let header = message.header();
            match header.member()?.as_str() {
                "ActionInvoked" => {
                    let (id, key): (u32, String) = message.body().deserialize().ok()?;
                    Some(Said::Action(id, key))
                }
                "NotificationClosed" => {
                    let (id, _reason): (u32, u32) = message.body().deserialize().ok()?;
                    Some(Said::Closed(id))
                }
                "NotificationReplied" => {
                    let (id, text): (u32, String) = message.body().deserialize().ok()?;
                    Some(Said::Replied(id, text))
                }
                _ => None,
            }
        })
        .boxed())
}
