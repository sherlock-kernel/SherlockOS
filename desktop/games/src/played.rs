//! The play time SherlockOS counts itself (lot G-14), for the games whose launcher keeps none
//! on the machine (the RSI Launcher's Star Citizen): from the game seen running by the Games
//! interface (`Source::running`) to its end, and its last start. A launcher's own count, where
//! it keeps one (Steam, Heroic, Prism Launcher, a game added by hand), is always the one shown:
//! this one only fills what a listing lacks (`fill`).
//!
//! `$XDG_DATA_HOME/sherlockos/games/played.json`, versioned, read within bounds, written whole
//! (a temporary file renamed over it): `{"version": 1, "games": {"<id>": {"seconds": …,
//! "last": …}}}`, `last` in seconds since 1970.

use std::collections::BTreeMap;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde_json::{Value, json};

use crate::source::{Id, LastPlayed, Listed, Played};

/// The ledger, under the user's data folder.
pub const FILE: &str = "sherlockos/games/played.json";
/// The version written; a newer one is read, never written over.
const VERSION: u64 = 1;
/// Bytes read of the ledger, at most.
const MAX_FILE: u64 = 1024 * 1024;
/// Games kept, at most.
const MAX_GAMES: usize = 2000;
/// The longest run counted: a game seen running longer was left so by a stopped clock.
const MAX_RUN: u64 = 7 * 24 * 3600;

/// One reading and writing of the ledger at a time, in this process.
static LEDGER: Mutex<()> = Mutex::new(());

/// What is counted of one game.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Count {
    pub seconds: u64,
    /// Its last start, in seconds since 1970.
    pub last: Option<u64>,
}

/// The ledger's games by id, and its version; nothing when it is absent or unreadable.
pub fn parse(text: &str) -> (u64, BTreeMap<String, Count>) {
    let Ok(value) = serde_json::from_str::<Value>(text) else {
        return (VERSION, BTreeMap::new());
    };
    let version = value["version"].as_u64().unwrap_or(VERSION);
    let games = value["games"]
        .as_object()
        .map(|games| {
            games
                .iter()
                .filter(|(id, _)| Id::parse(id).is_some())
                .take(MAX_GAMES)
                .map(|(id, count)| {
                    let count = Count {
                        seconds: count["seconds"].as_u64().unwrap_or(0),
                        last: count["last"].as_u64(),
                    };
                    (id.clone(), count)
                })
                .collect()
        })
        .unwrap_or_default();
    (version, games)
}

/// The ledger's text.
pub fn render(games: &BTreeMap<String, Count>) -> String {
    let games: serde_json::Map<String, Value> = games
        .iter()
        .map(|(id, count)| {
            let mut entry = json!({ "seconds": count.seconds });
            if let Some(last) = count.last {
                entry["last"] = json!(last);
            }
            (id.clone(), entry)
        })
        .collect();
    let mut text = serde_json::to_string_pretty(&json!({ "version": VERSION, "games": games }))
        .unwrap_or_default();
    text.push('\n');
    text
}

/// The ledger of the data folder `data_home`.
pub fn file(data_home: &Path) -> PathBuf {
    data_home.join(FILE)
}

/// The ledger read: its version and its games.
pub fn read(file: &Path) -> (u64, BTreeMap<String, Count>) {
    let Ok(opened) = std::fs::File::open(file) else {
        return (VERSION, BTreeMap::new());
    };
    let mut text = String::new();
    if opened.take(MAX_FILE).read_to_string(&mut text).is_err() {
        return (VERSION, BTreeMap::new());
    }
    parse(&text)
}

/// Changes the count of `id` with `change`, and writes the ledger whole; never a newer one.
fn update(file: &Path, id: &Id, change: impl FnOnce(&mut Count)) -> std::io::Result<()> {
    let _one = LEDGER.lock().unwrap_or_else(PoisonError::into_inner);
    let (version, mut games) = read(file);
    if version > VERSION {
        return Err(std::io::Error::other("a newer ledger of play time"));
    }
    if !games.contains_key(id.as_str()) && games.len() >= MAX_GAMES {
        return Ok(());
    }
    change(games.entry(id.as_str().to_owned()).or_default());
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = file.with_extension("tmp");
    std::fs::write(&tmp, render(&games))?;
    std::fs::rename(&tmp, file)
}

