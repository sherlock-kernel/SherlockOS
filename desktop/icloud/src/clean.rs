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

/// An identifier of Apple's (`FILE::com.apple.CloudDocs::1A2B…`, an etag, a document's), kept
/// only when it is printable ASCII of the characters Apple uses, 1 to 256 long. Never a `/`:
/// identifiers end up in paths of the cache.
pub fn identifier(text: &str) -> Option<String> {
    let ok = !text.is_empty()
        && text.len() <= 256
        && text.bytes().all(|b| {
            b.is_ascii_alphanumeric() || matches!(b, b':' | b'_' | b'-' | b'.' | b'~' | b'=')
        });
    ok.then(|| text.to_owned())
}

/// The longest file name, in bytes (Linux's).
pub const MAX_NAME: usize = 255;

/// A file name from Apple's name and extension: NFC (Apple sends NFD), no control or invisible
/// character, a `/` shown as « ∕ » (U+2215), white space trimmed, at most 255 bytes with the
/// extension kept; `None` for an empty name, `.` or `..`.
pub fn file_name(name: &str, extension: &str) -> Option<String> {
    use unicode_normalization::UnicodeNormalization as _;
    let piece = |text: &str| -> String {
        text.nfc()
            .filter(|c| !c.is_control() && !invisible(*c))
            .map(|c| if c == '/' { '\u{2215}' } else { c })
            .collect::<String>()
            .trim()
            .to_owned()
    };
    let name = piece(name);
    let extension = piece(extension);
    let extension = if extension.is_empty() || extension.len() > 32 {
        String::new()
    } else {
        format!(".{extension}")
    };
    let mut stem = name;
    while stem.len() + extension.len() > MAX_NAME {
        stem.pop();
    }
    let full = format!("{stem}{extension}");
    (!stem.is_empty() && full != "." && full != "..").then_some(full)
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

    #[test]
    fn apples_names_become_safe_file_names() {
        assert_eq!(file_name("Notes", "txt").as_deref(), Some("Notes.txt"));
        assert_eq!(file_name("Notes.txt", "").as_deref(), Some("Notes.txt"));
        // NFD made NFC: one « é », not « e » and its accent.
        assert_eq!(
            file_name("Cafe\u{301}", "txt").as_deref(),
            Some("Caf\u{e9}.txt")
        );
        assert_eq!(file_name("a/b", "").as_deref(), Some("a\u{2215}b"));
        assert_eq!(
            file_name("../etc/passwd", "").as_deref(),
            Some("..\u{2215}etc\u{2215}passwd")
        );
        assert_eq!(file_name("x\u{0}y\u{202E}z\n", "").as_deref(), Some("xyz"));
        assert_eq!(file_name("..", ""), None);
        assert_eq!(file_name(".", ""), None);
        assert_eq!(file_name("  ", "txt"), None);
        assert_eq!(file_name("", ""), None);
        let long = file_name(&"é".repeat(300), "pdf").expect("long");
        assert!(long.len() <= MAX_NAME && long.ends_with(".pdf"), "{long}");
    }

    #[test]
    fn identifiers_are_plain() {
        assert!(identifier("FILE::com.apple.CloudDocs::1A2B-3C").is_some());
        assert!(identifier("FOLDER::com.apple.CloudDocs::root").is_some());
        for bad in ["", "a/b", "a b", "a\nb", "é"] {
            assert!(identifier(bad).is_none(), "{bad:?}");
        }
        assert!(identifier(&"a".repeat(257)).is_none());
    }
}
