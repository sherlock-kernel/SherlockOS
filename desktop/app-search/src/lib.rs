//! How the desktop finds an application by what a person types: `search`, fuzzy on the name and
//! by words on the rest, case and accents ignored, and `synonyms`, the dictionary of what people
//! call a kind of application (lot D-73). Written for the launcher, which still re-exports both
//! (`launcher::search`, `launcher::synonyms`); the store searches its catalog with them too
//! (ADR 0065, lot ST-04). See `docs/launcher.md`.

pub mod search;
pub mod synonyms;
