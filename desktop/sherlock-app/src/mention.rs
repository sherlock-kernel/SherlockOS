//! Mentions with « @ » in the composer (lot SH-06b): the word before the cursor that starts
//! with « @ » names a file or a folder under the conversation's folder (its project's, else
//! the home folder); the list under the field offers what is there. A file picked is attached
//! to the request, as one chosen with « Joindre des fichiers »; a folder picked is entered.

use std::path::{Component, Path, PathBuf};

/// The entries offered at most.
pub const MAX_ENTRIES: usize = 8;

/// The entries of a folder read at most, a large folder cut there.
const MAX_READ: usize = 4096;

/// A file or a folder offered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The path written after « @ », relative to the base folder (`src/main.rs`, `docs/`).
    pub written: String,
    pub path: PathBuf,
    pub folder: bool,
}

/// A mention being written: where its « @ » is, and what it offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mention {
    /// The line of the field and the byte of its « @ » in that line.
    pub line: usize,
    pub at: usize,
    /// The bytes written after « @ », up to the cursor.
    pub query: String,
    pub entries: Vec<Entry>,
    pub selected: usize,
}

impl Mention {
    /// The mention ending at `column` (a byte) of `line` in `text`, if the word there starts
    /// with « @ » at the start of the line or after a space, with what it offers under `base`.
    /// No mention when nothing matches: the list never stands empty.
    pub fn at(text: &str, line: usize, column: usize, base: &Path) -> Option<Self> {
        let current = text.lines().nth(line).unwrap_or_default();
        let mut column = column.min(current.len());
        while !current.is_char_boundary(column) {
            column -= 1;
        }
        let before = &current[..column];
        let start = before
            .rfind(char::is_whitespace)
            .map(|i| i + before[i..].chars().next().map_or(1, char::len_utf8))
            .unwrap_or(0);
        let word = &before[start..];
        let query = word.strip_prefix('@')?;
        let entries = entries(base, query);
        (!entries.is_empty()).then(|| Self {
            line,
            at: start,
            query: query.to_owned(),
            entries,
            selected: 0,
        })
    }

    /// The entry highlighted.
    pub fn chosen(&self) -> Option<&Entry> {
        self.entries.get(self.selected)
    }

    /// The highlight moved by `step`, round the list.
    pub fn moved(&mut self, step: isize) {
        let len = self.entries.len() as isize;
        if len > 0 {
            self.selected = (self.selected as isize + step).rem_euclid(len) as usize;
        }
    }
}

/// What `query` offers under `base`: the folder it names up to its last « / », then the
/// entries of that folder whose name starts with what follows (case ignored), then those that
/// contain it; folders first in each, hidden ones only when asked with a « . ». A query that
/// climbs (« .. ») or starts at the root offers nothing: mentions stay under the base.
pub fn entries(base: &Path, query: &str) -> Vec<Entry> {
    let (folder, needle) = match query.rfind('/') {
        Some(i) => (&query[..=i], &query[i + 1..]),
        None => ("", query),
    };
    let relative = Path::new(folder);
    if relative
        .components()
        .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Vec::new();
    }
    let Ok(read) = std::fs::read_dir(base.join(relative)) else {
        return Vec::new();
    };
    let needle = needle.to_lowercase();
    let mut found: Vec<(u8, bool, String, PathBuf)> = read
        .flatten()
        .take(MAX_READ)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            if name.starts_with('.') && !needle.starts_with('.') {
                return None;
            }
            let lower = name.to_lowercase();
            let rank = match () {
                _ if lower.starts_with(&needle) => 0,
                _ if lower.contains(&needle) => 1,
                _ => return None,
            };
            let folder = entry.file_type().ok()?.is_dir();
            Some((rank, !folder, name, entry.path()))
        })
        .collect();
    found.sort_by(|a, b| (a.0, a.1, a.2.to_lowercase()).cmp(&(b.0, b.1, b.2.to_lowercase())));
    found
        .into_iter()
        .take(MAX_ENTRIES)
        .map(|(_, file, name, path)| Entry {
            written: match file {
                true => format!("{folder}{name}"),
                false => format!("{folder}{name}/"),
            },
            path,
            folder: !file,
        })
        .collect()
}

