//! The EA app (Electronic Arts) on Proton (lot G-16): Battlefield, EA SPORTS FC, Apex Legends,
//! The Sims. `sherlockos-ea-app` installs it in `~/Games/ea-app` from EA's own installer.
//!
//! Its games are read from the manifest each one keeps in its folder,
//! `__Installer/installerdata.xml` (EA's « DiP » manifest, the one Origin wrote and the EA app
//! still does), under `C:\Program Files\EA Games`, the EA app's default: the title (French,
//! else English, else the first) and the program (`<runtime><launcher><filePath>`, a registry
//! key in brackets then a path relative to the game's folder, trials left out). The EA app keeps
//! its own list encrypted (`ProgramData/EA Desktop/…/IS`): it is not read, so a game installed
//! elsewhere than the default folder is not listed.
//!
//! « Jouer » starts the game's program in the prefix: EA's games hand over to the EA app
//! themselves for the account and the DRM (`origin2://game/launch?offerIds=` would need the
//! game's offer id, which only EA's servers and the encrypted list hold). A game whose program is
//! not found opens the EA app.

use std::path::{Path, PathBuf};

use super::{Found, Launcher, Play, folders, slug, small};

pub static LAUNCHER: Launcher = Launcher {
    key: "ea",
    name: "EA app",
    helper: "sherlockos-ea-app",
    prefix: "Games/ea-app",
    exe: "drive_c/Program Files/Electronic Arts/EA Desktop/EA Desktop/EALauncher.exe",
    programs: &PROGRAMS,
    library,
};

/// The EA app's own programs, as Wine names them.
pub const PROGRAMS: [&str; 8] = [
    "ealauncher.exe",
    "eadesktop.exe",
    "eabackgroundservice.exe",
    "ealocalhostsvc.exe",
    "eaconnect_microsoft.exe",
    "qtwebengineprocess.exe",
    "link2ea.exe",
    "igoproxy64.exe",
];

/// Where the EA app installs its games by default, inside the prefix.
const GAMES: &str = "drive_c/Program Files/EA Games";
/// A game's manifest, inside its folder.
const MANIFEST: &str = "__Installer/installerdata.xml";

/// The games under the EA app's folder of games.
fn library(prefix: &Path) -> Vec<Found> {
    folders(&prefix.join(GAMES))
        .into_iter()
        .filter_map(|folder| {
            let text = small(&folder.join(MANIFEST), super::MAX_SMALL)?;
            game(&folder, &text)
        })
        .collect()
}

/// A game from its folder and its manifest's text.
pub fn game(folder: &Path, manifest: &str) -> Option<Found> {
    let name = title(manifest)
        .or_else(|| Some(folder.file_name()?.to_string_lossy().into_owned()))
        .filter(|n| !n.trim().is_empty())?;
    let local = slug(&folder.file_name()?.to_string_lossy()).or_else(|| slug(&name))?;
    let play = program(manifest)
        .map(|relative| folder.join(relative))
        .filter(|path| path.is_file())
        .map_or_else(
            || Play::Launcher(Vec::new()),
            |program| Play::Program(program, Vec::new()),
        );
    Some(Found {
        local,
        name,
        folder: folder.to_owned(),
        play,
    })
}

/// The texts of the elements `tag` of `xml`, with their opening tag's attributes.
fn elements<'a>(xml: &'a str, tag: &str) -> Vec<(&'a str, &'a str)> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut found = Vec::new();
    let mut rest = xml;
    while let Some(at) = rest.find(&open) {
        let after = &rest[at + open.len()..];
        // `<gameTitles>` is not `<gameTitle`.
        if !after.starts_with(['>', ' ', '\t', '\n', '\r']) {
            rest = after;
            continue;
        }
        let Some(end) = after.find('>') else { break };
        let attributes = &after[..end];
        let body = &after[end + 1..];
        let Some(stop) = body.find(&close) else { break };
        found.push((attributes, &body[..stop]));
        rest = &body[stop + close.len()..];
        if found.len() > 1000 {
            break;
        }
    }
    found
}

