//! The installed applications, read by `mime-apps`: every desktop entry that is not hidden
//! from menus (`NoDisplay`), deleted (`Hidden`) or missing its program (`TryExec`). Their icons
//! come from `icon-theme`, looked up the first time an application is shown.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Mutex;

use icon_theme::Lookup;
use mime_apps::{Catalog, DesktopEntry, Dirs};
use sherlock_ui::launcher::{self as look, text};

use crate::search::Haystack;
use crate::source::{Action, Command, Hit, Query, Source, Tile};
use crate::synonyms;

/// The applications and what they are called, folded once.
#[derive(Debug, Default)]
pub struct Apps {
    catalog: Catalog,
    names: Vec<Haystack>,
    /// Where the icons are; none: every application shows its initial.
    icons: Option<Lookup>,
    /// Side the icons are drawn at, and the scale they are looked up for.
    icon_size: (u32, u32),
    /// Icons already looked up, by icon name.
    found: Mutex<HashMap<String, Option<PathBuf>>>,
    /// `sherlockos-gpu-run`, when the machine has a dedicated card.
    gpu_run: Option<PathBuf>,
    /// The applications started from the launcher, and when it was read (lot A-45).
    recents: crate::recents::Recents,
    now: u64,
}

impl Apps {
    /// Reads the applications under `dirs`, names in `locales` when they have one.
    /// `Terminal=true` entries run in `terminal`, and are left out without one.
    /// The games and their launchers are left out unless `games.conf` shows them on the desktop
    /// (issue #944), read again at each load: the launcher loads its sources at each opening.
    pub fn load(dirs: &Dirs, locales: &[String], terminal: Option<Vec<OsString>>) -> Self {
        let games = desktop_config::games::on_desktop(|key| std::env::var_os(key));
        Self::showing(mime_apps::read_applications(dirs, locales), terminal, games)
    }

    pub fn new(entries: Vec<DesktopEntry>, terminal: Option<Vec<OsString>>) -> Self {
        Self::showing(entries, terminal, false)
    }

    /// `new`, the games and the launchers kept when `games` (the setting of issue #944).
    pub fn showing(
        entries: Vec<DesktopEntry>,
        terminal: Option<Vec<OsString>>,
        games: bool,
    ) -> Self {
        let applications: Vec<DesktopEntry> = entries
            .into_iter()
            .filter(|app| {
                !app.no_display
                    && (!app.terminal || terminal.is_some())
                    // The launchers and the games belong to the game mode (ADR 0062), unless
                    // the user shows them on the desktop too.
                    && (games || !app.is_game_related())
            })
            .collect();
        let names = applications
            .iter()
            .map(|app| {
                let synonyms = synonyms::of(
                    &app.id,
                    &app.name,
                    app.generic_name.as_deref(),
                    &app.keywords,
                    &app.categories,
                );
                Haystack::new(&app.name, app.generic_name.as_deref(), &app.keywords)
                    .with_synonyms(&synonyms)
            })
            .collect();
        let catalog = Catalog {
            applications,
            terminal,
            ..Catalog::default()
        };
        Self {
            catalog,
            names,
            icons: None,
            icon_size: (look::APP_ICON as u32, look::ICON_SCALE),
            found: Mutex::default(),
            gpu_run: None,
            recents: crate::recents::Recents::default(),
            now: 0,
        }
    }

    /// Ranks the matches by `recents` at `now`, and shows its latest on an empty query.
    pub fn with_recents(mut self, recents: crate::recents::Recents, now: u64) -> Self {
        self.recents = recents;
        self.now = now;
        self
    }

    /// The hit of `app`; none when it cannot start.
    fn hit(&self, app: &DesktopEntry) -> Option<Hit> {
        Some(Hit {
            title: app.name.clone(),
            subtitle: app.generic_name.clone(),
            tile: Tile::App(self.icon(app)),
            app: Some(short_id(&app.id).to_owned()),
            action: Action::Start(self.start(app)?),
            actions: Vec::new(),
        })
    }

