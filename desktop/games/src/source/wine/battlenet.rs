//! Battle.net (Blizzard) on Proton (lot G-18): World of Warcraft, Overwatch 2, Diablo,
//! Hearthstone, StarCraft, Call of Duty… `sherlockos-battlenet` installs it in
//! `~/Games/battlenet` from Blizzard's own installer.
//!
//! Its games are read from its agent's database, `ProgramData/Battle.net/Agent/product.db`, a
//! protobuf message (`Database`) of `ProductInstall`s (field 1): each its `uid` (1), its
//! `product_code` (2) and its settings (3), whose `install_path` (1) is the game's folder, as
//! the community describes the format (Blizzard does not document it). The agent's and the Battle.net app's own entries are
//! left out. « Jouer » runs `Battle.net.exe --exec="launch <code>"`, Battle.net's command line
//! for a game, with the code of each known product; a product whose code is not known opens
//! Battle.net.

use std::path::Path;

use super::{Found, Launcher, Play, registry, valid};

pub static LAUNCHER: Launcher = Launcher {
    key: "battlenet",
    name: "Battle.net",
    helper: "sherlockos-battlenet",
    prefix: "Games/battlenet",
    exe: "drive_c/Program Files (x86)/Battle.net/Battle.net Launcher.exe",
    programs: &PROGRAMS,
    library,
};

/// Battle.net's own programs, as Wine names them.
pub const PROGRAMS: [&str; 6] = [
    "battle.net launcher.exe",
    "battle.net.exe",
    "battle.net helper.exe",
    "agent.exe",
    "blizzarderror.exe",
    "blizzardbrowser.exe",
];

/// Battle.net's program that takes `--exec`.
const CLIENT: &str = "drive_c/Program Files (x86)/Battle.net/Battle.net.exe";
/// The agent's database, inside the prefix.
const PRODUCT_DB: &str = "drive_c/ProgramData/Battle.net/Agent/product.db";
/// Bytes read of the database, at most.
const MAX_DB: u64 = 16 * 1024 * 1024;

/// Blizzard's products: their code in `product.db`, their code for `--exec="launch …"`, their
/// name. The codes are those Battle.net's own shortcuts are known to use.
const PRODUCTS: [(&str, &str, &str); 20] = [
    ("wow", "WoW", "World of Warcraft"),
    ("wow_classic", "WoWC", "World of Warcraft Classic"),
    ("wow_classic_era", "WoWC", "World of Warcraft Classic Era"),
    ("pro", "Pro", "Overwatch 2"),
    ("d3", "D3", "Diablo III"),
    ("fenris", "Fen", "Diablo IV"),
    ("osi", "OSI", "Diablo II: Resurrected"),
    ("anbs", "ANBS", "Diablo Immortal"),
    ("hs_beta", "WTCG", "Hearthstone"),
    ("s1", "S1", "StarCraft"),
    ("s2", "S2", "StarCraft II"),
    ("hero", "Hero", "Heroes of the Storm"),
    ("w3", "W3", "Warcraft III: Reforged"),
    ("rtro", "RTRO", "Blizzard Arcade Collection"),
    ("wlby", "WLBY", "Crash Bandicoot 4"),
    ("viper", "VIPR", "Call of Duty: Black Ops 4"),
    ("odin", "ODIN", "Call of Duty: Modern Warfare"),
    (
        "lazarus",
        "LAZR",
        "Call of Duty: Modern Warfare 2 Campaign Remastered",
    ),
    ("zeus", "ZEUS", "Call of Duty: Black Ops Cold War"),
    ("auks", "AUKS", "Call of Duty"),
];

/// The entries of the database that are no game.
const NOT_GAMES: [&str; 3] = ["agent", "bna", "battle.net"];

/// A product of the database: its uid, its code, its folder as Battle.net wrote it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Product {
    pub uid: String,
    pub code: String,
    pub path: String,
}

