//! The application of each window (lot D-74): `mime_apps::identity`'s rules over the dock's
//! catalog, remembered. The icons, their dots, the clicks that bring windows forward and the
//! rectangles of the minimize animation all ask it, so that they agree.

use std::sync::{Arc, Mutex, PoisonError};

use mime_apps::identity::{Candidate, Resolver, WindowKeys};

use crate::entry::Catalog;
use crate::windows::Window;

/// What the rules read of an entry, owned.
#[derive(Debug, Clone)]
struct Keys {
    id: String,
    wm_class: Option<String>,
    exec: Option<String>,
    no_display: bool,
}

/// The entries of a catalog and the answers found for them. Cheap to clone: the clones share
/// their memory, and go to the threads that act on the windows.
#[derive(Clone, Default)]
pub struct Identities {
    entries: Arc<Vec<Keys>>,
    /// `None`: no catalog, every window is unknown (the tests' items, by their names alone).
    resolver: Option<Arc<Mutex<Resolver>>>,
}

impl std::fmt::Debug for Identities {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Identities")
            .field("entries", &self.entries.len())
            .finish_non_exhaustive()
    }
}

impl Identities {
    /// The rules over `catalog`, the processes read in `/proc`.
    pub fn new(catalog: &Catalog) -> Self {
        Self::with(catalog, Resolver::system())
    }

    /// The rules over `catalog`, with `resolver` (a fake `/proc` in tests).
    pub fn with(catalog: &Catalog, resolver: Resolver) -> Self {
        let entries = catalog
            .entries
            .iter()
            .map(|e| Keys {
                id: e.id.clone(),
                wm_class: e.wm_class.clone(),
                exec: e.exec.clone(),
                no_display: e.no_display,
            })
            .collect();
        Self {
            entries: Arc::new(entries),
            resolver: Some(Arc::new(Mutex::new(resolver))),
        }
    }

    /// The same rules over a new `catalog`, reading the same `/proc`, their memory empty.
    pub fn renewed(&self, catalog: &Catalog) -> Self {
        let resolver = match &self.resolver {
            Some(resolver) => resolver
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .fresh(),
            None => Resolver::system(),
        };
        Self::with(catalog, resolver)
    }

    /// The desktop id of the entry `window` belongs to; `None` when none does, or without a
    /// catalog.
    pub fn owner(&self, window: &Window) -> Option<String> {
        let resolver = self.resolver.as_ref()?;
        let candidates: Vec<Candidate> = self
            .entries
            .iter()
            .map(|k| Candidate {
                id: &k.id,
                wm_class: k.wm_class.as_deref(),
                exec: k.exec.as_deref(),
                no_display: k.no_display,
            })
            .collect();
        let keys = WindowKeys {
            app_id: &window.app_id,
            instance: &window.instance,
            pid: window.pid,
        };
        resolver
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .resolve(&keys, &candidates)
    }

    /// Whether these are the rules of a catalog: without one, the icons fall back on the names.
    pub fn known(&self) -> bool {
        self.resolver.is_some()
    }

    /// What `/proc` tells of the process of `window`, for a desktop entry made for it.
    pub fn process(&self, window: &Window) -> Option<mime_apps::identity::Process> {
        let pid = window.pid.filter(|p| *p > 0)?;
        let resolver = self.resolver.as_ref()?;
        let proc = resolver
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .proc()
            .clone();
        Some(proc.process(pid))
    }
}
