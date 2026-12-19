//! Memory full (lot Q-330, `docs/memory.md`): the texts of `sherlockos-memory-watch`.

use crate::i18n::Tr;

/// The notification's title, « Mémoire saturée ».
pub const FULL: Tr = Tr("memory-full");

/// « Firefox a été arrêtée pour garder le système réactif ».
pub fn stopped(app: &str) -> String {
    crate::t!("memory-stopped", app = app)
}
