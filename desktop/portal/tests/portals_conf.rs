//! Which backend serves each portal in the session (`sherlockos-portals.conf`, lots D-35b,
//! D-28d, D-55 and D-75), read as `xdg-desktop-portal` reads it: a `[preferred]` group of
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

    /// The backends `xdg-desktop-portal` tries for `interface`, in order.
    fn backends(interface: &str) -> Vec<String> {
        let p = preferred();
        let given = p.get(interface).or(p.get("default")).cloned();
        given
            .unwrap_or_default()
            .split(';')
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect()
    }

    /// The backend `xdg-desktop-portal` picks for `interface`: the first of its list.
    fn backend(interface: &str) -> String {
        backends(interface).into_iter().next().unwrap_or_default()
    }

    /// Lot UX-07a: what an application is allowed is asked by our sheet, and GTK's backend
    /// stays behind it for a system whose `sherlock-portal` does not serve it.
    #[test]
    fn what_an_application_is_allowed_is_asked_by_ours_with_gtk_behind() {
        assert_eq!(
            backends("org.freedesktop.impl.portal.Access"),
            ["sherlockos", "gtk"]
        );
        // Lot UX-07b: who the user is, the same way.
        assert_eq!(
            backends("org.freedesktop.impl.portal.Account"),
            ["sherlockos", "gtk"]
        );
        // Lot UX-07c: « Ouvrir avec », the same way.
        assert_eq!(
            backends("org.freedesktop.impl.portal.AppChooser"),
            ["sherlockos", "gtk"]
        );
        // The portals we do not serve are still GTK's.
        assert_eq!(backend("org.freedesktop.impl.portal.Print"), "gtk");
        // Every portal the conf gives us is one `sherlockos.portal` says we serve.
        for (interface, given) in preferred() {
            if given.split(';').any(|name| name == "sherlockos") {
                assert!(PORTAL.contains(&format!("{interface};")), "{interface}");
            }
        }
    }

    #[test]
    fn the_open_and_save_dialogs_are_ours_the_color_scheme_gtks() {
        // Evidence's picker, through sherlock-portal (lot D-75), which hands the call to GTK's
        // backend when Evidence cannot start; the color scheme Electron reads stays GTK's
        // (lot D-55). Choosing an application was GTK's until lot UX-07c.
        assert_eq!(
            backend("org.freedesktop.impl.portal.FileChooser"),
            "sherlockos"
        );
        assert_eq!(backend("org.freedesktop.impl.portal.Settings"), "gtk");
        assert_eq!(
            backend("org.freedesktop.impl.portal.AppChooser"),
            "sherlockos"
        );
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

    /// Lot RD-01: a remote desktop (AnyDesk) is ours, never GTK's, which has none.
    #[test]
    fn the_remote_desktop_is_ours() {
        assert_eq!(
            backends("org.freedesktop.impl.portal.RemoteDesktop"),
            ["sherlockos"]
        );
        assert!(PORTAL.contains("org.freedesktop.impl.portal.RemoteDesktop;"));
    }

    #[test]
    fn each_interface_given_to_sherlock_portal_is_one_it_serves() {
        let served = PORTAL
            .lines()
            .find_map(|l| l.strip_prefix("Interfaces="))
            .expect("Interfaces=");
        for (interface, names) in preferred() {
            if names.split(';').any(|name| name == "sherlockos") {
                assert!(
                    served.split(';').any(|s| s == interface),
                    "{interface} is not served by sherlock-portal: {served}"
                );
            }
        }
    }
}
