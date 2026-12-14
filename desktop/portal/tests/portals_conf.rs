//! Which backend serves each portal in the session (`sherlockos-portals.conf`, lots D-35b,
//! D-28d and D-55), read as `xdg-desktop-portal` reads it: a `[preferred]` group of
//! `interface=backend` lines, `default` for the others.

// Test module: clippy allows unwrap and expect there, as in unit tests.
#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    const CONF: &str = include_str!("../../compositor/session/sherlockos-portals.conf");
    const PORTAL: &str = include_str!("../session/sherlockos.portal");

    fn preferred() -> BTreeMap<String, String> {
        let mut group = "";
        let mut found = BTreeMap::new();
        for line in CONF.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line.starts_with('[') {
                group = line;
                continue;
            }
            assert_eq!(group, "[preferred]", "a line outside [preferred]: {line}");
            let (key, value) = line.split_once('=').expect("key=value");
            assert!(
                found.insert(key.to_owned(), value.to_owned()).is_none(),
                "{key} given twice"
            );
        }
        found
    }

    /// The backend `xdg-desktop-portal` picks for `interface`.
    fn backend(interface: &str) -> String {
        let p = preferred();
        p.get(interface)
            .or(p.get("default"))
            .cloned()
            .unwrap_or_default()
    }

    #[test]
    fn the_dialogs_and_the_color_scheme_come_from_the_gtk_backend() {
        // sherlock-portal has no file chooser: the dialogs are GTK's, drawn with the session's
        // theme (lot D-55), and the color scheme Electron reads comes from the same backend.
        assert_eq!(backend("org.freedesktop.impl.portal.FileChooser"), "gtk");
        assert_eq!(backend("org.freedesktop.impl.portal.Settings"), "gtk");
        assert_eq!(backend("org.freedesktop.impl.portal.AppChooser"), "gtk");
    }

    #[test]
    fn screen_sharing_is_ours_and_the_secrets_gnome_keyrings() {
        assert_eq!(
            backend("org.freedesktop.impl.portal.ScreenCast"),
            "sherlockos"
        );
        assert_eq!(
            backend("org.freedesktop.impl.portal.Secret"),
            "gnome-keyring"
        );
    }

    #[test]
    fn each_interface_given_to_sherlock_portal_is_one_it_serves() {
        let served = PORTAL
            .lines()
            .find_map(|l| l.strip_prefix("Interfaces="))
            .expect("Interfaces=");
        for (interface, name) in preferred() {
            if name == "sherlockos" {
                assert!(
                    served.split(';').any(|s| s == interface),
                    "{interface} is not served by sherlock-portal: {served}"
                );
            }
        }
    }
}
