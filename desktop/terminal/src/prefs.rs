//! Inquiry's own choices that last (lot T-12): `$XDG_CONFIG_HOME/sherlockos/inquiry.conf`,
//! lines of `key = value`: the ligatures, the commands asked in words and whether their card
//! was read. An unknown key or a wrong value is left as it is; a file that cannot be read gives
//! the defaults.
//!
//! Only the choices the user made are written (lot T-15): a key that is absent takes the
//! default of the version that reads it, so a default that changes reaches everyone who never
//! chose. Files from before (no `version` line) wrote every key at each change, `false` for
//! what was never touched: there, `false` was the old default and says nothing; `true` was
//! chosen.

use std::path::{Path, PathBuf};

/// The format written: the keys present are the user's choices.
const VERSION: u32 = 2;

/// What the file holds: `None` where the user never chose.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Prefs {
    /// The font's ligatures in the runs of ASCII (`->`, `=>`, `!=`): on unless turned off.
    pub ligatures: Option<bool>,
    /// `#` at the start of the prompt asks Sherlock for a command (lot T-10): on unless turned
    /// off, when Sherlock's service is there.
    pub words: Option<bool>,
    /// The card that says what a `#` request sends was read (lot T-15).
    pub words_explained: Option<bool>,
}

impl Prefs {
    /// Ligatures, when nothing was chosen.
    pub const LIGATURES: bool = true;
    /// Commands asked in words, when nothing was chosen.
    pub const WORDS: bool = true;

    pub fn ligatures(self) -> bool {
        self.ligatures.unwrap_or(Self::LIGATURES)
    }

    pub fn words(self) -> bool {
        self.words.unwrap_or(Self::WORDS)
    }

    pub fn words_explained(self) -> bool {
        self.words_explained.unwrap_or(false)
    }

    /// Its keys and their values, in the order they are written.
    fn pairs(self) -> [(&'static str, Option<bool>); 3] {
        [
            ("ligatures", self.ligatures),
            ("words", self.words),
            ("words_explained", self.words_explained),
        ]
    }
}

/// `$XDG_CONFIG_HOME/sherlockos/inquiry.conf`, else under `~/.config`.
pub fn default_path() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(config.join("sherlockos").join("inquiry.conf"))
}

/// The key and value of a line, trimmed.
fn pair(line: &str) -> Option<(&str, &str)> {
    let (key, value) = line.split_once('=')?;
    Some((key.trim(), value.trim()))
}

/// The choices in `text`.
pub fn parse(text: &str) -> Prefs {
    let versioned = text
        .lines()
        .filter_map(pair)
        .any(|(key, value)| key == "version" && value.parse::<u32>().is_ok_and(|v| v >= VERSION));
    let mut prefs = Prefs::default();
    for (key, value) in text.lines().filter_map(pair) {
        let value = match value {
            "true" => true,
            // Written for every key before the version line: the old default, not a choice.
            "false" if versioned => false,
            _ => continue,
        };
        match key {
            "ligatures" => prefs.ligatures = Some(value),
            "words" => prefs.words = Some(value),
            "words_explained" => prefs.words_explained = Some(value),
            _ => {}
        }
    }
    prefs
}

pub fn load(path: &Path) -> Prefs {
    std::fs::read_to_string(path)
        .map(|text| parse(&text))
        .unwrap_or_default()
}

/// `text` with `prefs` in it: the line of each key chosen replaced, or added; the line of a key
/// not chosen taken away; the version said; the rest kept.
pub fn written(text: &str, prefs: Prefs) -> String {
    let pairs = prefs.pairs();
    let mut done = [false; 3];
    let mut out = vec![format!("version = {VERSION}")];
    for old in text.lines() {
        let key = pair(old).map(|(key, _)| key);
        if key == Some("version") {
            continue;
        }
        match key.and_then(|k| pairs.iter().position(|(key, _)| *key == k)) {
            Some(at) if !done[at] => {
                done[at] = true;
                if let Some(value) = pairs[at].1 {
                    out.push(format!("{} = {value}", pairs[at].0));
                }
            }
            Some(_) => {}
            None => out.push(old.to_owned()),
        }
    }
    for (at, (key, value)) in pairs.iter().enumerate() {
        if let (false, Some(value)) = (done[at], value) {
            out.push(format!("{key} = {value}"));
        }
    }
    out.join("\n") + "\n"
}

/// Writes `prefs` into `path`, replacing it at once.
pub fn save(path: &Path, prefs: Prefs) -> std::io::Result<()> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let partial = path.with_extension("conf.partial");
    std::fs::write(&partial, written(&text, prefs))?;
    std::fs::rename(&partial, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_choices_are_read_and_written_back_with_the_rest_kept() {
        assert_eq!(parse(""), Prefs::default());
        assert!(parse("version = 2\nligatures = false\n").ligatures == Some(false));
        assert_eq!(parse("ligatures = yes\n").ligatures, None);
        assert_eq!(parse("words = true\n").words, Some(true));
        let off = Prefs {
            ligatures: Some(false),
            ..Prefs::default()
        };
        assert_eq!(
            written("# mine\nother = 1\n", off),
            "version = 2\n# mine\nother = 1\nligatures = false\n"
        );
        assert_eq!(
            written(
                "ligatures = true\nother = 1\nwords = true\n",
                Prefs::default()
            ),
            "version = 2\nother = 1\n"
        );
        let dir = std::env::temp_dir().join(format!("inquiry-prefs-{}", std::process::id()));
        let path = dir.join("sherlockos/inquiry.conf");
        save(&path, off).unwrap();
        assert_eq!(load(&path), off);
        assert!(!load(&path).ligatures());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_new_defaults_reach_those_who_never_chose_and_spare_those_who_did() {
        // No file: everything on.
        let none = parse("");
        assert!(none.ligatures() && none.words() && !none.words_explained());
        // Before T-15, a change of either choice wrote both: the `false` of the one never
        // touched is the old default, so the new one applies.
        let old = parse("ligatures = false\nwords = true\n");
        assert!(old.ligatures());
        assert_eq!(old.words, Some(true));
        // Since, an explicit `false` stays off, and so does it after being written again.
        let chose = parse("version = 2\nligatures = false\nwords = false\n");
        assert!(!chose.ligatures() && !chose.words());
        assert_eq!(parse(&written("", chose)), chose);
        // An old file written once more is versioned, its non-choices left out.
        assert_eq!(
            written("ligatures = false\nwords = true\n", old),
            "version = 2\nwords = true\n"
        );
    }
}
