//! The offers of the case opening, shown (ADR 0073, lot EB-07b): a notification with
//! « Connecter » or « Appairer », its batteries in its body. A click on the button comes back as
//! `Chosen`; the service then connects the pair, or opens Control Room's Bluetooth page.
//!
//! The sheet of lot UX-07, once it is a shared component, takes over « Appairer » here
//! (`Chosen::Pair`): until then, the notification is its door.

use std::collections::HashMap;
use std::path::Path;

use futures::stream::{BoxStream, StreamExt};
use sherlock_ui::earbuds as texts;
use zbus::Connection;
use zbus::zvariant::Value;

use crate::case::Offer;
use crate::model::{Batteries, Battery};

const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
/// The application named in the notification, its icon's: Bluetooth's.
const APP: &str = "sherlockos-earbuds";
const ICON: &str = "bluetooth";
/// The keys of the buttons.
pub const CONNECT: &str = "connect";
pub const PAIR: &str = "pair";

/// A button clicked: on the notification `id`, which key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clicked {
    pub id: u32,
    pub key: String,
}

/// One battery in the body: « Gauche 80 % », « Boîtier 50 % (en charge) ».
fn part(label: &str, battery: Option<Battery>) -> Option<String> {
    let battery = battery?;
    let level = battery.level;
    Some(if battery.charging {
        sherlock_ui::t!("earbuds-battery-charging", part = label, level = level)
    } else {
        sherlock_ui::t!("earbuds-battery", part = label, level = level)
    })
}

/// The batteries known, in their order: « Gauche 80 % · Boîtier 50 % (en charge) ».
pub fn batteries(batteries: &Batteries) -> String {
    [
        part(texts::LEFT.get(), batteries.left),
        part(texts::RIGHT.get(), batteries.right),
        part(texts::CASE.get(), batteries.case),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ")
}

/// The summary, body and button of `offer`: the pair's name as BlueZ gives it (« AirPods de
/// Dorian »: the device's own), never a name made up from the model.
pub fn texts_of(offer: &Offer) -> (String, String, &'static str, &'static str) {
    match offer {
        Offer::Connect {
            name,
            batteries: levels,
            ..
        } => {
            let levels = batteries(levels);
            let body = if levels.is_empty() {
                texts::CASE_OPEN.get().to_owned()
            } else {
                format!("{}\n{levels}", texts::CASE_OPEN.get())
            };
            (name.clone(), body, CONNECT, texts::CONNECT.get())
        }
        Offer::Pair { .. } => (
            texts::PAIRING.get().to_owned(),
            texts::PAIRING_BODY.get().to_owned(),
            PAIR,
            texts::PAIR.get(),
        ),
    }
}

/// Shows `offer`, replacing the notification `replaces` (0: none). Its id.
pub async fn show(session: &Connection, offer: &Offer, replaces: u32) -> zbus::Result<u32> {
    let (summary, body, key, label) = texts_of(offer);
    // A slice: an array would go out as a structure, not as `as`.
    let actions: &[&str] = &[key, label];
    let hints: HashMap<&str, Value<'_>> = HashMap::new();
    let reply = session
        .call_method(
            Some(SERVICE),
            PATH,
            Some(SERVICE),
            "Notify",
            &(
                APP,
                replaces,
                ICON,
                summary.as_str(),
                body.as_str(),
                actions,
                hints,
                -1i32,
            ),
        )
        .await?;
    reply.body().deserialize()
}

/// The buttons clicked, on any notification of this connection: the daemon sends its signals to
/// the connection that sent the notification alone.
pub async fn clicks(session: &Connection) -> zbus::Result<BoxStream<'static, Clicked>> {
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(SERVICE)?
        .member("ActionInvoked")?
        .path(PATH)?
        .build();
    let stream = zbus::MessageStream::for_match_rule(rule, session, Some(16)).await?;
    Ok(stream
        .filter_map(|message| async move {
            let (id, key): (u32, String) = message.ok()?.body().deserialize().ok()?;
            Some(Clicked { id, key })
        })
        .boxed())
}

/// Opens Control Room's Bluetooth page, found beside the session's programs or in the `PATH`.
pub fn open_bluetooth_page() {
    let program = std::env::var_os("SHERLOCKOS_BIN")
        .map(|dir| Path::new(&dir).join("control-room"))
        .filter(|path| path.is_file())
        .unwrap_or_else(|| "control-room".into());
    match std::process::Command::new(&program)
        .args(["--page", "bluetooth"])
        .spawn()
    {
        // Waited for on a thread: no zombie.
        Ok(mut child) => {
            let _ = std::thread::Builder::new()
                .name(String::from("earbuds-control-room"))
                .spawn(move || child.wait());
        }
        Err(error) => tracing::warn!(%error, "Control Room not opened"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_body_lists_the_batteries_known() {
        sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
        let batteries = Batteries {
            left: Battery::new(80, false),
            right: None,
            case: Battery::new(50, true),
            single: None,
        };
        assert_eq!(
            super::batteries(&batteries),
            "Gauche 80\u{202F}% · Boîtier 50\u{202F}% (en charge)"
        );
        let offer = Offer::Connect {
            path: String::from("/org/bluez/hci0/dev_1"),
            name: String::from("AirPods de Dorian"),
            batteries,
        };
        let (summary, body, key, label) = texts_of(&offer);
        assert_eq!(summary, "AirPods de Dorian");
        assert_eq!(
            body,
            "Boîtier ouvert à côté de l'ordinateur\nGauche 80\u{202F}% · Boîtier 50\u{202F}% (en charge)"
        );
        assert_eq!((key, label), (CONNECT, "Connecter"));
        let (summary, _, key, label) = texts_of(&Offer::Pair {
            path: String::new(),
        });
        assert_eq!(summary, "Écouteurs prêts à être appairés");
        assert_eq!((key, label), (PAIR, "Appairer"));
    }
}