/// `id` started at `at` (seconds since 1970).
pub fn started(file: &Path, id: &Id, at: u64) -> std::io::Result<()> {
    update(file, id, |count| count.last = Some(at))
}

/// `id` ended after running `seconds`.
pub fn ended(file: &Path, id: &Id, seconds: u64) -> std::io::Result<()> {
    let seconds = seconds.min(MAX_RUN);
    update(file, id, |count| {
        count.seconds = count.seconds.saturating_add(seconds);
    })
}

/// Fills what `games` lack, their play time and their last start, from `counted`: a
/// launcher's own count is always kept.
pub fn fill(games: &mut [Listed], counted: &BTreeMap<String, Count>) {
    for game in games {
        let Some(count) = counted.get(game.id.as_str()) else {
            continue;
        };
        if game.playtime.is_none() && count.seconds >= 60 {
            game.playtime = Some(Played::Minutes(count.seconds / 60));
        }
        if game.last_played.is_none()
            && let Some(last) = count.last
        {
            game.last_played = Some(LastPlayed::Seconds(last));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::Install;

    fn listed(id: &str, playtime: Option<Played>) -> Listed {
        Listed {
            id: Id::parse(id).unwrap(),
            name: id.to_owned(),
            installed: true,
            size: None,
            last_played: None,
            playtime,
            install: Install::Native,
        }
    }

    #[test]
    fn a_game_counted_from_its_start_to_its_end() {
        let dir = std::env::temp_dir().join(format!("games-played-{}", std::process::id()));
        let file = file(&dir);
        let sc = Id::parse("rsi:star-citizen").unwrap();
        started(&file, &sc, 1_795_000_000).unwrap();
        ended(&file, &sc, 3600).unwrap();
        started(&file, &sc, 1_795_100_000).unwrap();
        ended(&file, &sc, 30 * 24 * 3600).unwrap();
        let (_, games) = read(&file);
        assert_eq!(
            games.get("rsi:star-citizen"),
            Some(&Count {
                seconds: 3600 + MAX_RUN,
                last: Some(1_795_100_000)
            }),
            "a week at most for one run"
        );

        let mut listed = vec![
            listed("rsi:star-citizen", None),
            listed("steam:70", Some(Played::Minutes(5))),
        ];
        let mut counted = games.clone();
        counted.insert(
            "steam:70".into(),
            Count {
                seconds: 600,
                last: Some(1),
            },
        );
        fill(&mut listed, &counted);
        assert_eq!(
            listed[0].playtime,
            Some(Played::Minutes((3600 + MAX_RUN) / 60))
        );
        assert_eq!(
            listed[0].last_played,
            Some(LastPlayed::Seconds(1_795_100_000))
        );
        assert_eq!(listed[1].playtime, Some(Played::Minutes(5)), "Steam's own");
        assert_eq!(
            listed[1].last_played,
            Some(LastPlayed::Seconds(1)),
            "what it lacked"
        );

        // A newer ledger is never written over.
        std::fs::write(&file, "{\"version\": 9, \"games\": {}}").unwrap();
        assert!(started(&file, &sc, 1).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_ledger_is_read_within_its_rules() {
        let (version, games) = parse(
            "{\"version\": 1, \"games\": {\"rsi:star-citizen\": {\"seconds\": 120, \"last\": 5},\
             \"/bin/sh\": {\"seconds\": 1}, \"steam:70\": {}}}",
        );
        assert_eq!(version, 1);
        assert_eq!(games.len(), 2, "only ids a source accepts");
        assert_eq!(games["steam:70"], Count::default());
        assert!(parse("not json").1.is_empty());
        let (_, back) = parse(&render(&games));
        assert_eq!(back, games);
    }
}