    /// Shows the icons `lookup` finds.
    pub fn with_icons(mut self, lookup: Lookup) -> Self {
        self.icons = Some(lookup);
        self
    }

    /// Looks the icons up for `size` at `scale`: the applications view draws them larger.
    pub fn with_icon_size(mut self, size: u32, scale: u32) -> Self {
        self.icon_size = (size, scale);
        self
    }

    /// The icon file of `app`, looked up once.
    pub fn icon(&self, app: &DesktopEntry) -> Option<PathBuf> {
        let (lookup, name) = (self.icons.as_ref()?, app.icon.as_deref()?);
        let mut found = self.found.lock().ok()?;
        let (size, scale) = self.icon_size;
        found
            .entry(name.to_owned())
            .or_insert_with(|| lookup.find(name, size, scale))
            .clone()
    }

    /// The applications as the open windows are told apart, and their icons (lot A-55).
    pub fn owners(&self) -> crate::open_windows::Owners {
        let entries = self
            .catalog
            .applications
            .iter()
            .map(|app| {
                (
                    short_id(&app.id).to_owned(),
                    app.name.clone(),
                    app.exec.clone(),
                    app.icon.clone(),
                )
            })
            .collect();
        crate::open_windows::Owners::new(entries, self.icons.clone(), self.icon_size)
    }

    /// Every application, with what it is called, in the order of the files.
    pub fn entries(&self) -> impl Iterator<Item = (&DesktopEntry, &Haystack)> {
        self.catalog.applications.iter().zip(&self.names)
    }

    /// What starts `app`, without a shell: its `Exec` (in a terminal for `Terminal=true`), in
    /// its `Path`.
    pub fn start(&self, app: &DesktopEntry) -> Option<Command> {
        let (program, args) = self.catalog.command(app, &[])?;
        let command = Command {
            program,
            args,
            dir: app.working_dir.clone(),
            app: Some(app.id.clone()),
        };
        // `PrefersNonDefaultGPU=true`: on the dedicated card, when the machine has one.
        let runner = dock::launch::runner_for(
            app.prefers_dedicated_gpu,
            dock::launch::What::App,
            self.gpu_run.as_deref(),
        );
        Some(match runner {
            Some(gpu_run) => command.on_dedicated_gpu(gpu_run),
            None => command,
        })
    }

    /// What starts the dedicated card's programs (`sherlockos-gpu-run`), when the machine has
    /// such a card: the entries that prefer it start through it.
    pub fn with_gpu_run(mut self, gpu_run: Option<PathBuf>) -> Self {
        self.gpu_run = gpu_run;
        self
    }

    /// `sherlockos-gpu-run`, when the machine has a dedicated card (read from `/sys/class/drm`).
    pub fn detect_gpu_run() -> Option<PathBuf> {
        dock::launch::dedicated_runner()
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

impl Source for Apps {
    fn section(&self) -> &'static str {
        text::APPLICATIONS.get()
    }

    /// Best score first, an application started often and lately gaining up to
    /// `recents::MAX_BOOST` (lot A-45); then by folded name, then by desktop id: the order never
    /// depends on the order of the files.
    fn search(&self, query: &Query, limit: usize) -> Vec<Hit> {
        let terms = &query.terms;
        let mut found: Vec<(u32, &Haystack, &DesktopEntry)> = self
            .names
            .iter()
            .zip(&self.catalog.applications)
            .filter_map(|(name, app)| {
                let boost = self.recents.boost(short_id(&app.id), self.now);
                Some((name.score(terms)? + boost, name, app))
            })
            .collect();
        found.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.1.name().cmp(b.1.name()))
                .then_with(|| a.2.id.cmp(&b.2.id))
        });
        found
            .into_iter()
            .filter_map(|(_, _, app)| self.hit(app))
            .take(limit)
            .collect()
    }

    /// The applications started last that are still installed and shown.
    fn recent(&self, limit: usize) -> Vec<Hit> {
        self.recents
            .latest()
            .filter_map(|id| {
                let app = self
                    .catalog
                    .applications
                    .iter()
                    .find(|app| short_id(&app.id) == id)?;
                self.hit(app)
            })
            .take(limit.min(crate::recents::SHOWN))
            .collect()
    }
}

