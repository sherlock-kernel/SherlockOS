//! What Control Room's « Téléphone » page reads of the paired Android phones beyond their links
//! (ADR 0079, lot AN-05): each phone's mobile signal (`signal`), and the applications whose
//! notifications came (`notifications`), so that each can be muted by its package. Kept in
//! memory only, given by `Signals()` and `Apps()` on `org.sherlockos.Android1`.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The most applications kept, as the iPhone's service keeps them.
pub const APPS_MAX: usize = 256;

/// A phone's mobile signal, as its `kdeconnect.connectivity_report` says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signal {
    /// The network's kind as the phone names it (`LTE`, `5G`, `HSPA`…), cleaned.
    pub network: String,
    /// From 0 to 4 bars.
    pub bars: u8,
}

/// What the plugins saw.
#[derive(Debug, Default)]
pub struct Seen {
    /// By device id; a phone without a SIM, or out of reach, is not there.
    pub signals: BTreeMap<String, Signal>,
    /// By Android package: the application's name.
    pub apps: BTreeMap<String, String>,
}

impl Seen {
    /// An application whose notification came; past `APPS_MAX`, a new one is not kept.
    pub fn app(&mut self, package: &str, name: &str) {
        if self.apps.len() >= APPS_MAX && !self.apps.contains_key(package) {
            return;
        }
        let name = match name.is_empty() {
            true => package,
            false => name,
        };
        self.apps.insert(package.to_owned(), name.to_owned());
    }
}

/// Shared between the plugins and the bus object.
pub type Shared = Arc<Mutex<Seen>>;

pub fn lock(shared: &Shared) -> MutexGuard<'_, Seen> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_applications_are_kept_by_package_and_bounded() {
        let mut seen = Seen::default();
        seen.app("com.whatsapp", "WhatsApp");
        seen.app("com.whatsapp", "WhatsApp Business");
        seen.app("org.telegram.messenger", "");
        assert_eq!(seen.apps["com.whatsapp"], "WhatsApp Business");
        assert_eq!(
            seen.apps["org.telegram.messenger"],
            "org.telegram.messenger"
        );
        for n in 0..APPS_MAX {
            seen.app(&format!("org.example.app{n}"), "Exemple");
        }
        assert_eq!(seen.apps.len(), APPS_MAX);
        seen.app("com.whatsapp", "WhatsApp");
        assert_eq!(seen.apps["com.whatsapp"], "WhatsApp");
    }
}
