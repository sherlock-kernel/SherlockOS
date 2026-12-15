//! Inquiry's own choices that last (lot T-12): `$XDG_CONFIG_HOME/sherlockos/inquiry.conf`,
//! lines of `key = value`: the ligatures, and the commands asked in words. An unknown key or a wrong value is left
//! as it is; a file that cannot be read gives the defaults.

use std::path::{Path, PathBuf};

/// What the file holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Prefs {
    /// The font's ligatures in the runs of ASCII (`->`, `=>`, `!=`).
    pub ligatures: bool,
    /// `#` at the start of the prompt asks Sherlock for a command (lot T-10): off until chosen.
    pub words: bool,
}

impl Prefs {
    /// Its keys and their values, in the order they are written.
    fn pairs(self) -> [(&'static str, bool); 2] {
        [("ligatures", self.ligatures), ("words", self.words)]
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

/// The choices in `text`.
pub fn parse(text: &str) -> Prefs {
    let mut prefs = Prefs::default();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = match value.trim() {
            "true" => true,
            "false" => false,
            _ => continue,
        };
        match key.trim() {
            "ligatures" => prefs.ligatures = value,
            "words" => prefs.words = value,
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

/// `text` with `prefs` in it: the line of each key replaced, or added; the rest kept.
pub fn written(text: &str, prefs: Prefs) -> String {
    let pairs = prefs.pairs();
    let mut done = [false; 2];
    let mut out = Vec::new();
    for old in text.lines() {
        let at = old
            .split_once('=')
            .and_then(|(k, _)| pairs.iter().position(|(key, _)| *key == k.trim()));
        match at {
            Some(at) if !done[at] => {
                out.push(format!("{} = {}", pairs[at].0, pairs[at].1));
                done[at] = true;
            }
            Some(_) => {}
            None => out.push(old.to_owned()),
        }
    }
    for (at, (key, value)) in pairs.iter().enumerate() {
        if !done[at] {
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
        assert!(parse("# mine\nligatures = true\n").ligatures);
        assert!(!parse("ligatures = yes\n").ligatures);
        assert!(parse("words = true\n").words);
        let on = Prefs {
            ligatures: true,
            words: false,
        };
        assert_eq!(
            written("# mine\nother = 1\n", on),
            "# mine\nother = 1\nligatures = true\nwords = false\n"
        );
        assert_eq!(
            written(
                "ligatures = true\nother = 1\nwords = true\n",
                Prefs::default()
            ),
            "ligatures = false\nother = 1\nwords = false\n"
        );
        let dir = std::env::temp_dir().join(format!("inquiry-prefs-{}", std::process::id()));
        let path = dir.join("sherlockos/inquiry.conf");
        save(&path, on).unwrap();
        assert_eq!(load(&path), on);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
