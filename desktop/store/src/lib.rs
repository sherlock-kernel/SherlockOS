//! Supplies, the store of SherlockOS (ADR 0065): the applications of Arch Linux and Flathub, read
//! from their catalogs on the disk (`app-catalog`), found with the launcher's search (`app-search`)
//! and sorted into the categories the Applications view shares (`sherlock_ui::categories`).
//! `shelf` is the catalog as the window lists it, `icons` the icons of its cards. See
//! `docs/store.md`.

pub mod icons;
pub mod shelf;

/// The session's locale for the catalogs' translations (`fr_FR.UTF-8`), as glibc reads it:
/// `LC_ALL`, then `LC_MESSAGES`, then `LANG`; `C` without any.
pub fn locale() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|key| std::env::var(key).ok().filter(|v| !v.is_empty()))
        .unwrap_or_else(|| "C".to_owned())
}

#[cfg(test)]
mod fixture;