/// A varint at `at` of `data`, and where the next field starts.
fn varint(data: &[u8], mut at: usize) -> Option<(u64, usize)> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let byte = *data.get(at)?;
        at += 1;
        value |= u64::from(byte & 0x7F) << shift;
        if byte & 0x80 == 0 {
            return Some((value, at));
        }
    }
    None
}

/// The fields of a protobuf message: their number and, for the length-delimited ones (strings,
/// messages), their bytes; the others are skipped. `None` for a message cut or malformed.
fn fields(data: &[u8]) -> Option<Vec<(u64, &[u8])>> {
    let mut found = Vec::new();
    let mut at = 0;
    while at < data.len() {
        let (key, next) = varint(data, at)?;
        at = next;
        match key & 7 {
            0 => at = varint(data, at)?.1,
            1 => at = at.checked_add(8)?,
            2 => {
                let (len, next) = varint(data, at)?;
                let end = next.checked_add(usize::try_from(len).ok()?)?;
                found.push((key >> 3, data.get(next..end)?));
                at = end;
            }
            5 => at = at.checked_add(4)?,
            _ => return None,
        }
        if at > data.len() || found.len() > 100_000 {
            return None;
        }
    }
    Some(found)
}

fn text(bytes: &[u8]) -> Option<String> {
    std::str::from_utf8(bytes).ok().map(str::to_owned)
}

/// The products of `product.db`'s bytes.
pub fn products(db: &[u8]) -> Vec<Product> {
    let Some(top) = fields(db) else {
        return Vec::new();
    };
    top.into_iter()
        .filter(|(number, _)| *number == 1)
        .filter_map(|(_, install)| {
            let install = fields(install)?;
            let get = |n: u64| install.iter().find(|(f, _)| *f == n).map(|(_, b)| *b);
            let settings = fields(get(3)?)?;
            let path = settings.iter().find(|(f, _)| *f == 1).map(|(_, b)| *b)?;
            Some(Product {
                uid: text(get(1)?)?,
                code: text(get(2)?)?,
                path: text(path)?,
            })
        })
        .take(super::MAX_GAMES)
        .collect()
}

/// The games of the prefix's `product.db`.
fn library(prefix: &Path) -> Vec<Found> {
    let Some(bytes) = read(&prefix.join(PRODUCT_DB)) else {
        return Vec::new();
    };
    games(prefix, &products(&bytes))
}

/// The database's bytes, never through a link, within `MAX_DB`.
fn read(path: &Path) -> Option<Vec<u8>> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    (meta.is_file() && meta.len() <= MAX_DB).then(|| std::fs::read(path).ok())?
}

