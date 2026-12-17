//! The password sheet (lot UX-01): the tokens and texts of `sherlockos-auth`, the desktop
//! session's polkit agent. A glass card in the middle of the screen, over a scrim: the
//! application that asks, what it asks in one plain sentence, the password field, and what
//! PAM says on the way (a wrong password, a fingerprint reader). See `docs/auth-agent.md`.

use std::time::Duration;

use crate::i18n::Tr;
use crate::motion::{self, Spring};

// Geometry, in logical pixels.

/// Width of the card, and its padding.
pub const WIDTH: f32 = 400.0;
pub const PADDING: f32 = 24.0;
/// The icon of the application that asks, and the lock shown when none is known.
pub const ICON: f32 = 56.0;
pub const LOCK_GLYPH: f32 = 26.0;
/// The small lock set on the corner of an application's icon: its disc and its glyph.
pub const BADGE: f32 = 22.0;
pub const BADGE_GLYPH: f32 = 12.0;
/// Between the icon, the title, the sentence and the field.
pub const GAP: f32 = 14.0;
/// Between the title and the sentence under it.
pub const TITLE_GAP: f32 = 6.0;
/// The line under the field (a wrong password, the fingerprint reader): its height is kept
/// when it is empty, so that the card does not jump.
pub const HINT_HEIGHT: f32 = 18.0;
pub const HINT_GLYPH: f32 = 14.0;
/// The details unfolded: their padding and the gap between two lines.
pub const DETAILS_PADDING: f32 = 12.0;
pub const DETAILS_GAP: f32 = 4.0;
pub const DETAILS_RADIUS: f32 = 10.0;
/// The side padding of « Détails », the quiet toggle left of the buttons.
pub const DETAILS_TOGGLE_PADDING: f32 = 8.0;
/// Room kept around the card for its shadow, and from the edges of a small screen.
pub const ROOM: f32 = 32.0;

// Motion.

/// The card grows from `OPEN_SCALE` and fades in on the spring of the panels; the scrim fades
/// with it.
pub const OPEN_SPRING: Spring = motion::OPEN_SPRING;
pub const OPEN_SCALE: f32 = 0.96;
/// It leaves faster than it came, as every popup of the shell.
pub const CLOSE: Duration = motion::POPUP_CLOSE;
pub const CLOSE_SCALE: f32 = motion::POPUP_CLOSE_SCALE as f32;
/// Precision under which the opening is settled.
pub const PRECISION: f64 = 0.001;
/// How long the sheet stays once the password is accepted, its check shown.
pub const SUCCESS: Duration = Duration::from_millis(350);

/// The fingerprint of the hint line, on the 24 grid: three ridges around a core.
pub const FINGERPRINT: &str = "M6.5 18.5c.9-1.9 1.3-4 1.3-6.5a4.2 4.2 0 0 1 8.4 0c0 3-.4 5.6-1.4 8\
     M4.3 14.5c.2-.8.3-1.6.3-2.5a7.4 7.4 0 0 1 12.3-5.5M19.3 10.5c.3 3.200-.1 6.200-.9 8.700\
     M12 12c0 3.100-.6 5.900-1.800 8.300";

/// A glyph of the sheet as an SVG document, stroked in black: the display recolors it.
pub fn glyph(path: &str) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {grid} {grid}\" fill=\"none\" \
         stroke=\"#000\" stroke-width=\"{stroke}\" stroke-linecap=\"round\" \
         stroke-linejoin=\"round\"><path d=\"{path}\"/></svg>",
        grid = crate::metrics::ICON_GRID,
        stroke = crate::metrics::ICON_STROKE,
    )
}

