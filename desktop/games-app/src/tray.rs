//! A companion hidden in its tray brought back by its tray item (ADR 0066): the items registered
//! with `org.kde.StatusNotifierWatcher` on the session bus are read (their `Id` and `Title`), and
//! the companion's gets `Activate`, what a click on its icon sends. In the game mode no watcher
//! answers yet (the bar serves it on the desktop; the Games interface will in lot G-12b): then
//! nothing is found, and the caller starts the companion again instead.

use zbus::blocking::{Connection, Proxy};

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";
const ITEM: &str = "org.kde.StatusNotifierItem";
/// The path of an item registered by its bus name alone.
const ITEM_PATH: &str = "/StatusNotifierItem";
/// Items looked at, at most, as the bar keeps them.
const MAX_ITEMS: usize = 40;

/// The bus name and the object path of a registered item: `:1.42/org/ayatana/…`, or a name
/// alone.
pub fn address(entry: &str) -> (&str, &str) {
    match entry.find('/') {
        Some(at) => (&entry[..at], &entry[at..]),
        None => (entry, ITEM_PATH),
    }
}

/// Whether an item whose `Id` and `Title` are these is the companion's, named by `hint` in
/// lower case (`discord`, `rsi launcher`).
pub fn names(id: &str, title: &str, hint: &str) -> bool {
    [id, title]
        .iter()
        .any(|name| name.to_lowercase().contains(hint))
}

/// Sends `Activate` to the item of the companion named by `hint`: `true` when one took it.
/// Blocking: off the interface thread.
pub fn activate(hint: &str) -> bool {
    let Ok(bus) = Connection::session() else {
        return false;
    };
    let Ok(watcher) = Proxy::new(&bus, WATCHER, WATCHER_PATH, WATCHER) else {
        return false;
    };
    let Ok(items) = watcher.get_property::<Vec<String>>("RegisteredStatusNotifierItems") else {
        return false;
    };
    items.iter().take(MAX_ITEMS).any(|entry| {
        let (service, path) = address(entry);
        let Ok(item) = Proxy::new(&bus, service, path, ITEM) else {
            return false;
        };
        let id: String = item.get_property("Id").unwrap_or_default();
        let title: String = item.get_property("Title").unwrap_or_default();
        names(&id, &title, hint) && item.call_method("Activate", &(0i32, 0i32)).is_ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_item_is_found_by_its_address_and_its_names() {
        assert_eq!(
            address(":1.42/org/ayatana/NotificationItem/discord"),
            (":1.42", "/org/ayatana/NotificationItem/discord")
        );
        assert_eq!(
            address("org.kde.StatusNotifierItem-12-1"),
            ("org.kde.StatusNotifierItem-12-1", "/StatusNotifierItem")
        );
        assert!(names("chrome_status_icon_1", "Discord", "discord"));
        assert!(names("RSI Launcher", "", "rsi launcher"));
        assert!(!names("chrome_status_icon_1", "Slack", "discord"));
        assert!(!names("", "", "discord"));
    }
}
