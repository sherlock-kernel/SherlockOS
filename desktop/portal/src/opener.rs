//! `org.freedesktop.impl.portal.AppChooser` (lot UX-07c): « Ouvrir avec », the question
//! `xdg-desktop-portal` asks when an application opens a file or a link and several
//! applications can take it (`ChooseApplication`). GTK's backend drew it in a GTK dialog; it
//! is now the access sheet (`sherlock-portal --ask`, `asker.rs`) with a list: each
//! application's icon and name in the user's language, the last one chosen under the eye.
//!
//! The portal names the applications by their ids; their names and icons are read from the
//! desktop entries and the icon themes of the session, off the bus's thread. An id without an
//! entry is left out. Only an application of the list can be the answer, and only once the
//! sheet said `open <id>`. A sheet that cannot show, and a list of which nothing is
//! installed, hand the call to GTK's backend, which stays installed.

use std::{
    path::PathBuf,
    process::{Child, Command},
    sync::{Arc, Mutex},
};

use sherlock_ui::access::{Kind, MAX_CHOICES};
use zbus::{
    Connection,
    zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value},
};

use crate::access::{self, CANCELLED, Choice, FAILED, Options, Request, RequestObject, SUCCESS};

pub const INTERFACE: &str = "org.freedesktop.impl.portal.AppChooser";

/// The side an icon is looked up at, in pixels, and its scale: the list's
/// `access::CHOICE_ICON`, sharp on a screen at scale 2.
const ICON_SIZE: (u32, u32) = (32, 2);

/// The longest name shown of what is opened, in characters.
const MAX_WHAT: usize = 80;

/// What reads the applications of a list of ids: their names and icons.
pub type Known = Arc<dyn Fn(&[String]) -> Vec<Choice> + Send + Sync>;

/// An id as the desktop entries and the portal both write it: without `.desktop`.
fn bare(id: &str) -> &str {
    id.strip_suffix(".desktop").unwrap_or(id)
}

/// The applications of `ids` that `entry` knows (its name and the name of its icon), in the
/// portal's order, each with the file `icon` finds. An id nothing is known of is left out,
/// and one given twice is kept once.
pub fn choices(
    ids: &[String],
    entry: impl Fn(&str) -> Option<(String, Option<String>)>,
    icon: impl Fn(&str) -> Option<PathBuf>,
) -> Vec<Choice> {
    let mut found: Vec<Choice> = Vec::new();
    for id in ids {
        if found.len() >= MAX_CHOICES || found.iter().any(|choice| bare(&choice.id) == bare(id)) {
            continue;
        }
        let Some((name, picture)) = entry(bare(id)) else {
            continue;
        };
        let file = picture.as_deref().and_then(&icon);
        found.push(Choice {
            id: id.clone(),
            name,
            icon: file
                .map(|path| path.display().to_string())
                .unwrap_or_default(),
        });
    }
    found
}