/// What an action of polkit is, in one plain sentence: the title of the sheet. The first
/// entry whose name is the action's, or its prefix when it ends with a dot, wins; an action
/// that is in none keeps polkit's own message.
pub const ACTIONS: [(&str, Tr); 32] = [
    // SherlockOS's own (`distro/packages/sherlockos/**/*.policy`, `desktop/control-room`).
    (
        "org.sherlockos.update.settings",
        Tr("auth-action-update-settings"),
    ),
    ("org.sherlockos.hardware.install", Tr("auth-action-drivers")),
    (
        "org.sherlockos.charge-limit",
        Tr("auth-action-charge-limit"),
    ),
    (
        "org.sherlockos.login-screens",
        Tr("auth-action-login-screens"),
    ),
    (
        "org.sherlockos.login-numlock",
        Tr("auth-action-login-numlock"),
    ),
    ("org.sherlockos.secure-boot", Tr("auth-action-secure-boot")),
    (
        "org.sherlockos.wifi.show-password",
        Tr("auth-action-wifi-password"),
    ),
    // pkexec without an action of its own.
    ("org.freedesktop.policykit.exec", Tr("auth-action-run")),
    // systemd: `unit_action` is tried first, with the unit and the verb.
    (
        "org.freedesktop.systemd1.manage-units",
        Tr("auth-action-units"),
    ),
    (
        "org.freedesktop.systemd1.manage-unit-files",
        Tr("auth-action-unit-files"),
    ),
    (
        "org.freedesktop.systemd1.reload-daemon",
        Tr("auth-action-units"),
    ),
    // Disks.
    (
        "org.freedesktop.udisks2.filesystem-mount",
        Tr("auth-action-mount"),
    ),
    (
        "org.freedesktop.udisks2.encrypted-unlock",
        Tr("auth-action-unlock"),
    ),
    (
        "org.freedesktop.udisks2.eject-media",
        Tr("auth-action-eject"),
    ),
    (
        "org.freedesktop.udisks2.power-off-drive",
        Tr("auth-action-eject"),
    ),
    ("org.freedesktop.udisks2.", Tr("auth-action-disk")),
    // Network.
    (
        "org.freedesktop.NetworkManager.settings.modify.system",
        Tr("auth-action-network-all"),
    ),
    ("org.freedesktop.NetworkManager.", Tr("auth-action-network")),
    // Accounts, date, name, language.
    (
        "org.freedesktop.accounts.user-administration",
        Tr("auth-action-accounts"),
    ),
    ("org.freedesktop.accounts.", Tr("auth-action-account")),
    ("org.freedesktop.timedate1.", Tr("auth-action-time")),
    ("org.freedesktop.hostname1.", Tr("auth-action-hostname")),
    ("org.freedesktop.locale1.", Tr("auth-action-locale")),
    // Power, while others are logged in.
    ("org.freedesktop.login1.power-off", Tr("auth-action-power")),
    ("org.freedesktop.login1.reboot", Tr("auth-action-power")),
    ("org.freedesktop.login1.halt", Tr("auth-action-power")),
    // Software, firmware, devices, printers.
    ("org.freedesktop.Flatpak.", Tr("auth-action-software")),
    ("org.freedesktop.packagekit.", Tr("auth-action-software")),
    ("org.freedesktop.fwupd.", Tr("auth-action-firmware")),
    ("org.freedesktop.bolt.", Tr("auth-action-thunderbolt")),
    (
        "org.opensuse.cupspkhelper.mechanism.",
        Tr("auth-action-printers"),
    ),
    (
        "net.reactivated.fprint.device.",
        Tr("auth-action-fingerprints"),
    ),
];

/// The sentence of `action` in `ACTIONS`.
pub fn action(action: &str) -> Option<Tr> {
    ACTIONS.iter().find_map(|(name, sentence)| {
        let found = match name.strip_suffix('.') {
            // A family: every action under the prefix.
            Some(_) => action.starts_with(name),
            // One action, or the same with a suffix (`…filesystem-mount-system`).
            None => {
                action == *name
                    || action
                        .strip_prefix(name)
                        .is_some_and(|rest| rest.starts_with('-'))
            }
        };
        found.then_some(*sentence)
    })
}

/// What systemd is asked of the service `unit` (`verb`: `start`, `stop`, `restart`, `reload`,
/// `enable`…), when SherlockOS knows the unit or the verb: the units of the updates, of
/// Supplies and of the modules by their name, any other by its verb.
pub fn unit_action(unit: &str, verb: &str) -> Option<String> {
    let known = [
        ("sherlockos-update", Tr("auth-action-update")),
        ("sherlockos-app@add-", Tr("auth-action-app-add")),
        ("sherlockos-app@remove-", Tr("auth-action-app-remove")),
        ("sherlockos-aur@", Tr("auth-action-app-add")),
        ("sherlockos-module@add-", Tr("auth-action-module-add")),
        ("sherlockos-module@remove-", Tr("auth-action-module-remove")),
    ];
    if let Some((_, sentence)) = known.iter().find(|(prefix, _)| unit.starts_with(prefix)) {
        return Some(sentence.get().to_owned());
    }
    if unit.is_empty() {
        return None;
    }
    // The unit without its kind, as the user names a service: `cups.service` is « cups ».
    let name = unit.strip_suffix(".service").unwrap_or(unit);
    Some(match verb {
        "start" => crate::t!("auth-action-unit-start", unit = name),
        "stop" => crate::t!("auth-action-unit-stop", unit = name),
        "restart" | "try-restart" | "reload-or-restart" => {
            crate::t!("auth-action-unit-restart", unit = name)
        }
        "reload" => crate::t!("auth-action-unit-reload", unit = name),
        _ => return None,
    })
}

