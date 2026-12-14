//! The store's applications as its window lists them (lot ST-04): the catalog of `app-catalog`
//! (`load_catalog`), each application with its names folded for the launcher's search (D-73) and
//! its category in the table the Applications view shares (`sherlock_ui::categories`).

use app_catalog::{App, Catalog, Source};
use app_search::search::{Haystack, terms};
use app_search::synonyms;
use sherlock_ui::categories::{self, Category};

/// An application of the store, ready to be searched and drawn.
#[derive(Debug, Clone)]
pub struct Entry {
    pub app: App,
    /// Its category in the store: « Jeux » for a `Game`, otherwise the Applications view's.
    pub category: Category,
    /// Its name, summary, keywords and categories folded, with the dictionary's terms.
    names: Haystack,
}

impl Entry {
    pub fn new(app: App) -> Self {
        // Every source's categories and keywords: Arch's catalog may lack what Flathub's has.
        let mut categories: Vec<String> = Vec::new();
        let mut keywords: Vec<String> = Vec::new();
        for offer in &app.offers {
            for category in &offer.component.categories {
                if !categories.contains(category) {
                    categories.push(category.clone());
                }
            }
            for keyword in &offer.component.keywords {
                if !keywords.contains(keyword) {
                    keywords.push(keyword.clone());
                }
            }
        }
        let main = app.main();
        let desktop_id = main.desktop_id.as_deref().unwrap_or(&main.id);
        let terms = synonyms::of(desktop_id, &main.name, None, &keywords, &categories);
        let summary = Some(main.summary.as_str()).filter(|s| !s.is_empty());
        let words: Vec<String> = keywords.iter().chain(&categories).cloned().collect();
        let names = Haystack::new(&main.name, summary, &words).with_synonyms(&terms);
        Self {
            category: categories::of_store(&categories),
            names,
            app,
        }
    }

    pub fn id(&self) -> &str {
        self.app.id()
    }

    pub fn name(&self) -> &str {
        &self.app.main().name
    }

    pub fn summary(&self) -> &str {
        &self.app.main().summary
    }

    pub fn installed(&self) -> bool {
        self.app.installed().is_some()
    }

    /// Its sources, in their order: SherlockOS, Arch, Flathub.
    pub fn sources(&self) -> impl Iterator<Item = &Source> {
        self.app.offers.iter().map(|offer| &offer.component.source)
    }
}

/// What a page lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// Every application.
    All,
    /// The applications of one category.
    Category(Category),
    /// The installed ones.
    Installed,
}

impl Scope {
    fn holds(self, entry: &Entry) -> bool {
        match self {
            Self::All => true,
            Self::Category(category) => entry.category == category,
            Self::Installed => entry.installed(),
        }
    }
}

/// Every application of the catalog, in its order (by name).
#[derive(Debug, Clone, Default)]
pub struct Shelf {
    entries: Vec<Entry>,
    /// A catalog was cut short by a bound: the window says so.
    pub truncated: bool,
    /// The catalogs that could not be read, for the journal.
    pub errors: Vec<String>,
    /// When the system's Flathub catalog was last written: its age is said past a week, and it
    /// is refreshed past a day (lot ST-06).
    pub flathub_updated: Option<std::time::SystemTime>,
}

impl Shelf {
    /// Folds every application of `catalog` for the search. Costs a few milliseconds for
    /// thousands: done off the interface thread, with the load.
    pub fn new(catalog: Catalog) -> Self {
        Self {
            entries: catalog.apps.into_iter().map(Entry::new).collect(),
            truncated: catalog.truncated,
            errors: catalog.errors,
            flathub_updated: catalog.flathub_updated,
        }
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn get(&self, index: usize) -> Option<&Entry> {
        self.entries.get(index)
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The place of the application whose AppStream id is `id`.
    pub fn position(&self, id: &str) -> Option<usize> {
        self.entries.iter().position(|entry| entry.id() == id)
    }

    /// The place of the application `--app` names: by its AppStream id, case ignored, else by
    /// the desktop id of one of its sources, with or without `.desktop` (the Applications view
    /// knows its applications by their desktop entries).
    pub fn locate(&self, id: &str) -> Option<usize> {
        let bare = |name: &str| name.strip_suffix(".desktop").unwrap_or(name).to_lowercase();
        let wanted = bare(id);
        if wanted.is_empty() {
            return None;
        }
        self.entries
            .iter()
            .position(|entry| entry.id().eq_ignore_ascii_case(id))
            .or_else(|| {
                self.entries.iter().position(|entry| {
                    entry.app.offers.iter().any(|offer| {
                        offer.component.desktop_id.as_deref().map(bare) == Some(wanted.clone())
                    })
                })
            })
    }

    /// The `most` latest released applications, newest first (lot ST-06b): by the latest
    /// release of their sources, none in the future, not SherlockOS's own.
    pub fn recent(&self, most: usize) -> Vec<usize> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let mut dated: Vec<(u64, usize)> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| {
                entry
                    .app
                    .offers
                    .iter()
                    .all(|o| o.component.source != Source::SherlockOs)
            })
            .filter_map(|(index, entry)| {
                let released = entry
                    .app
                    .offers
                    .iter()
                    .filter_map(|o| o.component.released)
                    .filter(|when| *when <= now)
                    .max()?;
                Some((released, index))
            })
            .collect();
        dated.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        dated
            .into_iter()
            .take(most)
            .map(|(_, index)| index)
            .collect()
    }

