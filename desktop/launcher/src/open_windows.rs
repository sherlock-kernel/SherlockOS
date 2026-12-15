//! « Fenêtres » (lot A-55): the open windows found by their title or their application, as
//! Spotlight and GNOME's overview find them; choosing one brings it forward on its workspace,
//! as a click on the dock does. The windows come from the dock's sources
//! (`dock::windows::source`: our compositor's `sherlock_shell_v1`, else wlroots' list), read
//! by a thread of the process for as long as it lives, so that a resident launcher knows them
//! at once when it opens.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use dock::windows::{Control as _, Request, Window};
use icon_theme::Lookup;
use mime_apps::identity::{Candidate, WindowKeys};
use sherlock_ui::launcher::text;

use crate::search::fold;
use crate::source::{Action, Hit, Query, Source, Tile};

/// The windows shown at most.
pub const MAX_WINDOWS: usize = 3;

/// The windows of the session, kept up to date. Cheap to clone: the clones share the list.
#[derive(Debug, Clone, Default)]
pub struct Live(Arc<Mutex<Vec<Window>>>);

impl Live {
    /// Windows that never change: the tests'.
    pub fn fixed(list: Vec<Window>) -> Self {
        Self(Arc::new(Mutex::new(list)))
    }

    /// The session's, read by one thread for the whole process, started the first time.
    pub fn session() -> Self {
        static SESSION: OnceLock<Live> = OnceLock::new();
        SESSION
            .get_or_init(|| {
                let live = Self::default();
                let kept = live.clone();
                let spawned = std::thread::Builder::new()
                    .name("launcher-windows".into())
                    .spawn(move || {
                        let Some(mut source) = dock::windows::source() else {
                            return;
                        };
                        loop {
                            match source.read() {
                                Ok(windows) => kept.set(windows.list),
                                Err(error) => tracing::warn!(%error, "cannot read the windows"),
                            }
                            if !source.wait() {
                                kept.set(Vec::new());
                                return;
                            }
                        }
                    });
                if let Err(error) = spawned {
                    tracing::warn!(%error, "the open windows will not be found");
                }
                live
            })
            .clone()
    }

    fn set(&self, list: Vec<Window>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = list;
    }

    /// The windows now.
    pub fn list(&self) -> Vec<Window> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// Brings window `id` of the session forward: through the shell protocol while the session's
/// source runs, through wlroots' otherwise, as the dock does.
pub fn activate(id: u64) {
    match Live::session().list().into_iter().find(|w| w.id == id) {
        Some(window) => dock::windows::Auto.send_to(Request::Activate, &window),
        None => tracing::warn!(id, "the window is gone"),
    }
}

/// The installed applications as the windows are told apart (`mime_apps::identity`, without
/// reading their processes): their id, name, `Exec` and icon.
#[derive(Debug, Clone, Default)]
pub struct Owners {
    entries: Vec<(String, String, String, Option<String>)>,
    icons: Option<Lookup>,
    /// Side the icons are drawn at, and the scale they are looked up for.
    size: (u32, u32),
}

impl Owners {
    pub fn new(
        entries: Vec<(String, String, String, Option<String>)>,
        icons: Option<Lookup>,
        size: (u32, u32),
    ) -> Self {
        Self {
            entries,
            icons,
            size,
        }
    }

    /// The name and the icon of the application of `window`, when an installed one is.
    pub fn of(&self, window: &Window) -> Option<(&str, Option<PathBuf>)> {
        let candidates: Vec<Candidate> = self
            .entries
            .iter()
            .map(|(id, _, exec, _)| Candidate {
                id,
                wm_class: None,
                exec: Some(exec),
                no_display: false,
            })
            .collect();
        let keys = WindowKeys {
            app_id: &window.app_id,
            instance: &window.instance,
            pid: None,
        };
        let found = mime_apps::identity::owner(&keys, None, &candidates, &[])?;
        let (_, name, _, icon) = self.entries.get(found)?;
        let icon = match (&self.icons, icon) {
            (Some(lookup), Some(icon)) => lookup.find(icon, self.size.0, self.size.1),
            _ => None,
        };
        Some((name, icon))
    }
}

/// The open windows.
#[derive(Debug, Clone, Default)]
pub struct OpenWindows {
    live: Live,
    owners: Owners,
}

impl OpenWindows {
    pub fn new(live: Live, owners: Owners) -> Self {
        Self { live, owners }
    }
}

/// How well `terms` answer the window's `fields` (folded): every term starts a word of one of
/// them, the earlier fields counting more.
fn score(terms: &[String], fields: &[String]) -> Option<u32> {
    terms.iter().try_fold(0, |total, term| {
        let at = fields.iter().position(|field| {
            field.match_indices(term.as_str()).any(|(at, _)| {
                field[..at]
                    .chars()
                    .next_back()
                    .is_none_or(|c| !c.is_alphanumeric())
            })
        })?;
        Some(total + (fields.len() - at) as u32)
    })
}

impl Source for OpenWindows {
    fn section(&self) -> &'static str {
        text::WINDOWS.get()
    }