/// Sheet texts (`locales/<lang>/auth.ftl`, ADR 0047).
/// The questions of NetworkManager's secret agent (lot UX-05): the sheet asks the password of
/// a VPN, of a wired enterprise network or of a mobile connection as it asks polkit's. The
/// agent (`system_services::network_agent`) names each by an action of ours. A Wi-Fi
/// network's password is not one of them: the panel that joins the network asks it.
pub mod network {
    use crate::i18n::Tr;

    pub const ENTERPRISE: &str = "org.sherlockos.network.enterprise";
    pub const VPN: &str = "org.sherlockos.network.vpn";
    pub const OTHER: &str = "org.sherlockos.network.other";

    /// The secrets a connection usually asks: the sentence says « mot de passe » for them,
    /// and names any other as its plugin does.
    const USUAL: [&str; 1] = ["password"];

    /// « Se connecter », in place of « Autoriser ».
    pub const CONNECT: Tr = Tr("auth-network-connect");
    /// The line under the field when the secret given before was refused.
    pub const WRONG: Tr = Tr("auth-network-wrong");
    pub const DETAIL_CONNECTION: Tr = Tr("auth-network-detail-connection");
    pub const DETAIL_SECRET: Tr = Tr("auth-network-detail-secret");

    /// Whether `action` is one of the agent's.
    pub fn is(action: &str) -> bool {
        [ENTERPRISE, VPN, OTHER].contains(&action)
    }

    /// The title of the question `action`.
    pub fn title(action: &str) -> Option<Tr> {
        match action {
            ENTERPRISE => Some(Tr("auth-network-enterprise")),
            VPN => Some(Tr("auth-network-vpn")),
            OTHER => Some(Tr("auth-network-other")),
            _ => None,
        }
    }

    /// The sentence under the title: who asks, by its name, and what when it is not the
    /// usual password.
    pub fn needed(action: &str, name: &str, secret: &str) -> String {
        if !secret.is_empty() && !USUAL.contains(&secret) {
            return crate::t!("auth-network-needed-secret", name = name, secret = secret);
        }
        match action {
            ENTERPRISE => crate::t!("auth-network-needed-enterprise", name = name),
            VPN => crate::t!("auth-network-needed-vpn", name = name),
            _ => crate::t!("auth-network-needed-other", name = name),
        }
    }
}

/// The questions of the keyring's prompter (lot UX-04): what `gnome-keyring-daemon` and
/// GnuPG's `pinentry` ask through gcr's prompter, served by the session
/// (`system_services::prompter`), which names each by an action of ours. The title and the
/// sentence are the caller's, in the session's language already; ours fill what it leaves
/// empty.
pub mod keyring {
    use crate::i18n::Tr;
    use std::time::Duration;

    pub const PASSWORD: &str = "org.sherlockos.keyring.password";
    pub const NEW: &str = "org.sherlockos.keyring.new-password";
    pub const CONFIRM: &str = "org.sherlockos.keyring.confirm";

    /// How long a yes-or-no question shows before a click may accept it: it can come by
    /// itself, over what the user was doing (the consent window's delay, ADR 0031).
    pub const ARMING: Duration = Duration::from_millis(600);

    /// The field of a new password, and the one where it is typed again.
    pub const FIELD_NEW: Tr = Tr("auth-keyring-field-new");
    pub const FIELD_AGAIN: Tr = Tr("auth-keyring-field-again");
    /// The line under the fields while the two differ.
    pub const DIFFERENT: Tr = Tr("auth-keyring-different");
    /// The line under the field when the caller says the password was wrong without a word
    /// of its own.
    pub const WRONG: Tr = Tr("auth-keyring-wrong");
    pub const UNLOCK: Tr = Tr("auth-keyring-unlock");
    pub const CONTINUE: Tr = Tr("auth-keyring-continue");
    pub const DETAIL_CALLER: Tr = Tr("auth-keyring-detail-caller");
    pub const DETAIL_TITLE: Tr = Tr("auth-keyring-detail-title");

    /// Whether `action` is one of the prompter's.
    pub fn is(action: &str) -> bool {
        [PASSWORD, NEW, CONFIRM].contains(&action)
    }

