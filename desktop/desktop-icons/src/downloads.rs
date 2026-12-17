//! « Téléchargements sur le bureau » (lot DK-05): the browser saves its downloads on the
//! desktop, as Safari's « Emplacement des téléchargements » set to « Bureau ».
//!
//! SherlockOS's browser is Firefox. Its download folder is its own preference, so the desktop
//! writes it in the `user.js` of each of the owner's profiles, which Firefox reads as it starts:
//! a block of its own between two marked lines, the rest of the file untouched. Turned off,
//! the block sets Firefox back on « Téléchargements », its default, where the copy it kept in
//! `prefs.js` would otherwise leave it on the desktop.

use std::io;
use std::path::{Path, PathBuf};

/// The lines around the block the desktop writes.
const BEGIN: &str =
    "// SherlockOS: downloads-on-desktop of desktop.conf (lot DK-05), written by the desktop.";
const END: &str = "// SherlockOS: end of downloads-on-desktop.";
/// The longest `profiles.ini` or `user.js` read.
const MAX_FILE: u64 = 1024 * 1024;

/// Where Firefox keeps its profiles: `~/.mozilla/firefox`, and `$XDG_CONFIG_HOME/mozilla/firefox`
/// where its recent versions start new ones.
pub fn firefox_roots(home: &Path, config_home: &Path) -> Vec<PathBuf> {
    vec![
        home.join(".mozilla/firefox"),
        config_home.join("mozilla/firefox"),
    ]
}

/// The profiles of `profiles.ini` in `root`: `Path=`, relative to `root` unless
/// `IsRelative=0`.
pub fn profiles(root: &Path) -> Vec<PathBuf> {
    let Ok(text) = read(&root.join("profiles.ini")) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    let mut section: (Option<String>, bool) = (None, true);
    let flush = |(path, relative): &(Option<String>, bool), found: &mut Vec<PathBuf>| {
        if let Some(path) = path {
            let path = match relative {
                true => root.join(path),
                false => PathBuf::from(path),
            };
            if !found.contains(&path) {
                found.push(path);
            }
        }
    };
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            flush(&section, &mut found);
            section = (None, true);
        } else if let Some(path) = line.strip_prefix("Path=") {
            section.0 = Some(path.to_owned());
        } else if let Some(relative) = line.strip_prefix("IsRelative=") {
            section.1 = relative != "0";
        }
    }
    flush(&section, &mut found);
    found
}

/// The block for the desktop at `desktop` (on), or back on the default folder (off).
fn block(desktop: Option<&Path>) -> String {
    let prefs = match desktop {
        Some(folder) => format!(
            "user_pref(\"browser.download.folderList\", 2);\nuser_pref(\"browser.download.dir\", \"{}\");\nuser_pref(\"browser.download.useDownloadDir\", true);\n",
            escaped(&folder.to_string_lossy())
        ),
        None => String::from("user_pref(\"browser.download.folderList\", 1);\n"),
    };
    format!("{BEGIN}\n{prefs}{END}\n")
}

/// `text` as a JavaScript string's content.
fn escaped(text: &str) -> String {
    text.chars()
        .flat_map(|c| match c {
            '\\' | '"' => vec!['\\', c],
            '\n' => vec!['\\', 'n'],
            c => vec![c],
        })
        .collect()
}

/// `user_js` with the block for `desktop` in place of the one it had, or after its lines. Off,
/// a file that never had the block is left as it is: `None`.
pub fn with_block(user_js: &str, desktop: Option<&Path>) -> Option<String> {
    let start = user_js.find(BEGIN);
    let end = start.and_then(|s| user_js[s..].find(END).map(|e| s + e + END.len()));
    let block = block(desktop);
    match (start, end) {
        (Some(start), Some(end)) => {
            let rest = user_js[end..].strip_prefix('\n').unwrap_or(&user_js[end..]);
            let next = format!("{}{block}{rest}", &user_js[..start]);
            (next != user_js).then_some(next)
        }
        _ if desktop.is_none() => None,
        _ => {
            let mut next = user_js.to_owned();
            if !next.is_empty() && !next.ends_with('\n') {
                next.push('\n');
            }
            next.push_str(&block);
            Some(next)
        }
    }
}