/// XML's five entities and its numeric ones decoded.
fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let Some(end) = after.find(';').filter(|e| *e <= 10) else {
            out.push('&');
            rest = after;
            continue;
        };
        let entity = &after[..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => entity
                .strip_prefix("#x")
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| entity.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        match decoded {
            Some(c) => out.push(c),
            None => out.push_str(&rest[at..at + end + 2]),
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out.trim().to_owned()
}

/// The game's title: `<gameTitle locale="fr_FR">`, else `en_US`, else the first; manifests of
/// before (Origin's DiP 1 and 2) have `<localeInfo locale="…"><title>`.
pub fn title(manifest: &str) -> Option<String> {
    let mut titles: Vec<(String, String)> = elements(manifest, "gameTitle")
        .into_iter()
        .map(|(attributes, text)| (attributes.to_owned(), unescape(text)))
        .collect();
    if titles.is_empty() {
        titles = elements(manifest, "localeInfo")
            .into_iter()
            .filter_map(|(attributes, body)| {
                let (_, text) = elements(body, "title").into_iter().next()?;
                Some((attributes.to_owned(), unescape(text)))
            })
            .collect();
    }
    titles.retain(|(_, text)| !text.is_empty());
    ["fr_FR", "en_US"]
        .iter()
        .find_map(|locale| {
            titles
                .iter()
                .find(|(attributes, _)| attributes.contains(&format!("\"{locale}\"")))
        })
        .or_else(|| titles.first())
        .map(|(_, text)| text.chars().take(128).collect())
}

/// The game's program relative to its folder: the first launcher of its runtime that is not a
/// trial's, without the registry key in brackets; never outside the folder.
pub fn program(manifest: &str) -> Option<PathBuf> {
    let (_, runtime) = elements(manifest, "runtime").into_iter().next()?;
    elements(runtime, "launcher")
        .into_iter()
        .filter(|(_, body)| {
            elements(body, "trial")
                .first()
                .is_none_or(|(_, trial)| trial.trim() != "1")
        })
        .find_map(|(_, body)| {
            let (_, path) = elements(body, "filePath").into_iter().next()?;
            let path = unescape(path);
            let relative = match path.strip_prefix('[') {
                Some(rest) => rest.split_once(']')?.1.to_owned(),
                None => path,
            };
            if relative.contains(':') {
                return None;
            }
            let relative = PathBuf::from(relative.replace('\\', "/").trim_start_matches('/'));
            let fit = relative
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
                && relative
                    .components()
                    .all(|c| matches!(c, std::path::Component::Normal(_)));
            fit.then_some(relative)
        })
}

#[cfg(test)]
mod tests {
    use super::super::tests::Home;
    use super::super::{Play, WineSource};
    use super::*;
    use crate::source::Source as _;

    /// The Sims 4's manifest, as EA's DiP 4 writes it (shortened).
    const SIMS: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<DiPManifest version="4.0">
  <contentIDs>
    <contentID>1038395</contentID>
  </contentIDs>
  <gameTitles>
    <gameTitle locale="en_US">The Sims&#8482; 4</gameTitle>
    <gameTitle locale="fr_FR">Les Sims&#x2122; 4</gameTitle>
  </gameTitles>
  <runtime>
    <launcher uid="trial">
      <filePath>[HKEY_LOCAL_MACHINE\SOFTWARE\Maxis\The Sims 4\Install Dir]Game\Bin\TS4_trial.exe</filePath>
      <trial>1</trial>
    </launcher>
    <launcher uid="full">
      <filePath>[HKEY_LOCAL_MACHINE\SOFTWARE\Maxis\The Sims 4\Install Dir]Game\Bin\TS4_x64.exe</filePath>
      <parameters></parameters>
      <trial>0</trial>
    </launcher>
  </runtime>
</DiPManifest>
"#;

    /// An older manifest, Origin's DiP 2.
    const BF4: &str = r#"<game manifestVersion="2.0">
  <metadata>
    <localeInfo locale="en_US"><title>Battlefield 4&#8482;</title></localeInfo>
  </metadata>
  <runtime>
    <launcher><filePath>[HKEY_LOCAL_MACHINE\SOFTWARE\EA Games\Battlefield 4\Install Dir]bf4.exe</filePath></launcher>
  </runtime>
</game>"#;

    #[test]
    fn a_manifest_gives_the_title_and_the_program() {
        assert_eq!(title(SIMS).as_deref(), Some("Les Sims™ 4"));
        assert_eq!(program(SIMS), Some(PathBuf::from("Game/Bin/TS4_x64.exe")));
        assert_eq!(title(BF4).as_deref(), Some("Battlefield 4™"));
        assert_eq!(program(BF4), Some(PathBuf::from("bf4.exe")));
        assert_eq!(title("<gameTitles></gameTitles>"), None);
        assert_eq!(
            unescape("Tom &amp; Jerry &bogus; &"),
            "Tom & Jerry &bogus; &"
        );
        for hostile in [
            "<runtime><launcher><filePath>[K]..\\..\\x.exe</filePath></launcher></runtime>",
            "<runtime><launcher><filePath>[K]C:\\x.exe</filePath></launcher></runtime>",
            "<runtime><launcher><filePath>[K]x.dll</filePath></launcher></runtime>",
        ] {
            assert_eq!(program(hostile), None, "{hostile}");
        }
    }

    #[test]
    fn the_games_of_the_ea_app() {
        let (home, places) = Home::new("ea");
        home.file("bin/sherlockos-ea-app", "");
        home.file(&format!("Games/ea-app/{}", LAUNCHER.exe), "MZ");
        let games = "Games/ea-app/drive_c/Program Files/EA Games";
        home.file(&format!("{games}/The Sims 4/{MANIFEST}"), SIMS);
        home.file(&format!("{games}/The Sims 4/Game/Bin/TS4_x64.exe"), "MZ");
        home.file(&format!("{games}/Battlefield 4/{MANIFEST}"), BF4);
        home.file(&format!("{games}/Not A Game/readme.txt"), "");
        let source = WineSource::find(&places, &LAUNCHER).unwrap();
        let listed = source.games();
        let names: Vec<_> = listed
            .iter()
            .map(|g| (g.id.as_str(), g.name.as_str()))
            .collect();
        assert_eq!(
            names,
            [
                ("ea:battlefield-4", "Battlefield 4™"),
                ("ea:the-sims-4", "Les Sims™ 4")
            ]
        );
        let found = (LAUNCHER.library)(&home.0.join("Games/ea-app"));
        let sims = found.iter().find(|f| f.local == "the-sims-4").unwrap();
        assert_eq!(
            sims.play,
            Play::Program(
                home.0
                    .join(format!("{games}/The Sims 4/Game/Bin/TS4_x64.exe")),
                Vec::new()
            )
        );
        let bf4 = found.iter().find(|f| f.local == "battlefield-4").unwrap();
        assert_eq!(
            bf4.play,
            Play::Launcher(Vec::new()),
            "its program is missing"
        );
        assert_eq!(
            source.launch(&listed[0].id).unwrap().args[0],
            "launch",
            "the EA app opens"
        );
    }
}