    /// The title of a question whose caller gives none.
    pub fn title(action: &str) -> Tr {
        match action {
            NEW => Tr("auth-keyring-title-new"),
            CONFIRM => Tr("auth-keyring-title-confirm"),
            _ => Tr("auth-keyring-title"),
        }
    }

    /// The sentence under the title when the caller gives none: the program that asks, by
    /// the name of its executable.
    pub fn needed(program: &str) -> String {
        match program.is_empty() {
            true => Tr("auth-keyring-needed").get().to_owned(),
            false => crate::t!("auth-keyring-needed-by", program = program),
        }
    }

    /// The button that answers when the caller names none.
    pub fn accept(action: &str) -> Tr {
        match action {
            PASSWORD => UNLOCK,
            _ => CONTINUE,
        }
    }
}

/// The questions of the session's Bluetooth agent (lot UX-06): a device that asks to pair
/// with a code, and a service of a paired device that asks to connect. The agent
/// (`system_services::bluetooth_agent`) names each by an action of ours. No password is
/// typed: the sheet shows the code, and a click answers.
pub mod bluetooth {
    use std::time::Duration;

    use crate::i18n::Tr;

    /// Both sides show the same code.
    pub const CONFIRM: &str = "org.sherlockos.bluetooth.confirm";
    /// A code to type on the device.
    pub const TYPE: &str = "org.sherlockos.bluetooth.type";
    /// A code the device asks for: nothing to answer.
    pub const SHOW: &str = "org.sherlockos.bluetooth.show";
    /// A service of a paired device.
    pub const SERVICE: &str = "org.sherlockos.bluetooth.service";

    /// The size of the code, and the room between its two halves.
    pub fn code_size() -> f32 {
        crate::typography::scaled(32.0)
    }
    pub const CODE_PADDING: f32 = 14.0;
    /// How long the question shows before its answer can be clicked: it comes without
    /// having been asked for, and a click meant for what was under it must not accept.
    pub const ARMING: Duration = crate::consent::ARMING;

    /// « Ne confirme que si… », under the code.
    pub const CAUTION: Tr = Tr("auth-bluetooth-caution");
    pub const DETAIL_DEVICE: Tr = Tr("auth-bluetooth-detail-device");
    pub const DETAIL_ADDRESS: Tr = Tr("auth-bluetooth-detail-address");
    pub const DETAIL_SERVICE: Tr = Tr("auth-bluetooth-detail-service");

    /// Whether `action` is one of the agent's.
    pub fn is(action: &str) -> bool {
        [CONFIRM, TYPE, SHOW, SERVICE].contains(&action)
    }

    /// The title of the question `action`.
    pub fn title(action: &str) -> Option<Tr> {
        match action {
            CONFIRM | TYPE | SHOW => Some(Tr("auth-bluetooth-pair")),
            SERVICE => Some(Tr("auth-bluetooth-service")),
            _ => None,
        }
    }

    /// The sentence of a service, from its UUID (the sixteen bits BlueZ gives in full).
    fn service(uuid: &str, name: &str) -> String {
        match uuid.get(4..8).unwrap_or_default() {
            "1108" | "110a" | "110b" | "110c" | "110d" | "110e" | "110f" | "1112" | "111e"
            | "111f" | "184e" | "1850" => crate::t!("auth-bluetooth-service-audio", name = name),
            "1124" | "1812" => crate::t!("auth-bluetooth-service-input", name = name),
            "1105" | "1106" => crate::t!("auth-bluetooth-service-files", name = name),
            "1103" | "1115" | "1116" | "1117" => {
                crate::t!("auth-bluetooth-service-network", name = name)
            }
            "112e" | "112f" | "1130" | "1132" | "1133" | "1134" => {
                crate::t!("auth-bluetooth-service-phone", name = name)
            }
            _ => crate::t!("auth-bluetooth-service-other", name = name),
        }
    }

    /// The sentence under the title: which device, by the name it gives, and what it wants.
    pub fn needed(action: &str, name: &str, uuid: &str) -> String {
        match action {
            CONFIRM => crate::t!("auth-bluetooth-needed-confirm", name = name),
            TYPE => crate::t!("auth-bluetooth-needed-type", name = name),
            SHOW => crate::t!("auth-bluetooth-needed-show", name = name),
            _ => service(uuid, name),
        }
    }

