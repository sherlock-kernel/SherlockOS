//! Memory full (lot Q-330, `docs/memory.md`): the texts of `sherlockos-memory-watch`.

use crate::i18n::Tr;

/// The notification's title, « Mémoire saturée ».
pub const FULL: Tr = Tr("memory-full");

/// « Firefox a été arrêtée pour garder le système réactif ».
pub fn stopped(app: &str) -> String {
    crate::t!("memory-stopped", app = app)
}

/// The warning's title, « Mémoire presque saturée ».
pub const LOW: Tr = Tr("memory-low");

/// The warning's button that leaves it, « Ignorer ».
pub const DISMISS: Tr = Tr("memory-dismiss");

/// « Firefox utilise 12,4 Go. Fermez-la pour libérer de la mémoire… ».
pub fn heaviest(app: &str, bytes: u64) -> String {
    crate::t!(
        "memory-heaviest",
        app = app,
        size = crate::games::bytes(bytes)
    )
}

/// The warning's button, « Fermer Firefox ».
pub fn close(app: &str) -> String {
    crate::t!("memory-close", app = app)
}