/// `text` with the mention `mention` replaced by `entry`: « @ » then its path, a space after
/// a file unless one follows (the mention ends), none after a folder (it goes on); the
/// cursor's line and byte after it.
pub fn replaced(text: &str, mention: &Mention, entry: &Entry) -> (String, usize, usize) {
    let mut lines: Vec<&str> = text.split('\n').collect();
    let Some(current) = lines.get(mention.line).copied() else {
        return (text.to_owned(), 0, 0);
    };
    let end = (mention.at + 1 + mention.query.len()).min(current.len());
    let spaced = entry.folder || current[end..].starts_with(char::is_whitespace);
    let written = match spaced {
        true => format!("@{}", entry.written),
        false => format!("@{} ", entry.written),
    };
    let line = format!("{}{written}{}", &current[..mention.at], &current[end..]);
    let column = mention.at + written.len();
    lines[mention.line] = &line;
    (lines.join("\n"), mention.line, column)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own for each test: they run side by side.
    fn tree(test: &str) -> PathBuf {
        let name = format!("sherlock-mention-{test}-{}", std::process::id());
        let base = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&base);
        for dir in ["docs", "Documents", "src", ".cache"] {
            std::fs::create_dir_all(base.join(dir)).unwrap();
        }
        for file in [
            "dockerfile",
            "src/main.rs",
            "src/model.rs",
            ".env",
            "notes.md",
        ] {
            std::fs::write(base.join(file), "x").unwrap();
        }
        base
    }

    #[test]
    fn the_word_before_the_cursor_is_a_mention_when_it_starts_with_an_at() {
        let base = tree("word");
        let found = Mention::at("Lis @do", 0, 7, &base).unwrap();
        assert_eq!((found.at, found.query.as_str()), (4, "do"));
        let written: Vec<_> = found.entries.iter().map(|e| e.written.as_str()).collect();
        // Folders first, then files; what starts with the word before what contains it.
        assert_eq!(written, ["docs/", "Documents/", "dockerfile"]);
        assert_eq!(
            Mention::at("Lis @src/m", 0, 10, &base)
                .unwrap()
                .entries
                .len(),
            2
        );
        // An address, a word without « @ », nothing found: no list.
        assert_eq!(Mention::at("toi@do", 0, 6, &base), None);
        assert_eq!(Mention::at("Lis do", 0, 6, &base), None);
        assert_eq!(Mention::at("Lis @zz", 0, 7, &base), None);
        // On the second line, the cursor in the middle of a word.
        let second = Mention::at("Bonjour\n@no tes", 1, 3, &base).unwrap();
        assert_eq!((second.line, second.query.as_str()), (1, "no"));
    }

    #[test]
    fn hidden_entries_only_when_asked_and_never_above_the_base() {
        let base = tree("hidden");
        let all = entries(&base, "");
        assert!(all.iter().all(|e| !e.written.starts_with('.')));
        assert_eq!(all.len(), 5);
        assert_eq!(entries(&base, ".e")[0].written, ".env");
        assert!(entries(&base, "../").is_empty());
        assert!(entries(&base, "/etc/").is_empty());
        assert!(entries(&base, "src/../../").is_empty());
    }

    #[test]
    fn a_file_picked_ends_the_mention_a_folder_goes_on() {
        let base = tree("picked");
        let mut mention = Mention::at("Lis @do et dis", 0, 7, &base).unwrap();
        mention.moved(-1);
        let file = mention.chosen().unwrap().clone();
        assert_eq!(file.written, "dockerfile");
        let (text, line, column) = replaced("Lis @do et dis", &mention, &file);
        assert_eq!(
            (text.as_str(), line, column),
            ("Lis @dockerfile et dis", 0, 15)
        );
        mention.moved(1);
        let folder = mention.chosen().unwrap().clone();
        let (text, _, column) = replaced("Lis @do", &mention, &folder);
        assert_eq!((text.as_str(), column), ("Lis @docs/", 10));
        let (text, _, _) = replaced("Lis @do", &mention, &file);
        assert_eq!(text, "Lis @dockerfile ");
    }
}
