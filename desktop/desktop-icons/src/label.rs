//! The name under an icon (lot DK-01): two lines at rest, broken after a space, a dash, an
//! underscore or a dot when one fits, else inside the word; the second line, when the rest does
//! not fit, loses its middle to « … », so that the end of the name and its extension stay, as
//! the Finder cuts it. Selected or under the pointer, the whole name, on as many lines as it
//! takes.

use sherlock_ui::ellipsis::{self, fit_middle};

/// Characters after which a line may break.
const BREAKS: [char; 4] = [' ', '-', '_', '.'];

/// The lines of `name` in `width`, `max` of them at most (at least one), as `measure` gives
/// the width of a text.
pub fn lines(
    name: &str,
    width: f32,
    max: usize,
    mut measure: impl FnMut(&str) -> f32,
) -> Vec<String> {
    let max = max.max(1);
    let mut out = Vec::new();
    let mut rest = name;
    while !rest.is_empty() {
        if out.len() + 1 == max || measure(rest) <= width + ellipsis::TOLERANCE {
            let last = fit_middle(rest, width, &mut measure);
            out.push(last.into_owned());
            break;
        }
        let cut = longest_start(rest, width, &mut measure);
        // The last break inside what fits, when it leaves something on the line.
        let at = rest[..cut]
            .char_indices()
            .filter(|(_, c)| BREAKS.contains(c))
            .map(|(i, c)| i + c.len_utf8())
            .rfind(|&i| i < rest.len())
            .unwrap_or(cut);
        let (line, next) = rest.split_at(at);
        out.push(line.trim_end().to_owned());
        rest = next.trim_start();
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

/// The byte length of the longest start of `text` that fits `width`: one character at least.
fn longest_start(text: &str, width: f32, measure: &mut impl FnMut(&str) -> f32) -> usize {
    let ends: Vec<usize> = text.char_indices().map(|(i, c)| i + c.len_utf8()).collect();
    let (mut low, mut high) = (0, ends.len());
    while low < high {
        let mid = (low + high).div_ceil(2);
        if measure(&text[..ends[mid - 1]]) <= width + ellipsis::TOLERANCE {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    ends[low.max(1) - 1]
}

/// The lines, kept by name, size and width: a label is measured once.
#[derive(Debug, Default)]
pub struct Cache {
    kept: std::collections::HashMap<(String, u32, u32, usize), Vec<String>>,
}

/// Labels kept at most: beyond, the cache starts again empty.
const KEPT: usize = 8192;

impl Cache {
    /// The lines of `name` at text `size` in `width`, `max` at most, shaped by the renderer.
    pub fn lines(&mut self, name: &str, size: f32, width: f32, max: usize) -> Vec<String> {
        let key = (name.to_owned(), size.to_bits(), width.to_bits(), max);
        if self.kept.len() >= KEPT && !self.kept.contains_key(&key) {
            self.kept.clear();
        }
        let font = sherlock_ui::typography::ui_medium();
        self.kept
            .entry(key)
            .or_insert_with(|| lines(name, width, max, |t| ellipsis::width(t, font, size)))
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every character 1 wide.
    fn chars(text: &str) -> f32 {
        text.chars().count() as f32
    }

    #[test]
    fn a_short_name_takes_one_line() {
        assert_eq!(lines("Notes.txt", 12.0, 2, chars), ["Notes.txt"]);
        assert_eq!(lines("", 12.0, 2, chars), [""]);
    }

    #[test]
    fn a_name_breaks_after_a_space_or_a_dash() {
        assert_eq!(
            lines("Photos de vacances", 12.0, 2, chars),
            ["Photos de", "vacances"]
        );
        assert_eq!(
            lines("compte-rendu-final", 13.0, 2, chars),
            ["compte-rendu-", "final"]
        );
    }

    #[test]
    fn a_long_word_breaks_inside_and_the_second_line_loses_its_middle() {
        let shown = lines("abcdefghijklmnopqrstuvwxyz.pdf", 10.0, 2, chars);
        // `ellipsis::TOLERANCE` lets a pixel more fit.
        assert_eq!(shown[0], "abcdefghijk");
        assert_eq!(shown.len(), 2);
        assert!(shown[1].contains('…'));
        assert!(
            shown[1].ends_with(".pdf"),
            "the extension stays: {}",
            shown[1]
        );
        assert!(chars(&shown[1]) <= 11.0);
    }

    #[test]
    fn the_whole_name_takes_as_many_lines_as_it_needs() {
        let shown = lines(
            "un nom de fichier vraiment très long.txt",
            10.0,
            usize::MAX,
            chars,
        );
        assert!(shown.len() > 2);
        assert!(!shown.iter().any(|l| l.contains('…')));
        assert_eq!(
            shown.concat().replace(' ', ""),
            "unnomdefichiervraimenttrèslong.txt"
        );
    }
}
