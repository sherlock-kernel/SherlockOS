//! An application stopped because memory was full, told (lot Q-330, `docs/memory.md`).
//!
//! When memory runs out, `systemd-oomd` stops the cgroup that causes the pressure (an
//! application's scope, a build, a Wine installer) before the kernel has to, and the kernel's OOM
//! killer stops the largest application if it acts first. Either way the user's systemd manager
//! logs it in the user's journal, with the unit and one of two message ids of systemd's catalog.
//! `sherlockos-memory-watch` follows those lines (`journalctl --user --follow`) and shows a
//! notification « Mémoire saturée : Firefox a été arrêtée pour garder le système réactif », as
//! macOS's « Votre système n'a plus de mémoire d'application » and ChromeOS's tab discards do:
//! an application that disappears is never left unexplained.
//!
//! The application's name comes from its unit: our scopes `app-sherlockos-<id>-<n>.scope`
//! (`mime_apps::launch`) and Flatpak's `app-flatpak-<id>-<n>.scope` name a desktop entry, whose
//! name is shown; a service is shown by its unit's name. One notification per unit within
//! `QUIET`: the kernel kills a browser's processes one by one, and oomd's and the kernel's
//! messages can both come for the same unit.

pub mod pressure;

use std::collections::HashMap;
use std::time::{Duration, Instant};

use mime_apps::DesktopEntry;

/// systemd's catalog: « systemd-oomd killed one or more processes in unit @UNIT@ ».
pub const OOMD_KILL: &str = "d989611b15e44c9dbf31e3c81256e4ed";
/// systemd's catalog: « A process of @UNIT@ unit has been killed by the OOM killer ».
pub const KERNEL_KILL: &str = "fe6faa94e7774663a0da52717891d8ef";
/// One notification per unit within this time.
pub const QUIET: Duration = Duration::from_secs(60);

/// Who stopped the unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Killer {
    /// systemd-oomd, on memory pressure or swap use.
    Oomd,
    /// The kernel's OOM killer.
    Kernel,
}

/// A unit some of whose processes were stopped because memory was full.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kill {
    /// The unit's name, `app-sherlockos-firefox-1a2b3c4d.scope`.
    pub unit: String,
    pub by: Killer,
}

/// The kill a line of `journalctl --output=json` tells, if it tells one.
pub fn parse(line: &str) -> Option<Kill> {
    let value: serde_json::Value = serde_json::from_str(line).ok()?;
    let by = match value.get("MESSAGE_ID")?.as_str()? {
        OOMD_KILL => Killer::Oomd,
        KERNEL_KILL => Killer::Kernel,
        _ => return None,
    };
    let unit = ["USER_UNIT", "UNIT"]
        .iter()
        .find_map(|field| value.get(*field)?.as_str())
        .map(str::trim)
        .filter(|unit| !unit.is_empty())?;
    Some(Kill {
        unit: unit.to_owned(),
        by,
    })
}

/// What a unit stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Subject {
    /// An application with a desktop entry: its desktop id, without `.desktop`.
    Application(String),
    /// Anything else: a name to show as it is.
    Other(String),
}

/// What `unit` stands for.
pub fn subject(unit: &str) -> Subject {
    if let Some(id) = mime_apps::identity::scope_id(unit) {
        return Subject::Application(id);
    }
    if let Some(id) = unit
        .strip_prefix("app-flatpak-")
        .and_then(|rest| rest.strip_suffix(".scope"))
        .and_then(|rest| rest.rsplit_once('-'))
        .map(|(id, _)| id)
        .filter(|id| !id.is_empty())
    {
        return Subject::Application(id.to_owned());
    }
    let stem = unit
        .strip_suffix(".service")
        .or_else(|| unit.strip_suffix(".scope"))
        .unwrap_or(unit);
    // A service the session bus started, `dbus-:1.2-org.sherlockos.Share1@0`: its bus name.
    let stem = stem
        .strip_prefix("dbus-:")
        .and_then(|rest| rest.split_once('-'))
        .map_or(stem, |(_, name)| name);
    let stem = stem.split_once('@').map_or(stem, |(name, _)| name);
    Subject::Other(stem.to_owned())
}

/// The name to show for `unit`: its application's, in the user's language, from `entries`.
pub fn name(unit: &str, entries: &[DesktopEntry]) -> String {
    match subject(unit) {
        Subject::Application(id) => {
            let file = format!("{id}.desktop");
            entries
                .iter()
                .find(|entry| entry.id == file)
                .map(|entry| entry.name.trim().to_owned())
                .filter(|name| !name.is_empty())
                .unwrap_or(id)
        }
        Subject::Other(name) => name,
    }
}

/// The notification's title and body for the application `app`.
pub fn notice(app: &str) -> (String, String) {
    (
        sherlock_ui::memory::FULL.get().to_owned(),
        sherlock_ui::memory::stopped(app),
    )
}

/// The warning's title, body and button for the application `app` holding `bytes`.
pub fn warning(app: &str, bytes: u64) -> (String, String, String) {
    (
        sherlock_ui::memory::LOW.get().to_owned(),
        sherlock_ui::memory::heaviest(app, bytes),
        sherlock_ui::memory::close(app),
    )
}

/// The units already told, so that one stop gives one notification.
#[derive(Debug, Default)]
pub struct Told {
    at: HashMap<String, Instant>,
}

