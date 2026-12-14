//! The notification area (lot D-45): the icons applications put in the bar with
//! `StatusNotifierItem` (Discord, Steam, a VPN), the KDE protocol that libappindicator, Electron
//! and Qt speak. The bar serves the `StatusNotifierWatcher` where applications register their
//! item (`watcher`, in the crate `status-notifier` with what an item is, shared with the Games
//! interface since lot G-12b), and is the host that reads each item and follows its changes
//! (`host`). This module holds the items the bar shows and how their icon is found: a name in
//! the icon theme, or pixels the application sends.

pub mod host;
pub mod icon;
pub mod pins;

pub use host::{Event, watch};
pub use icon::Icon;
// What an item is, and the watcher, shared with the Games interface (lot G-12b).
pub use status_notifier::{
    ITEM, ITEM_PATH, MAX_ITEMS, MAX_PIXMAP_SIDE, MAX_PIXMAPS, MAX_TEXT, Pixmap, Properties, Source,
    Status, address, best, key, strip_markup, watcher,
};

/// An item of the notification area, its icons found.
#[derive(Debug, Clone)]
pub struct Item {
    /// As the watcher lists it: its bus name, then its object path.
    pub key: String,
    pub service: String,
    pub path: String,
    pub properties: Properties,
    pub icon: Option<Icon>,
    pub attention: Option<Icon>,
    pub overlay: Option<Icon>,
}

impl Item {
    /// Shown in the notification area: not passive.
    pub fn shown(&self) -> bool {
        self.properties.status != Status::Passive
    }

    pub fn needs_attention(&self) -> bool {
        self.properties.status == Status::NeedsAttention
    }

    /// The icon to draw now: the attention icon while it needs attention, when it has one.
    pub fn drawn(&self) -> Option<&Icon> {
        let attention = self.needs_attention().then_some(self.attention.as_ref());
        attention.flatten().or(self.icon.as_ref())
    }
}

/// What the bar asks of an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    /// A click: its main action, at a point of the screen.
    Activate(i32, i32),
    /// A click of the middle button.
    SecondaryActivate(i32, i32),
    /// The wheel: so much, 120 a notch as Qt counts, vertical or not.
    Scroll(i32, bool),
    /// A right click on an item without a D-Bus menu: it shows its own (lot D-45a).
    ContextMenu(i32, i32),
}

impl Request {
    /// The wheel's `delta`, `None` when it is nothing.
    pub fn scroll(delta: iced::mouse::ScrollDelta) -> Option<Self> {
        let (x, y) = match delta {
            iced::mouse::ScrollDelta::Lines { x, y } => (x * 120.0, y * 120.0),
            iced::mouse::ScrollDelta::Pixels { x, y } => (x, y),
        };
        let vertical = y.abs() >= x.abs();
        let amount = if vertical { y } else { x }.round() as i32;
        (amount != 0).then_some(Self::Scroll(amount, vertical))
    }

    /// Sends it to the item at `path` of `service`. Within the connection's time limit.
    pub async fn send(
        &self,
        bus: &zbus::Connection,
        service: &str,
        path: &str,
    ) -> zbus::Result<()> {
        let (service, interface) = (Some(service), Some(ITEM));
        let called = match *self {
            Self::Activate(x, y) => {
                bus.call_method(service, path, interface, "Activate", &(x, y))
                    .await
            }
            Self::SecondaryActivate(x, y) => {
                bus.call_method(service, path, interface, "SecondaryActivate", &(x, y))
                    .await
            }
            Self::ContextMenu(x, y) => {
                bus.call_method(service, path, interface, "ContextMenu", &(x, y))
                    .await
            }
            Self::Scroll(amount, vertical) => {
                let orientation = if vertical { "vertical" } else { "horizontal" };
                bus.call_method(service, path, interface, "Scroll", &(amount, orientation))
                    .await
            }
        };
        called.map(|_| ())
    }
}

/// Hands the activation `token` of a click to the item at `path` of `service`
/// (`ProvideXdgActivationToken`, KDE's extension, which Chromium, Electron and Qt answer), just
/// before `Activate`: the application may bring its window forward with it (lot Q-52).
pub async fn provide_token(
    bus: &zbus::Connection,
    service: &str,
    path: &str,
    token: &str,
) -> zbus::Result<()> {
    let token = token.chars().take(MAX_TEXT).collect::<String>();
    bus.call_method(
        Some(service),
        path,
        Some(ITEM),
        "ProvideXdgActivationToken",
        &token,
    )
    .await
    .map(|_| ())
}
