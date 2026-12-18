//! The names a sender gives its files, made safe before anything is written.

use std::path::{Path, PathBuf};

/// A file name is cut to this many bytes, its extension kept.
pub const MAX_FILE_NAME: usize = 255;

/// The direction marks that could make `gpj.exe` read as `exe.jpg`.
pub fn is_direction(c: char) -> bool {
    matches!(c, '\u{200E}' | '\u{200F}' | '\u{061C}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// A name a sender gave, made safe: its last part only, without control and direction
/// characters nor a leading dot, cut to 255 bytes on a character, the extension kept; `fallback`
/// when nothing is left.
pub fn file_name(given: &str, fallback: &str) -> String {
    let last = given.rsplit(['/', '\\']).next().unwrap_or_default();
    let mut name: String = last
        .chars()
        .filter(|c| !c.is_control() && !is_direction(*c))
        .take(MAX_FILE_NAME * 2)
        .collect();
    name = name.trim().trim_start_matches('.').trim().to_owned();
    if name.len() > MAX_FILE_NAME {
        let (stem, extension) = split_extension(&name);
        let room = MAX_FILE_NAME.saturating_sub(extension.len());
        let mut stem = stem.to_owned();
        while stem.len() > room {
            stem.pop();
        }
        name = format!("{stem}{extension}");
    }
    if name.is_empty() || name == "." || name == ".." {
        fallback.to_owned()
    } else {
        name
    }
}

/// `photo.jpg` as `photo` and `.jpg`; a name without a dot (or a long one after it) has none.
fn split_extension(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(dot) if dot > 0 && name.len() - dot <= 16 => name.split_at(dot),
        _ => (name, ""),
    }
}

/// A name of `folder` nothing has: `name`, else `photo (2).jpg`, `photo (3).jpg`…
pub fn free_name(folder: &Path, name: &str) -> PathBuf {
    let first = folder.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, extension) = split_extension(name);
    (2..10_000)
        .map(|n| folder.join(format!("{stem} ({n}){extension}")))
        .find(|path| !path.exists())
        .unwrap_or_else(|| folder.join(format!("{stem} ({}){extension}", std::process::id())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_made_safe() {
        assert_eq!(file_name("../../.bashrc", "fichier"), "bashrc");
        assert_eq!(file_name("C:\\Users\\a\\photo.jpg", "fichier"), "photo.jpg");
        assert_eq!(file_name("gpj\u{202E}.exe", "fichier"), "gpj.exe");
        assert_eq!(file_name("..", "fichier"), "fichier");
        assert_eq!(file_name("a/", "fichier"), "fichier");
        let long = format!("{}.jpg", "a".repeat(400));
        let cut = file_name(&long, "fichier");
        assert_eq!(cut.len(), MAX_FILE_NAME);
        assert!(cut.ends_with(".jpg"));
    }

    #[test]
    fn a_taken_name_gets_a_number() {
        let folder = std::env::temp_dir().join(format!("quick-share-names-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("folder");
        assert_eq!(free_name(&folder, "a.txt"), folder.join("a.txt"));
        std::fs::write(folder.join("a.txt"), "").expect("write");
        assert_eq!(free_name(&folder, "a.txt"), folder.join("a (2).txt"));
        std::fs::remove_dir_all(&folder).expect("clean");
    }
}