/// Locales to try for application names, most specific first: `fr_FR`, then `fr` (as the
/// launcher reads them).
fn locales() -> Vec<String> {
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

/// The session's own applications: its desktop entries, its icon themes.
pub fn installed(ids: &[String]) -> Vec<Choice> {
    let home = std::env::var_os("HOME").map_or_else(PathBuf::new, PathBuf::from);
    let dirs = mime_apps::Dirs::from_env(&home);
    let data: Vec<PathBuf> = dirs.data().cloned().collect();
    let theme = icon_theme::user_theme(&dirs.config_home);
    let icons =
        icon_theme::session_lookup(&data, Some(&home), theme.as_deref()).context("Applications");
    let entries = mime_apps::read_applications(&dirs, &locales());
    choices(
        ids,
        |id| {
            entries
                .iter()
                .find(|entry| bare(&entry.id) == id)
                .map(|entry| (entry.name.clone(), entry.icon.clone()))
        },
        |name| icons.find(name, ICON_SIZE.0, ICON_SIZE.1),
    )
}

/// What is opened, as the sheet names it: the file's name; for a link, its scheme and its
/// host, never the whole address; nothing when the portal says neither.
pub fn what(options: &Options) -> String {
    let file = access::text(options, "filename");
    if !file.is_empty() {
        return file.chars().take(MAX_WHAT).collect();
    }
    let uri = access::text(options, "uri");
    let shown = match uri.split_once("://") {
        Some((scheme, rest)) => {
            let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
            // Whoever is named before « @ » is not the host: it is left out.
            let host = host.rsplit('@').next().unwrap_or_default();
            match host.is_empty() {
                true => String::new(),
                false => format!("{scheme}://{host}"),
            }
        }
        None => uri.split(['?', '#']).next().unwrap_or_default().to_owned(),
    };
    shown.chars().take(MAX_WHAT).collect()
}

/// The backend: each question in a sheet of its own.
pub struct AppChooser {
    /// The program that draws the sheet: this one, with `--ask`.
    sheet: PathBuf,
    /// The backend that takes what the sheet cannot ask.
    fallback: Option<String>,
    /// What reads the applications: the session's, or a test's.
    known: Known,
}

impl AppChooser {
    pub fn new(sheet: impl Into<PathBuf>, fallback: Option<&str>) -> Self {
        Self {
            sheet: sheet.into(),
            fallback: fallback.map(str::to_owned),
            known: Arc::new(installed),
        }
    }

    /// The same, with the applications read by `known`: the tests' fictitious ones.
    #[must_use]
    pub fn knowing(
        mut self,
        known: impl Fn(&[String]) -> Vec<Choice> + Send + Sync + 'static,
    ) -> Self {
        self.known = Arc::new(known);
        self
    }

    /// The same call to GTK's backend, its request closed with ours.
    async fn hand_over(
        &self,
        path: &OwnedObjectPath,
        app_id: &str,
        window: &str,
        choices: Vec<String>,
        options: Options,
        bus: &Connection,
    ) -> (u32, Options) {
        let Some(fallback) = &self.fallback else {
            return (FAILED, Options::new());
        };
        tracing::info!(fallback, "application choice handed to GTK's backend");
        let object = RequestObject {
            slot: Arc::default(),
            closed: Arc::default(),
            fallback: Some(fallback.clone()),
        };
        let _ = bus.object_server().at(path, object).await;
        let reply = bus
            .call_method(
                Some(fallback.as_str()),
                crate::OBJECT_PATH,
                Some(INTERFACE),
                "ChooseApplication",
                &(path, app_id, window, choices, options),
            )
            .await;
        let _ = bus.object_server().remove::<RequestObject, _>(path).await;
        match reply.and_then(|r| r.body().deserialize::<(u32, Options)>()) {
            Ok(answer) => answer,
            Err(err) => {
                tracing::warn!("application choice: GTK's backend failed too: {err}");
                (FAILED, Options::new())
            }
        }
    }
}

#[zbus::interface(name = "org.freedesktop.impl.portal.AppChooser")]
impl AppChooser {
    async fn choose_application(
        &self,
        handle: ObjectPath<'_>,
        app_id: String,
        parent_window: String,
        choices: Vec<String>,
        options: Options,
        #[zbus(connection)] bus: &Connection,
    ) -> (u32, Options) {
        let path = OwnedObjectPath::from(handle.clone());
        tracing::info!(app_id, count = choices.len(), "application choice asked");
        // The names and icons, read off the bus's thread: desktop entries and icon themes.
        let known = Arc::clone(&self.known);
        let ids = choices.clone();
        let listed = blocking::unblock(move || known(&ids)).await;
        if listed.is_empty() {
            tracing::warn!("application choice: none of the applications is known here");
            return self
                .hand_over(&path, &app_id, &parent_window, choices, options, bus)
                .await;
        }
        let request = Request {
            app_id: app_id.clone(),
            kind: Some(Kind::Open),
            subtitle: what(&options),
            chosen: access::text(&options, "last_choice"),
            choices: listed,
            ..Request::default()
        };
        let slot: Arc<Mutex<Option<Child>>> = Arc::default();
        let object = RequestObject {
            slot: Arc::clone(&slot),
            closed: Arc::default(),
            fallback: None,
        };
        let closed = Arc::clone(&object.closed);
        if let Err(err) = bus.object_server().at(&path, object).await {
            tracing::warn!("application choice request {path}: {err}");
        }
        let mut command = Command::new(&self.sheet);
        command.arg("--ask");
        let outcome =
            blocking::unblock(move || access::choose_with(command, &request, &slot)).await;
        let _ = bus.object_server().remove::<RequestObject, _>(&path).await;
        if *access::lock(&closed) {
            return (CANCELLED, Options::new());
        }
        match outcome {
            Ok(Some(id)) => {
                tracing::info!(app_id, chosen = id, "application chosen");
                let mut results = Options::new();
                if let Ok(value) = OwnedValue::try_from(Value::from(id.as_str())) {
                    results.insert(String::from("choice"), value);
                }
                (SUCCESS, results)
            }
            Ok(None) => {
                tracing::info!(app_id, "application choice cancelled");
                (CANCELLED, Options::new())
            }
            Err(err) => {
                tracing::warn!("application choice: {err}");
                self.hand_over(&path, &app_id, &parent_window, choices, options, bus)
                    .await
            }
        }
    }

    /// The frontend's word that the list changed while the sheet shows. The sheet keeps the
    /// list it was started with: an application installed meanwhile is in the next one.
    async fn update_choices(&self, handle: ObjectPath<'_>, choices: Vec<String>) {
        tracing::debug!(%handle, count = choices.len(), "application choices changed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    fn entry(id: &str) -> Option<(String, Option<String>)> {
        match id {
            "org.gnome.Evince" => Some((
                String::from("Visionneur de documents"),
                Some(String::from("org.gnome.Evince")),
            )),
            "firefox" => Some((String::from("Firefox"), Some(String::from("firefox")))),
            "sans-icone" => Some((String::from("Sans icône"), None)),
            _ => None,
        }
    }

    fn icon(name: &str) -> Option<PathBuf> {
        (name == "firefox").then(|| PathBuf::from("/usr/share/icons/firefox.svg"))
    }

    #[test]
    fn the_applications_keep_the_portal_s_order_and_what_is_not_installed_is_left_out() {
        let listed = choices(
            &ids(&[
                "firefox",
                "org.example.Absent",
                "org.gnome.Evince.desktop",
                "sans-icone",
                "firefox.desktop",
            ]),
            entry,
            icon,
        );
        let shown: Vec<(&str, &str, &str)> = listed
            .iter()
            .map(|c| (c.id.as_str(), c.name.as_str(), c.icon.as_str()))
            .collect();
        assert_eq!(
            shown,
            [
                ("firefox", "Firefox", "/usr/share/icons/firefox.svg"),
                // The id is given back as the portal wrote it; an icon no theme has: none.
                ("org.gnome.Evince.desktop", "Visionneur de documents", ""),
                ("sans-icone", "Sans icône", ""),
            ]
        );
        assert!(choices(&ids(&["org.example.Absent"]), entry, icon).is_empty());
        // A list without end is bounded.
        let many: Vec<String> = (0..500).map(|n| format!("app{n}")).collect();
        let all = choices(&many, |id| Some((id.to_owned(), None)), icon);
        assert_eq!(all.len(), MAX_CHOICES);
    }

    fn options(pairs: &[(&str, &str)]) -> Options {
        pairs
            .iter()
            .filter_map(|(key, text)| {
                let value = OwnedValue::try_from(Value::from(*text)).ok()?;
                Some(((*key).to_owned(), value))
            })
            .collect()
    }

    #[test]
    fn what_is_opened_is_a_file_s_name_or_a_link_s_host_never_its_whole_address() {
        assert_eq!(
            what(&options(&[("filename", "rapport.pdf")])),
            "rapport.pdf"
        );
        // The file's name comes before the address.
        let both = options(&[("filename", "a.txt"), ("uri", "file:///home/camille/a.txt")]);
        assert_eq!(what(&both), "a.txt");
        for (uri, shown) in [
            (
                "https://example.org/a/b?token=secret#part",
                "https://example.org",
            ),
            (
                "https://camille:secret@example.org/a",
                "https://example.org",
            ),
            (
                "mailto:camille@example.org?subject=Bonjour",
                "mailto:camille@example.org",
            ),
            ("file:///home/camille/a.txt", ""),
            ("", ""),
        ] {
            assert_eq!(what(&options(&[("uri", uri)])), shown, "{uri}");
        }
        let long = format!("https://{}.example.org/", "a".repeat(400));
        assert_eq!(
            what(&options(&[("uri", long.as_str())])).chars().count(),
            MAX_WHAT
        );
        assert_eq!(what(&Options::new()), "");
    }
}
