//! Text from Apple, cleaned before anyone shows it (`docs/icloud-threat-model.md`): no control
//! character, none of the invisible ones that reorder or join text, white space runs made one
//! space, bounded in characters with « … » at the cut. As `owly_session::clean` does for
//! AirDrop's names.

/// Characters never shown: bidirectional marks, overrides and isolates, zero-width ones, the
/// byte order mark.
fn invisible(c: char) -> bool {
    matches!(c,
        '\u{200B}'..='\u{200F}'
        | '\u{202A}'..='\u{202E}'
        | '\u{2060}'..='\u{2064}'
        | '\u{2066}'..='\u{2069}'
        | '\u{FEFF}'
        | '\u{061C}')
}

/// `text` cleaned and cut to `max` characters.
pub fn text(text: &str, max: usize) -> String {
    let words: Vec<String> = text
        .split(|c: char| c.is_whitespace())
        .map(|word| {
            word.chars()
                .filter(|c| !c.is_control() && !invisible(*c))
                .collect::<String>()
        })
        .filter(|word| !word.is_empty())
        .collect();
    let joined = words.join(" ");
    if joined.chars().count() <= max {
        return joined;
    }
    let mut cut: String = joined.chars().take(max.saturating_sub(1)).collect();
    cut.push('…');
    cut
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apples_text_loses_what_could_mislead() {
        assert_eq!(text("Ada  Lovelace", 64), "Ada Lovelace");
        assert_eq!(text("  Ada\n\tLovelace ", 64), "Ada Lovelace");
        assert_eq!(text("Ada\u{202E}ecalevoL", 64), "AdaecalevoL");
        assert_eq!(text("•••• ••42", 64), "•••• ••42");
        assert_eq!(text("abcdefghij", 5), "abcd…");
        assert_eq!(text("abcde", 5), "abcde");
        assert_eq!(text("", 5), "");
    }
}