    /// Best score first, then the window used last.
    fn search(&self, query: &Query, limit: usize) -> Vec<Hit> {
        let mut found: Vec<(u32, u64, Hit)> = self
            .live
            .list()
            .into_iter()
            .filter_map(|window| {
                let owner = self.owners.of(&window);
                let app = owner
                    .as_ref()
                    .map_or_else(|| window.app_id.clone(), |(name, _)| (*name).to_owned());
                let fields = [fold(&window.title), fold(&app), fold(&window.app_id)];
                let score = score(&query.terms, &fields)?;
                let title = if window.title.trim().is_empty() {
                    app.clone()
                } else {
                    window.title.clone()
                };
                let hit = Hit {
                    title,
                    subtitle: Some(app),
                    tile: Tile::App(owner.and_then(|(_, icon)| icon)),
                    action: Action::Window(window.id),
                    app: None,
                    actions: Vec::new(),
                };
                Some((score, window.recency, hit))
            })
            .collect();
        found.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
        found
            .into_iter()
            .take(limit.min(MAX_WINDOWS))
            .map(|(_, _, hit)| hit)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(id: u64, app_id: &str, title: &str, recency: u64) -> Window {
        Window {
            title: title.into(),
            recency,
            ..Window::new(id, app_id, false)
        }
    }

    fn source() -> OpenWindows {
        let owners = Owners::new(
            vec![(
                "org.mozilla.firefox".into(),
                "Firefox".into(),
                "firefox %u".into(),
                None,
            )],
            None,
            (32, 1),
        );
        OpenWindows::new(
            Live::fixed(vec![
                window(
                    1,
                    "org.mozilla.firefox",
                    "Rapport annuel — Mozilla Firefox",
                    3,
                ),
                window(2, "org.kde.kate", "rapport.md — Kate", 5),
                window(3, "org.mozilla.firefox", "Météo — Mozilla Firefox", 1),
            ]),
            owners,
        )
    }

    fn found(query: &str) -> Vec<(String, Option<String>, Action)> {
        source()
            .search(&Query::new(query), 10)
            .into_iter()
            .map(|hit| (hit.title, hit.subtitle, hit.action))
            .collect()
    }

    #[test]
    fn a_window_is_found_by_its_title_or_its_application() {
        // Its title, without accents; the one used last first at the same score.
        let rapport = found("rapport");
        assert_eq!(rapport[0].2, Action::Window(2));
        assert_eq!(rapport[1].2, Action::Window(1));
        assert_eq!(found("meteo")[0].2, Action::Window(3));
        // Its application, by its installed name: both of Firefox's windows.
        let firefox = found("firefox");
        assert_eq!(firefox.len(), 2, "{firefox:?}");
        assert_eq!(firefox[0].1.as_deref(), Some("Firefox"));
        // Unknown to the installed applications: its app_id says it.
        assert_eq!(found("kate")[0].1.as_deref(), Some("org.kde.kate"));
        // Words must start, not hide in another.
        assert!(found("pport").is_empty());
    }

    #[test]
    fn three_at_most_and_none_without_windows() {
        let source = source();
        assert_eq!(source.search(&Query::new("o"), 10).len(), MAX_WINDOWS);
        let empty = OpenWindows::default();
        assert!(empty.search(&Query::new("firefox"), 10).is_empty());
        assert_eq!(source.section(), text::WINDOWS.get());
    }
}
