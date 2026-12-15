//! « Émojis » (lot A-55): the emoji found by their French name and keywords, Unicode's (CLDR),
//! as macOS's and GNOME's pickers find them; choosing one copies it, as the calculator copies
//! its result. `locales/fr/emoji.tsv`, written by `locales/make-emoji.py`, holds them in Unicode's
//! order, without the skin tones.

use std::sync::OnceLock;

use sherlock_ui::launcher::text;

use crate::search::fold;
use crate::source::{Action, Hit, Query, Source, Tile};

/// The emoji, their name and their keywords, one a line.
const DATA: &str = include_str!("../locales/fr/emoji.tsv");
/// The emoji shown at most: a section among others, not a picker.
pub const MAX_EMOJI: usize = 3;
/// The shortest query that looks for emoji: one letter finds too many.
pub const MIN_QUERY: usize = 2;
/// The keywords shown under a name at most.
const SHOWN_KEYWORDS: usize = 4;

/// One emoji, its words folded once.
struct Emoji {
    emoji: &'static str,
    name: &'static str,
    keywords: Vec<&'static str>,
    folded_name: String,
    folded_keywords: Vec<String>,
}

fn all() -> &'static [Emoji] {
    static ALL: OnceLock<Vec<Emoji>> = OnceLock::new();
    ALL.get_or_init(|| {
        DATA.lines()
            .filter_map(|line| {
                let mut fields = line.split('\t');
                let (emoji, name) = (fields.next()?, fields.next()?);
                let keywords: Vec<&str> = fields
                    .next()
                    .unwrap_or_default()
                    .split('|')
                    .filter(|k| !k.is_empty())
                    .collect();
                Some(Emoji {
                    emoji,
                    name,
                    folded_name: fold(name),
                    folded_keywords: keywords.iter().map(|k| fold(k)).collect(),
                    keywords,
                })
            })
            .collect()
    })
}

/// Whether `term` starts a word of `text`.
fn starts_a_word(text: &str, term: &str) -> bool {
    text.match_indices(term).any(|(at, _)| {
        text[..at]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric())
    })
}

/// How well `emoji` answers `terms`: every term must start a word of its name or of a
/// keyword. Its whole name typed first, then a name that holds every term, then keywords.
fn score(emoji: &Emoji, terms: &[String]) -> Option<u32> {
    let mut total = 0;
    for term in terms {
        let in_name = starts_a_word(&emoji.folded_name, term);
        let in_keyword = emoji
            .folded_keywords
            .iter()
            .any(|k| *k == *term || starts_a_word(k, term));
        total += match (in_name, in_keyword) {
            (true, _) => 3,
            (false, true) => 2,
            (false, false) => return None,
        };
    }
    if emoji.folded_name == terms.join(" ") {
        total += 10;
    } else if emoji.folded_keywords.iter().any(|k| *k == terms.join(" ")) {
        total += 5;
    }
    Some(total)
}

/// The emoji.
#[derive(Debug, Clone, Copy, Default)]
pub struct Emojis;

impl Emojis {
    /// How many there are.
    pub fn count() -> usize {
        all().len()
    }
}

impl Source for Emojis {
    fn section(&self) -> &'static str {
        text::EMOJI.get()
    }

    /// Best score first, then Unicode's order (the commonest faces first).
    fn search(&self, query: &Query, limit: usize) -> Vec<Hit> {
        if query.raw.trim().chars().count() < MIN_QUERY {
            return Vec::new();
        }
        let mut found: Vec<(u32, usize)> = all()
            .iter()
            .enumerate()
            .filter_map(|(at, emoji)| Some((score(emoji, &query.terms)?, at)))
            .collect();
        found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        found
            .into_iter()
            .take(limit.min(MAX_EMOJI))
            .map(|(_, at)| {
                let emoji = &all()[at];
                let keywords: Vec<&str> = emoji
                    .keywords
                    .iter()
                    .take(SHOWN_KEYWORDS)
                    .copied()
                    .collect();
                Hit {
                    title: capitalized(emoji.name),
                    subtitle: (!keywords.is_empty()).then(|| keywords.join(", ")),
                    tile: Tile::Emoji(emoji.emoji.to_owned()),
                    action: Action::Copy(emoji.emoji.to_owned()),
                    app: None,
                    actions: Vec::new(),
                }
            })
            .collect()
    }
}

/// `name` with a capital, as the other results' titles.
fn capitalized(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(query: &str) -> Vec<(String, String)> {
        Emojis
            .search(&Query::new(query), 10)
            .into_iter()
            .map(|hit| match hit.tile {
                Tile::Emoji(emoji) => (emoji, hit.title),
                other => panic!("{other:?}"),
            })
            .collect()
    }

    #[test]
    fn the_table_holds_every_emoji_once_without_skin_tones() {
        assert!(Emojis::count() > 1800, "{}", Emojis::count());
        let mut seen = std::collections::HashSet::new();
        for emoji in all() {
            assert!(seen.insert(emoji.emoji), "{} twice", emoji.emoji);
            assert!(!emoji.name.is_empty());
            assert!(
                !emoji
                    .emoji
                    .chars()
                    .any(|c| ('\u{1F3FB}'..='\u{1F3FF}').contains(&c)),
                "{}",
                emoji.emoji
            );
        }
    }

    #[test]
    fn an_emoji_is_found_by_its_french_name_or_keyword_without_accents() {
        let hearts = found("coeur rouge");
        assert_eq!(hearts[0].0, "❤️", "{hearts:?}");
        assert_eq!(hearts[0].1, "Cœur rouge");
        // A keyword: « mdr » is among the laughing faces'.
        assert!(
            found("mdr").iter().any(|(e, _)| e == "😄"),
            "{:?}",
            found("mdr")
        );
        assert_eq!(found("pouce haut")[0].0, "👍", "{:?}", found("pouce haut"));
        assert!(found("fusee").iter().any(|(e, _)| e == "🚀"));
        // Three at most, and the words must start, not hide inside another.
        assert_eq!(Emojis.search(&Query::new("visage"), 10).len(), MAX_EMOJI);
        assert!(found("isage").is_empty());
        assert!(found("c").is_empty(), "one letter finds nothing");
    }

    #[test]
    fn choosing_one_copies_it() {
        let hit = Emojis.search(&Query::new("fusée"), 1).remove(0);
        assert_eq!(hit.action, Action::Copy("🚀".into()));
        assert!(hit.subtitle.is_some());
        assert_eq!(Emojis.section(), text::EMOJI.get());
    }
}