/// The games among `products`, in the prefix.
pub fn games(prefix: &Path, products: &[Product]) -> Vec<Found> {
    products
        .iter()
        .filter(|p| {
            !NOT_GAMES
                .iter()
                .any(|n| p.uid.eq_ignore_ascii_case(n) || p.code.eq_ignore_ascii_case(n))
        })
        .filter_map(|product| {
            let folder = registry::unix_path(prefix, &product.path)?;
            if !folder.is_dir() {
                return None;
            }
            let known = PRODUCTS
                .iter()
                .find(|(code, _, _)| product.code.eq_ignore_ascii_case(code));
            let name = known.map_or_else(
                || {
                    folder
                        .file_name()
                        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
                },
                |(_, _, name)| (*name).to_owned(),
            );
            let play = match known {
                Some((_, launch, _)) => {
                    Play::Program(prefix.join(CLIENT), vec![format!("--exec=launch {launch}")])
                }
                None => Play::Launcher(Vec::new()),
            };
            Some(Found {
                local: Some(product.uid.to_ascii_lowercase()).filter(|uid| valid(uid))?,
                name,
                folder,
                play,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::WineSource;
    use super::super::tests::Home;
    use super::*;
    use crate::source::Source as _;

    /// A length-delimited field.
    fn field(number: u64, bytes: &[u8]) -> Vec<u8> {
        let mut out = vec![u8::try_from(number << 3 | 2).unwrap()];
        let mut len = bytes.len();
        loop {
            let byte = u8::try_from(len & 0x7F).unwrap();
            len >>= 7;
            out.push(if len > 0 { byte | 0x80 } else { byte });
            if len == 0 {
                break;
            }
        }
        out.extend_from_slice(bytes);
        out
    }

    /// A `ProductInstall`, with a varint field and a fixed one around, as the agent writes more.
    fn install(uid: &str, code: &str, path: &str) -> Vec<u8> {
        let mut settings = field(1, path.as_bytes());
        settings.extend(field(2, b"EU"));
        let mut message = field(1, uid.as_bytes());
        message.extend([0x20, 0x96, 0x01]);
        message.extend(field(2, code.as_bytes()));
        message.extend(field(3, &settings));
        message.extend([0x2d, 1, 2, 3, 4]);
        field(1, &message)
    }

    #[test]
    fn the_products_of_the_agent_s_database() {
        let mut db = install("agent", "agent", "C:/ProgramData/Battle.net/Agent");
        db.extend(install(
            "hs_beta",
            "hs_beta",
            "C:/Program Files (x86)/Hearthstone",
        ));
        db.extend(field(2, b"an install under way"));
        let found = products(&db);
        assert_eq!(found.len(), 2);
        assert_eq!(
            found[1],
            Product {
                uid: "hs_beta".into(),
                code: "hs_beta".into(),
                path: "C:/Program Files (x86)/Hearthstone".into()
            }
        );
        assert!(products(&db[..db.len() - 3]).is_empty(), "cut: nothing");
        assert!(products(&[0xff; 12]).is_empty());
    }

    #[test]
    fn the_games_of_battle_net() {
        let (home, places) = Home::new("battlenet");
        home.file("bin/sherlockos-battlenet", "");
        let prefix = home.0.join("Games/battlenet");
        home.file(&format!("Games/battlenet/{}", LAUNCHER.exe), "MZ");
        home.file(
            "Games/battlenet/drive_c/Program Files (x86)/Hearthstone/Hearthstone.exe",
            "MZ",
        );
        home.file(
            "Games/battlenet/drive_c/Program Files (x86)/Overwatch/x",
            "",
        );
        home.file("Games/battlenet/drive_c/Games/Mystery/x", "");
        let mut db = install("agent", "agent", "C:/ProgramData/Battle.net/Agent");
        db.extend(install(
            "battle.net",
            "bna",
            "C:/Program Files (x86)/Battle.net",
        ));
        db.extend(install(
            "hs_beta",
            "hs_beta",
            "C:/Program Files (x86)/Hearthstone",
        ));
        db.extend(install(
            "prometheus",
            "pro",
            "C:/Program Files (x86)/Overwatch",
        ));
        db.extend(install("mystery", "mystery", "C:/Games/Mystery"));
        db.extend(install("d3", "d3", "C:/Program Files (x86)/Diablo III"));
        db.extend(install("--help", "wow", "C:/Games/Mystery"));
        home.file(&format!("Games/battlenet/{PRODUCT_DB}"), "");
        std::fs::write(prefix.join(PRODUCT_DB), &db).unwrap();
        let source = WineSource::find(&places, &LAUNCHER).unwrap();
        let listed = source.games();
        let names: Vec<_> = listed
            .iter()
            .map(|g| (g.id.as_str(), g.name.as_str()))
            .collect();
        assert_eq!(
            names,
            [
                ("battlenet:hs_beta", "Hearthstone"),
                ("battlenet:mystery", "Mystery"),
                ("battlenet:prometheus", "Overwatch 2")
            ],
            "the agent, the app, a missing folder and a hostile uid left out"
        );
        let p = prefix.to_str().unwrap();
        let client = prefix.join(CLIENT);
        assert_eq!(
            source.launch(&listed[0].id).unwrap().args,
            [
                "run",
                "--prefix",
                p,
                "--",
                client.to_str().unwrap(),
                "--exec=launch WTCG"
            ]
        );
        assert_eq!(
            source.launch(&listed[1].id).unwrap().args,
            ["launch", "--prefix", p],
            "an unknown product opens Battle.net"
        );
    }
}