    /// How many applications `scope` holds.
    pub fn count(&self, scope: Scope) -> usize {
        self.entries.iter().filter(|e| scope.holds(e)).count()
    }

    /// The applications of `scope` that `query` finds, by their place: in the catalog's order
    /// for an empty query; otherwise the launcher's fuzzy search on the name, the summary, the
    /// keywords and the categories (accents and case ignored, the dictionary's synonyms), the
    /// installed ones first, then the best score, then the catalog's order.
    pub fn find(&self, query: &str, scope: Scope) -> Vec<usize> {
        let terms = terms(query);
        let held = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| scope.holds(entry));
        if terms.is_empty() {
            return held.map(|(index, _)| index).collect();
        }
        let mut found: Vec<(bool, u32, usize)> = held
            .filter_map(|(index, entry)| {
                Some((entry.installed(), entry.names.score(&terms)?, index))
            })
            .collect();
        found.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)).then(a.2.cmp(&b.2)));
        found.into_iter().map(|(.., index)| index).collect()
    }
}

#[cfg(test)]
mod tests {
    use app_catalog::{Bounds, load_catalog};

    use super::*;
    use crate::fixture;

    /// The fixture's catalog, in French.
    fn shelf() -> Shelf {
        let system = fixture::system("shelf");
        Shelf::new(load_catalog(
            &system.locations,
            &Bounds::default(),
            "fr_FR.UTF-8",
        ))
    }

    fn names(shelf: &Shelf, found: &[usize]) -> Vec<String> {
        found
            .iter()
            .map(|&i| shelf.get(i).unwrap().name().to_owned())
            .collect()
    }

    #[test]
    fn each_application_lands_in_one_category_of_the_store() {
        let shelf = shelf();
        assert_eq!(shelf.entries().len(), 20, "GIMP once, from both sources");
        let gimp = shelf.get(shelf.position("org.gimp.GIMP").unwrap()).unwrap();
        assert_eq!(gimp.sources().count(), 2);
        assert_eq!(gimp.category, Category::Creativity);
        assert_eq!(gimp.summary(), "Création et retouche d'images", "in French");
        let games = shelf.find("", Scope::Category(Category::Games));
        assert_eq!(
            names(&shelf, &games),
            ["Heroic Games Launcher", "Lutris", "Prism Launcher"]
        );
        assert_eq!(shelf.count(Scope::Category(Category::Internet)), 5);
        assert_eq!(shelf.count(Scope::All), 20);
        let installed = shelf.find("", Scope::Installed);
        assert_eq!(
            names(&shelf, &installed),
            ["GIMP", "Spotify", "Thunderbird"]
        );
        assert!(!shelf.truncated && shelf.errors.is_empty());
    }

    #[test]
    fn an_application_is_found_by_its_id_or_its_desktop_entry() {
        let shelf = shelf();
        let gimp = shelf.position("org.gimp.GIMP");
        assert!(gimp.is_some());
        assert_eq!(shelf.locate("org.gimp.gimp"), gimp, "case ignored");
        assert_eq!(shelf.locate("gimp.desktop"), gimp, "Arch's desktop entry");
        assert_eq!(shelf.locate("org.gimp.GIMP.desktop"), gimp, "Flathub's");
        assert_eq!(shelf.locate("gimp"), gimp);
        assert_eq!(shelf.locate("nothing.here"), None);
        assert_eq!(shelf.locate(""), None);
    }

    #[test]
    fn the_launchers_search_finds_by_every_word_installed_first() {
        let shelf = shelf();
        let find = |query: &str| names(&shelf, &shelf.find(query, Scope::All));
        // The name, fuzzy, case and accents ignored.
        assert_eq!(find("BLENDR"), ["Blender"]);
        assert_eq!(find("calculatrice")[0], "Calculatrice");
        // The summary, by its words: « Éditeur de texte avancé ».
        assert_eq!(find("editeur"), ["Kate"]);
        // A keyword, a category, a word of the dictionary (D-73).
        assert_eq!(find("minecraft"), ["Prism Launcher"]);
        assert_eq!(find("vectorgraphics"), ["Inkscape"]);
        assert!(find("navigateur").is_empty());
        let music = find("musique");
        assert_eq!(music[0], "Spotify", "installed, first");
        assert!(
            music.contains(&"Audacity".to_owned()),
            "by its Audio category"
        );
        // Installed first, before a better score.
        let messaging = find("messagerie");
        assert_eq!(messaging[0], "Thunderbird");
        assert!(messaging.contains(&"Discord".to_owned()));
        assert!(messaging.contains(&"Signal Desktop".to_owned()));
        // Every word must be found; a search keeps to its scope.
        assert!(find("gimp zoom").is_empty());
        assert!(
            shelf
                .find("jeux", Scope::Category(Category::Creativity))
                .is_empty()
        );
        assert_eq!(
            shelf.find("jeux", Scope::Category(Category::Games)).len(),
            3
        );
    }
}