/// Firefox saves on `desktop` (`Some`), or in its default folder again (`None`), in every
/// profile under `roots`: how many `user.js` were written.
pub fn apply(roots: &[PathBuf], desktop: Option<&Path>) -> io::Result<usize> {
    let mut written = 0;
    for profile in roots.iter().flat_map(|root| profiles(root)) {
        if !profile.is_dir() {
            continue;
        }
        let file = profile.join("user.js");
        let text = match read(&file) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e),
        };
        if let Some(next) = with_block(&text, desktop) {
            mime_apps::write_atomically(&file, &next)?;
            written += 1;
        }
    }
    Ok(written)
}

fn read(path: &Path) -> io::Result<String> {
    use std::io::Read;
    let mut text = String::new();
    std::fs::File::open(path)?
        .take(MAX_FILE)
        .read_to_string(&mut text)?;
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_profiles_are_read_relative_or_not() {
        let root = std::env::temp_dir().join(format!("dk05-profiles-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            root.join("profiles.ini"),
            "[General]\nStartWithLastProfile=1\n\n[Profile0]\nName=default-release\nIsRelative=1\nPath=abcd.default-release\n\n[Profile1]\nName=other\nIsRelative=0\nPath=/elsewhere/xyz\n\n[Install4F96D1932A9F858E]\nDefault=abcd.default-release\n",
        )
        .unwrap();
        assert_eq!(
            profiles(&root),
            [
                root.join("abcd.default-release"),
                PathBuf::from("/elsewhere/xyz")
            ]
        );
        assert!(profiles(&root.join("none")).is_empty());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_block_is_added_replaced_and_set_back_leaving_the_rest() {
        let mine = "user_pref(\"browser.startup.page\", 3);";
        assert_eq!(with_block(mine, None), None, "never on, nothing written");
        let desktop = Path::new("/home/camille/Bureau \"perso\"");
        let on = with_block(mine, Some(desktop)).unwrap();
        assert!(on.starts_with("user_pref(\"browser.startup.page\", 3);\n// SherlockOS"));
        assert!(on.contains("\"browser.download.dir\", \"/home/camille/Bureau \\\"perso\\\"\""));
        assert!(on.contains("\"browser.download.folderList\", 2"));
        assert_eq!(with_block(&on, Some(desktop)), None, "already so");
        let off = with_block(&on, None).unwrap();
        assert!(off.contains("\"browser.download.folderList\", 1"));
        assert!(!off.contains("browser.download.dir"));
        assert_eq!(off.matches(BEGIN).count(), 1);
        assert!(off.starts_with(mine));
        // Lines after the block stay after it.
        let after = format!("{on}user_pref(\"a\", 1);\n");
        let next = with_block(&after, None).unwrap();
        assert!(next.ends_with(&format!("{END}\nuser_pref(\"a\", 1);\n")));
    }

    #[test]
    fn every_profile_gets_its_user_js() {
        let home = std::env::temp_dir().join(format!("dk05-apply-{}", std::process::id()));
        let root = home.join(".mozilla/firefox");
        std::fs::create_dir_all(root.join("p.default")).unwrap();
        std::fs::write(root.join("profiles.ini"), "[Profile0]\nPath=p.default\n").unwrap();
        let roots = firefox_roots(&home, &home.join(".config"));
        let desktop = home.join("Bureau");
        assert_eq!(apply(&roots, Some(&desktop)).unwrap(), 1);
        let text = std::fs::read_to_string(root.join("p.default/user.js")).unwrap();
        assert!(text.contains(&desktop.to_string_lossy().into_owned()));
        assert_eq!(apply(&roots, Some(&desktop)).unwrap(), 0);
        assert_eq!(apply(&roots, None).unwrap(), 1);
        std::fs::remove_dir_all(&home).unwrap();
    }
}