impl Told {
    /// Whether `unit` is to be told at `now`: not within `QUIET` of the last time.
    pub fn first(&mut self, unit: &str, now: Instant) -> bool {
        self.at
            .retain(|_, at| now.saturating_duration_since(*at) < QUIET);
        if self.at.contains_key(unit) {
            return false;
        }
        self.at.insert(unit.to_owned(), now);
        true
    }
}

/// Locales to try for application names, most specific first: `fr_FR`, then `fr`.
pub fn locales() -> Vec<String> {
    let raw = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|key| std::env::var(key).ok().filter(|v| !v.is_empty()))
        .unwrap_or_default();
    let base = raw.split(['.', '@']).next().unwrap_or_default();
    match base.split_once('_') {
        _ if base.is_empty() || base == "C" || base == "POSIX" => Vec::new(),
        Some((language, _)) => vec![base.to_owned(), language.to_owned()],
        None => vec![base.to_owned()],
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use sherlock_ui::i18n::{Language, set_thread_language};

    use super::*;

    fn entry(id: &str, name: &str) -> DesktopEntry {
        let text = format!("[Desktop Entry]\nType=Application\nName={name}\nExec=true\n");
        mime_apps::entry::parse(id, &PathBuf::from(id), &text, &[]).unwrap()
    }

    #[test]
    fn the_journal_lines_of_a_kill_are_read() {
        let kernel = r#"{"MESSAGE_ID":"fe6faa94e7774663a0da52717891d8ef","USER_UNIT":"app-flatpak-app.zen_browser.zen-528482248.scope","MESSAGE":"app-flatpak-app.zen_browser.zen-528482248.scope: The kernel OOM killer killed some processes in this unit."}"#;
        assert_eq!(
            parse(kernel),
            Some(Kill {
                unit: "app-flatpak-app.zen_browser.zen-528482248.scope".into(),
                by: Killer::Kernel,
            })
        );
        let oomd = r#"{"MESSAGE_ID":"d989611b15e44c9dbf31e3c81256e4ed","USER_UNIT":"app-sherlockos-inquiry-a32fb520.scope"}"#;
        assert_eq!(parse(oomd).map(|kill| kill.by), Some(Killer::Oomd));
        let system = r#"{"MESSAGE_ID":"d989611b15e44c9dbf31e3c81256e4ed","UNIT":"docker.service"}"#;
        assert_eq!(
            parse(system).map(|kill| kill.unit),
            Some("docker.service".into())
        );
        assert_eq!(
            parse(r#"{"MESSAGE_ID":"other","USER_UNIT":"a.service"}"#),
            None
        );
        assert_eq!(
            parse(r#"{"MESSAGE_ID":"fe6faa94e7774663a0da52717891d8ef"}"#),
            None
        );
        assert_eq!(parse("not json"), None);
    }

    #[test]
    fn a_unit_names_its_application_or_itself() {
        let entries = [
            entry("app.zen_browser.zen.desktop", "Zen Browser"),
            entry("inquiry.desktop", "Inquiry"),
        ];
        assert_eq!(
            name("app-flatpak-app.zen_browser.zen-528482248.scope", &entries),
            "Zen Browser"
        );
        assert_eq!(
            name("app-sherlockos-inquiry-a32fb520.scope", &entries),
            "Inquiry"
        );
        assert_eq!(
            name("app-sherlockos-code\\x2doss-0000002a.scope", &entries),
            "code-oss",
            "no entry: its desktop id"
        );
        assert_eq!(name("openrgb.service", &entries), "openrgb");
        assert_eq!(
            name("dbus-:1.2-org.sherlockos.Share1@0.service", &entries),
            "org.sherlockos.Share1"
        );
        assert_eq!(name("wine-installer.scope", &entries), "wine-installer");
    }

    #[test]
    fn one_stop_is_told_once() {
        let mut told = Told::default();
        let now = Instant::now();
        assert!(told.first("a.scope", now));
        assert!(!told.first("a.scope", now + Duration::from_secs(5)));
        assert!(told.first("b.scope", now + Duration::from_secs(5)));
        assert!(told.first("a.scope", now + QUIET + Duration::from_secs(1)));
    }

    #[test]
    fn the_notification_says_what_was_stopped_and_why() {
        set_thread_language(Some(Language::French));
        assert_eq!(
            notice("Zen Browser"),
            (
                "Mémoire saturée".to_owned(),
                "Zen Browser a été arrêtée pour garder le système réactif".to_owned()
            )
        );
        set_thread_language(Some(Language::English));
        assert_eq!(
            notice("Zen Browser").1,
            "Zen Browser was stopped to keep the system responsive"
        );
        set_thread_language(None);
    }

    #[test]
    fn the_warning_names_the_heaviest_application_and_offers_to_close_it() {
        set_thread_language(Some(Language::French));
        assert_eq!(
            warning("Zen Browser", 12_400_000_000),
            (
                "Mémoire presque saturée".to_owned(),
                "Zen Browser utilise 12,4 Go. Fermez-la pour libérer de la mémoire\u{a0}: sinon le \
                 système arrêtera l'application la plus lourde."
                    .to_owned(),
                "Fermer Zen Browser".to_owned()
            )
        );
        set_thread_language(Some(Language::English));
        assert_eq!(
            warning("Zen Browser", 12_400_000_000).2,
            "Close Zen Browser"
        );
        set_thread_language(None);
    }
}
