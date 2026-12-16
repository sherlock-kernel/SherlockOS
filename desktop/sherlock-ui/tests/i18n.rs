//! The translations are whole (ADR 0047, lot I-01): every key in every language, every key the
//! code names in the files, every file readable; and the modules already translated hold no
//! interface text in Rust strings.

use std::path::PathBuf;

use sherlock_ui::i18n::{self, Language, check};

fn desktop() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// The keys the code names: the desktop's programs, and sherlockd (lot I-09).
fn used_keys() -> std::collections::BTreeSet<String> {
    let mut used = check::used_keys(&desktop());
    used.extend(check::used_keys(&desktop().join("../sherlock")));
    used
}

#[test]
fn every_key_is_in_every_language() {
    assert_eq!(
        check::errors(),
        Vec::<String>::new(),
        "files Fluent cannot read"
    );
    let used = used_keys();
    assert!(used.contains("common-items"), "the code's keys are found");
    for (language, keys) in check::missing(&used) {
        assert!(keys.is_empty(), "{}: missing {keys:?}", language.code());
    }
}

/// The parts of the code moved to the translations, by file: from the start of the file to
/// the line that starts with `until` (the rest is not translated yet).
const TRANSLATED: [(&str, &str); 10] = [
    ("src/texts.rs", "#[cfg(test)]"),
    // Control Room's (lot I-06).
    ("src/control_room.rs", "#[cfg(test)]"),
    // The compositor's and the lock screen's (lot I-04).
    ("src/consent.rs", "#[cfg(test)]"),
    ("src/projection.rs", "#[cfg(test)]"),
    ("src/screenshot.rs", "#[cfg(test)]"),
    ("src/screenshot_tool.rs", "#[cfg(test)]"),
    ("src/light.rs", "#[cfg(test)]"),
    ("src/osd.rs", "#[cfg(test)]"),
    ("src/screen_off.rs", "#[cfg(test)]"),
    ("src/lock.rs", "#[cfg(test)]"),
];

/// The parts of a file moved to the translations, when the rest holds other strings (a glyph's
/// path, an SVG document): from the line that starts with `from` to the one that starts with
/// `until`, or the end of the file when `until` is empty.
const TRANSLATED_PARTS: [(&str, &str, &str); 9] = [
    // The launcher and the Apps view (lot I-03).
    ("src/launcher.rs", "pub mod text {", "/// Line glyphs"),
    (
        "src/launcher.rs",
        "pub mod sherlock {",
        "    /// The line of a step",
    ),
    ("src/apps.rs", "pub mod text {", "#[cfg(feature"),
    // The notifications, the clipboard panel, the screen sharing (lot I-10).
    ("src/notifications.rs", "pub mod text {", "#[cfg(feature"),
    (
        "src/clipboard.rs",
        "/// When an item was copied",
        "#[cfg(test)]",
    ),
    (
        "src/screen_share.rs",
        "pub mod text {",
        "/// The name shown for",
    ),
    // The wallpapers' names and Sherlock's presence (lot I-08).
    (
        "src/wallpapers.rs",
        "/// Group of wallpapers",
        "/// Theme a wallpaper is made for",
    ),
    (
        "src/presence.rs",
        "/// What the head says",
        "/// The companion's bubble",
    ),
    // The Lab (lot L-10).
    ("src/lab.rs", "pub mod text {", "#[cfg(feature"),
];

/// The string literals of a Rust text, comments left out. A line that names a message
/// (`Tr("…")`) pairs data with it, a file name or an extension with its kind: left out too.
fn literals(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for line in text.lines().filter(|l| !l.contains("Tr(\"")) {
        let code = line.split("//").next().unwrap_or_default();
        let mut parts = code.split('"');
        let _ = parts.next();
        while let Some(literal) = parts.next() {
            found.push(literal.to_owned());
            let _ = parts.next();
        }
    }
    found
}

/// Whether a literal reads as words: two letters in a row, outside `{…}`, and not a key.
fn is_text(literal: &str) -> bool {
    // A message key, or a name such as `XDG_PICTURES_DIR`.
    let constant = |c: char| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_';
    if check::is_key(literal) || (!literal.is_empty() && literal.chars().all(constant)) {
        return false;
    }
    let mut depth = 0;
    let mut run = 0;
    for c in literal.chars() {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            c if depth == 0 && c.is_alphabetic() => {
                run += 1;
                if run >= 2 {
                    return true;
                }
            }
            _ => run = 0,
        }
    }
    false
}

#[test]
fn the_translated_code_holds_no_interface_text() {
    for (file, until) in TRANSLATED {
        let text = std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(file))
            .expect("read");
        let part = text.split(until).next().unwrap_or_default();
        let found: Vec<String> = literals(part).into_iter().filter(|l| is_text(l)).collect();
        assert!(
            found.is_empty(),
            "{file}: interface text in Rust: {found:?}"
        );
    }
    for (file, from, until) in TRANSLATED_PARTS {
        let text = std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(file))
            .expect("read");
        let start = text.find(from).expect("the start of the part");
        let part = &text[start..];
        let part = match until {
            "" => part,
            until => part.split(until).next().unwrap_or_default(),
        };
        let found: Vec<String> = literals(part).into_iter().filter(|l| is_text(l)).collect();
        assert!(
            found.is_empty(),
            "{file}, from {from:?}: interface text in Rust: {found:?}"
        );
    }
    // A wallpaper's name follows the language.
    i18n::set_thread_language(Some(Language::English));
    let first = sherlock_ui::wallpapers::by_id("first-clue").map(|w| w.name.get());
    assert_eq!(first, Some("The first clue"));
    i18n::set_thread_language(None);
    assert!(is_text("vide") && !is_text("common-items") && !is_text("{hour:02}:{minute:02}"));
    assert!(!is_text("XDG_PICTURES_DIR") && is_text("Bureau"));
}

