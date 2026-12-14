//! One application, one sheet (ADR 0065, lot ST-02): the components of every catalog merged by
//! their AppStream id, then by their desktop id when the ids differ, their sources in the order
//! SherlockOS, Arch, Flathub.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::installed::{Installation, Installed};
use crate::{Component, Source};

/// An application of the store: one sheet, one or more sources.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct App {
    /// The sources, SherlockOS first, then Arch, then Flathub; one of each at most.
    pub offers: Vec<Offer>,
}

/// One source of an application.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offer {
    /// What that source's catalog says of it.
    pub component: Component,
    /// Where it is installed from this source, if it is ([`App::mark`]).
    #[serde(skip)]
    pub installed: Option<Installation>,
}

impl App {
    /// The sheet's text: its first source's (Arch's over Flathub's, ADR 0065).
    pub fn main(&self) -> &Component {
        &self.offers[0].component
    }

    /// The AppStream id of its first source.
    pub fn id(&self) -> &str {
        &self.main().id
    }

    /// The offer of a source, if the application has one.
    pub fn offer(&self, source: &Source) -> Option<&Offer> {
        self.offers
            .iter()
            .find(|offer| rank(&offer.component.source) == rank(source))
    }

    /// The first source it is installed from, in the sources' order.
    pub fn installed(&self) -> Option<&Offer> {
        self.offers.iter().find(|offer| offer.installed.is_some())
    }

    /// Whether it comes with SherlockOS (the base or a module): shown and opened, never removed
    /// from the store.
    pub fn is_sherlockos(&self) -> bool {
        self.offer(&Source::SherlockOs).is_some()
    }

    /// The `<source>:<id>` `sherlockos-update app` takes for an offer: `arch:<package>`,
    /// `flathub:<app id>`; `None` for our own programs, never installed alone.
    pub fn target(offer: &Offer) -> Option<String> {
        let component = &offer.component;
        match &component.source {
            Source::SherlockOs => None,
            Source::Arch { .. } => component
                .pkgname
                .as_ref()
                .map(|name| format!("arch:{name}")),
            Source::Flathub => flatpak_app_id(component).map(|id| format!("flathub:{id}")),
        }
    }

    /// Marks each offer installed or not, from what the system holds.
    pub fn mark(&mut self, installed: &Installed) {
        for offer in &mut self.offers {
            offer.installed = installed.of(&offer.component);
        }
    }
}

/// The application id of a Flatpak reference: `app/<id>/<arch>/<branch>`.
pub(crate) fn flatpak_app_id(component: &Component) -> Option<&str> {
    let bundle = component.bundle.as_deref()?;
    let mut parts = bundle.split('/');
    match (parts.next(), parts.next()) {
        (Some("app"), Some(id)) if !id.is_empty() => Some(id),
        _ => None,
    }
}

/// A name in lower case without its accents: « Éditeur » sorts with the E.
fn sort_key(name: &str) -> String {
    name.to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'á' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'ç' => 'c',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ñ' => 'n',
            'ò' | 'ó' | 'ô' | 'ö' | 'õ' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ý' | 'ÿ' => 'y',
            other => other,
        })
        .collect()
}

/// The order of the sources on a sheet.
fn rank(source: &Source) -> u8 {
    match source {
        Source::SherlockOs => 0,
        Source::Arch { .. } => 1,
        Source::Flathub => 2,
    }
}

/// The keys an application is known by: its id and its desktop id, each with and without
/// `.desktop` (legacy AppStream ids are desktop ids: `krita.desktop`), in lower case.
fn keys(component: &Component) -> Vec<String> {
    let mut keys = Vec::with_capacity(4);
    for name in [Some(&component.id), component.desktop_id.as_ref()]
        .into_iter()
        .flatten()
    {
        let name = name.to_lowercase();
        if let Some(bare) = name.strip_suffix(".desktop") {
            keys.push(bare.to_owned());
        }
        keys.push(name);
    }
    keys.dedup();
    keys
}

/// Merges the components of every catalog into applications. A component joins the
/// application whose id is its id; otherwise one whose desktop id is its own; otherwise it
/// starts one. A second component of a source an application already has is left out (the same
/// application in two of Arch's repositories, or in the system's and a user's Flathub catalog:
/// the first given is kept). The applications come sorted by name, case and accents ignored.
pub fn merge(components: impl IntoIterator<Item = Component>) -> Vec<App> {
    let mut components: Vec<Component> = components.into_iter().collect();
    // A stable sort: within a source, the catalogs' order is kept.
    components.sort_by_key(|component| rank(&component.source));
    let mut apps: Vec<App> = Vec::new();
    let mut by_id: HashMap<String, usize> = HashMap::new();
    let mut by_desktop: HashMap<String, usize> = HashMap::new();
    for component in components {
        let id = component.id.to_lowercase();
        let found = by_id.get(&id).copied().or_else(|| {
            keys(&component)
                .iter()
                .find_map(|key| by_desktop.get(key).copied())
        });
        let index = match found {
            Some(index) => {
                let app = &mut apps[index];
                if app.offer(&component.source).is_some() {
                    continue;
                }
                index
            }
            None => {
                apps.push(App { offers: Vec::new() });
                apps.len() - 1
            }
        };
        by_id.entry(id).or_insert(index);
        for key in keys(&component) {
            by_desktop.entry(key).or_insert(index);
        }
        apps[index].offers.push(Offer {
            component,
            installed: None,
        });
    }
    apps.sort_by_cached_key(|app| sort_key(&app.main().name));
    apps
}