    /// The button that accepts, when there is something to accept.
    pub fn accept(action: &str) -> Option<Tr> {
        match action {
            CONFIRM | TYPE => Some(Tr("auth-bluetooth-confirm")),
            SERVICE => Some(Tr("auth-allow")),
            _ => None,
        }
    }

    /// The other button: « Refuser », or « Fermer » for a code only shown.
    pub fn refuse(action: &str) -> Tr {
        match action {
            SHOW => Tr("auth-bluetooth-close"),
            _ => Tr("auth-bluetooth-refuse"),
        }
    }

    /// A code as it reads best: six digits in two halves, anything else as it is.
    pub fn spaced(code: &str) -> String {
        match code.len() == 6 && code.is_ascii() {
            true => format!("{} {}", &code[..3], &code[3..]),
            false => code.to_owned(),
        }
    }
}

pub mod text {
    use crate::i18n::Tr;

    /// The title when polkit says nothing of the action.
    pub const TITLE: Tr = Tr("auth-title");
    /// Under the title, when no application is known.
    pub const NEEDED: Tr = Tr("auth-needed");
    pub const PASSWORD: Tr = Tr("auth-password");
    pub const SHOW: Tr = Tr("auth-show");
    pub const HIDE: Tr = Tr("auth-hide");
    pub const CANCEL: Tr = Tr("auth-cancel");
    pub const ALLOW: Tr = Tr("auth-allow");
    pub const DETAILS: Tr = Tr("auth-details");
    /// The line under the field.
    pub const WRONG: Tr = Tr("auth-wrong");
    pub const CHECKING: Tr = Tr("auth-checking");
    pub const FINGERPRINT: Tr = Tr("auth-fingerprint");
    pub const FINGERPRINT_FAILED: Tr = Tr("auth-fingerprint-failed");
    pub const ALLOWED: Tr = Tr("auth-allowed");
    /// The labels of the details.
    pub const DETAIL_ACTION: Tr = Tr("auth-detail-action");
    pub const DETAIL_COMMAND: Tr = Tr("auth-detail-command");
    pub const DETAIL_UNIT: Tr = Tr("auth-detail-unit");
    pub const DETAIL_MESSAGE: Tr = Tr("auth-detail-message");

    /// « Control Room a besoin de ton mot de passe. »
    pub fn needed_by(app: &str) -> String {
        crate::t!("auth-needed-by", app = app)
    }

    /// « Pour le compte : marie », when the password asked is another account's.
    pub fn account(user: &str) -> String {
        crate::t!("auth-account", user = user)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_action_is_found_by_its_name_its_suffix_or_its_family() {
        let key = |name: &str| action(name).map(Tr::key);
        assert_eq!(
            key("org.sherlockos.update.settings"),
            Some("auth-action-update-settings")
        );
        // udisks names the same action for a system disk and another seat.
        assert_eq!(
            key("org.freedesktop.udisks2.filesystem-mount-system"),
            Some("auth-action-mount")
        );
        assert_eq!(
            key("org.freedesktop.udisks2.modify-device"),
            Some("auth-action-disk")
        );
        // The precise entry before its family.
        assert_eq!(
            key("org.freedesktop.NetworkManager.settings.modify.system"),
            Some("auth-action-network-all")
        );
        assert_eq!(
            key("org.freedesktop.NetworkManager.network-control"),
            Some("auth-action-network")
        );
        // A name that only starts like another is not it.
        assert_eq!(key("org.sherlockos.update.settingsX"), None);
        assert_eq!(key("com.example.unknown"), None);
    }

    #[test]
    fn a_service_is_named_by_what_is_asked_of_it() {
        crate::i18n::set_thread_language(Some(crate::i18n::Language::French));
        assert_eq!(
            unit_action("cups.service", "restart").as_deref(),
            Some("Redémarrer le service cups")
        );
        assert_eq!(
            unit_action("sherlockos-update-now.service", "start").as_deref(),
            Some("Mettre à jour le système")
        );
        assert_eq!(
            unit_action(
                "sherlockos-app@add-flathub:org.x.Y-0123456789abcdef.service",
                "start"
            )
            .as_deref(),
            Some("Installer une application")
        );
        assert_eq!(unit_action("", "start"), None);
        assert_eq!(unit_action("cups.service", "kill"), None);
    }

    #[test]
    fn the_glyphs_are_svg_paths() {
        let document = glyph(FINGERPRINT);
        assert!(document.starts_with("<svg") && document.contains("stroke-width"));
        assert!(!FINGERPRINT.contains("  "), "the path is on one line");
    }
}