#[test]
fn the_shared_formats_follow_the_language_and_the_region() {
    use sherlock_ui::texts::{self, LocalTime};
    let when = LocalTime {
        year: 2026,
        month: 11,
        day: 22,
        hour: 18,
        minute: 2,
        second: 0,
    };
    let now = LocalTime { day: 28, ..when };
    // French and its formats, as without `init`.
    assert_eq!(texts::short_date(when, now), "22 nov.");
    assert_eq!(texts::full_date(when), "22 nov. 2026, 18:02");
    assert_eq!(texts::size(1_500_000), "1,5 Mo");
    assert_eq!(texts::size(1), "1 octet");
    assert_eq!(texts::items(0), "vide");
    assert_eq!(texts::items(6), "6 éléments");
    // English, with the American formats.
    i18n::set_language(Language::English);
    i18n::set_region(i18n::Region::from_locale("en_US.UTF-8"));
    assert_eq!(texts::full_date(when), "22 Nov 2026, 6:02 PM");
    assert_eq!(texts::short_date(when, when), "today, 6:02 PM");
    assert_eq!(texts::size(1_500_000), "1.5 MB");
    assert_eq!(texts::size(0), "0 bytes");
    assert_eq!(texts::size(1), "1 byte");
    assert_eq!(texts::items(1), "1 item");
    // English words, French formats.
    i18n::set_region(i18n::Region::FRENCH);
    assert_eq!(texts::size(48_000), "48 kB");
    assert_eq!(texts::full_date(when), "22 Nov 2026, 18:02");
    i18n::set_language(Language::French);
}

/// `just i18n-missing`: the keys missing in each language, and those no code names, printed.
#[test]
#[ignore = "a report, run by `just i18n-missing`"]
fn missing_keys() {
    let used = used_keys();
    for error in check::errors() {
        println!("unreadable: {error}");
    }
    for (language, keys) in check::missing(&used) {
        println!("{}: {} missing", language.code(), keys.len());
        for key in keys {
            println!("  {key}");
        }
    }
    let unused = check::unused(&used);
    println!("unused: {}", unused.len());
    for key in unused {
        println!("  {key}");
    }
}

/// Every French text keeps its punctuation on its line (`docs/writing-style.md`, lot UX-15): a
/// non-breaking space before `: ; ? ! %` (the narrow one before `%`, lot UX-15c) and inside
/// « », in every file of `locales/fr`. A plain
/// space there lets a line end on « Oublier ce réseau » and the next one start with « ? ».
#[test]
fn every_french_text_keeps_its_punctuation_on_its_line() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("locales/fr");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&root)
        .expect("the folder is readable")
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|e| e == "ftl"))
        .collect();
    files.sort();
    assert!(files.len() >= 30, "every file is read: {}", files.len());
    let mut problems = Vec::new();
    for path in files {
        let text = std::fs::read_to_string(&path).expect("the file is readable");
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        for (number, line) in text.lines().enumerate() {
            if line.starts_with('#') {
                continue;
            }
            for mark in [" :", " ;", " ?", " !", " %", "« ", " »"] {
                if line.contains(mark) {
                    problems.push(format!(
                        "{file}:{}: a plain space in `{mark}`, write U+00A0",
                        number + 1
                    ));
                }
            }
            // A percent takes the narrow one, as `strings::percent` and the numbers' thousands
            // (lot UX-15c): « 80 % » the same in every window.
            if line.contains("\u{a0}%") {
                problems.push(format!(
                    "{file}:{}: a percent after U+00A0, write U+202F",
                    number + 1
                ));
            }
        }
    }
    assert_eq!(problems, Vec::<String>::new());
}

/// The French texts of the game mode follow `docs/writing-style.md` (lot Q-216): no word the
/// style bans, a plural where a count shows. Their spaces: the test above, as every file's.
#[test]
fn the_game_mode_french_texts_follow_the_writing_style() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("locales/fr");
    let banned = [
        "logs",
        "l'appli ",
        "plante",
        "marche pas",
        "n'a pas marché",
        "pour l'instant",
        "QR code",
        "abîmé",
        "Appeler Sherlock",
    ];
    let mut problems = Vec::new();
    for file in ["games.ftl", "games-compat.ftl"] {
        let text = std::fs::read_to_string(root.join(file)).expect("the file is readable");
        for (number, line) in text.lines().enumerate() {
            if line.starts_with('#') {
                continue;
            }
            let at = format!("{file}:{}", number + 1);
            for word in banned {
                if line.contains(word) {
                    problems.push(format!("{at}: `{word}`"));
                }
            }
        }
    }
    let games = std::fs::read_to_string(root.join("games.ftl")).expect("the file is readable");
    // The library's count (lot J-39): « 1 jeu, 1 installé », « 14 jeux, 8 installés ».
    if !games.contains("games-library-count = { $count ->") || !games.contains("}, { $installed ->")
    {
        problems.push("games-library-count has no plural forms".to_owned());
    }
    assert_eq!(problems, Vec::<String>::new());
}