/// A desktop id without `.desktop`: the dock's, the results' and the recents' id.
fn short_id(id: &str) -> &str {
    id.strip_suffix(".desktop").unwrap_or(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, name: &str, exec: &str, extra: &str) -> DesktopEntry {
        let text = format!("[Desktop Entry]\nType=Application\nName={name}\nExec={exec}\n{extra}");
        let path = PathBuf::from(format!("/apps/{id}"));
        mime_apps::entry::parse(id, &path, &text, &[]).expect("a valid entry")
    }

    fn titles(apps: &Apps, query: &str) -> Vec<String> {
        apps.search(&Query::new(query), 20)
            .into_iter()
            .map(|hit| hit.title)
            .collect()
    }

    #[test]
    fn games_and_launchers_are_not_listed_nor_found() {
        let entries = || {
            vec![
                entry(
                    "steam.desktop",
                    "Steam",
                    "steam %U",
                    "Categories=Network;\n",
                ),
                entry(
                    "a.desktop",
                    "Alpha Game",
                    "alpha",
                    "Categories=Game;ActionGame;\n",
                ),
                entry("b.desktop", "Alpha Link", "steam steam://rungameid/7", ""),
                entry(
                    "heroic.desktop",
                    "Alpha Heroic",
                    "heroic heroic://launch/x",
                    "",
                ),
                entry("c.desktop", "Alpha Notes", "notes", "Categories=Utility;\n"),
            ]
        };
        let apps = Apps::new(entries(), None);
        assert_eq!(apps.len(), 1);
        assert_eq!(titles(&apps, "alpha"), ["Alpha Notes"]);
        assert!(titles(&apps, "steam").is_empty());
        assert_eq!(apps.entries().count(), 1);
        // Issue #944: « Afficher les jeux et lanceurs sur le Bureau » lists and finds them all.
        let shown = Apps::showing(entries(), None, true);
        assert_eq!(shown.len(), 5);
        assert_eq!(titles(&shown, "steam"), ["Steam"]);
        assert!(titles(&shown, "alpha").contains(&String::from("Alpha Game")));
    }

    #[test]
    fn an_entry_that_prefers_the_dedicated_card_starts_through_gpu_run() {
        let entries = || {
            vec![
                entry("plain.desktop", "Plain", "plain --x", ""),
                entry(
                    "greedy.desktop",
                    "Greedy",
                    "greedy --y",
                    "PrefersNonDefaultGPU=true\n",
                ),
            ]
        };
        let command = |apps: &Apps, id: &str| {
            let (app, _) = apps.entries().find(|(app, _)| app.id == id).expect("entry");
            apps.start(app).expect("a command")
        };
        // A machine without a dedicated card: unchanged.
        let without = Apps::new(entries(), None);
        assert_eq!(command(&without, "greedy.desktop").program, "greedy");
        let runner = PathBuf::from("/usr/lib/sherlockos/sherlockos-gpu-run");
        let with = Apps::new(entries(), None).with_gpu_run(Some(runner.clone()));
        let greedy = command(&with, "greedy.desktop");
        assert_eq!(greedy.program, runner.as_os_str());
        assert_eq!(greedy.args, ["greedy", "--y"]);
        assert_eq!(greedy.app.as_deref(), Some("greedy.desktop"));
        let plain = command(&with, "plain.desktop");
        assert_eq!(
            (plain.program.as_os_str(), plain.args),
            ("plain".as_ref(), vec!["--x".into()])
        );
    }
}
