use super::*;
use crate::source::Art;

/// A temporary home, removed at the end of the test.
struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> (Self, Places) {
        let dir = std::env::temp_dir().join(format!("games-heroic-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        let places = Places::at(&dir, &dir, &dir.join("bin"));
        (Self(dir), places)
    }

    fn file(&self, path: &str, text: &str) -> PathBuf {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    }

    /// Heroic's files as version 2.22 writes them, from the fixtures, in `config`.
    fn heroic(&self, config: &str) {
        for (path, text) in [
            (
                "legendaryConfig/legendary/installed.json",
                include_str!("fixtures/legendary-installed.json"),
            ),
            (
                "gog_store/installed.json",
                include_str!("fixtures/gog-installed.json"),
            ),
            (
                "nile_config/nile/installed.json",
                include_str!("fixtures/nile-installed.json"),
            ),
            (
                "store_cache/legendary_library.json",
                include_str!("fixtures/legendary_library.json"),
            ),
            (
                "store_cache/gog_library.json",
                include_str!("fixtures/gog_library.json"),
            ),
            (
                "store_cache/nile_library.json",
                include_str!("fixtures/nile_library.json"),
            ),
            (
                "store/timestamp.json",
                include_str!("fixtures/timestamp.json"),
            ),
            (
                "GamesConfig/Fortnite.json",
                include_str!("fixtures/games-config-fortnite.json"),
            ),
        ] {
            self.file(&format!("{config}/{path}"), text);
        }
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const FALLOUT: &str = "heroic:nile:amzn1.adg.product.5c6b1bc4-3d5e-4c43-9b8e-0e0d5b84c9e1";

#[test]
fn names_of_the_three_stores_only() {
    for good in [
        "legendary:Fortnite",
        "legendary:Quail_x-1",
        "gog:1207658924",
        "nile:amzn1.adg.product.5c6b1bc4-3d5e-4c43-9b8e-0e0d5b84c9e1",
    ] {
        assert!(valid(good), "{good}");
    }
    for bad in [
        "",
        "legendary:",
        "legendary:a.b",
        "legendary:-x",
        "gog:a&runner=x",
        "gog:a?x",
        "nile:.x",
        "nile:a..b",
        "nile:a/b",
        "nile:-x",
        "epic:Fortnite",
        "sideload:abc",
        "Fortnite",
    ] {
        assert!(!valid(bad), "{bad}");
    }
    assert!(!valid(&format!("legendary:{}", "a".repeat(101))));
}

#[test]
fn reads_the_games_of_epic_gog_and_amazon() {
    let (home, _) = Home::new("read");
    home.heroic("heroic");
    let games = read(&home.0.join("heroic"), Install::Flatpak);
    let ids: Vec<&str> = games.iter().map(|g| g.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "heroic:legendary:Fortnite",
            "heroic:gog:1207658924",
            "heroic:gog:1453375253",
            FALLOUT,
        ],
        "the DLC and the hostile names left out"
    );
    assert!(ids.iter().all(|id| Id::parse(id).is_some()));
    let fortnite = &games[0];
    assert_eq!(fortnite.name, "Fortnite");
    assert_eq!(fortnite.size, Some(30_000_000_000));
    assert_eq!(fortnite.playtime, Some(Played::Minutes(95)));
    assert_eq!(
        fortnite.last_played,
        Some(LastPlayed::Seconds(1_795_809_600)),
        "2026-11-27T20:00:00.000Z"
    );
    assert_eq!(fortnite.install, Install::Flatpak);
    // GOG's list has no title: the library cache's.
    assert_eq!(games[1].name, "GWENT: The Witcher Card Game");
    assert_eq!(games[1].size, Some(13_207_024_435), "12.3 GiB");
    assert_eq!(games[1].playtime, Some(Played::Minutes(12)));
    assert_eq!(
        games[1].last_played,
        Some(LastPlayed::Text("not a date".into()))
    );
    assert_eq!(games[2].size, Some(640 * 1024 * 1024));
    assert_eq!(games[3].name, "Fallout 3: Game of the Year Edition");
    assert_eq!(games[3].size, Some(7_000_000_000));
    assert!(games.iter().all(|g| g.installed));
}

#[test]
fn without_the_library_cache_a_game_is_named_by_its_folder() {
    let (home, _) = Home::new("folder");
    home.file(
        "heroic/gog_store/installed.json",
        include_str!("fixtures/gog-installed.json"),
    );
    home.file(
        "heroic/nile_config/nile/installed.json",
        include_str!("fixtures/nile-installed.json"),
    );
    let games = read(&home.0.join("heroic"), Install::Native);
    let names: Vec<&str> = games.iter().map(|g| g.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Gwent",
            "Stardew Valley",
            "Fallout 3 Game of the Year Edition"
        ]
    );
    // Broken files: nothing, and no panic.
    home.file("heroic/gog_store/installed.json", "{\"installed\": 3}");
    home.file("heroic/nile_config/nile/installed.json", "[");
    assert!(read(&home.0.join("heroic"), Install::Native).is_empty());
}

#[test]
fn dates_and_sizes_as_heroic_writes_them() {
    assert_eq!(iso_seconds("1970-01-01T00:00:00.000Z"), Some(0));
    assert_eq!(iso_seconds("2000-03-01T00:00:00Z"), Some(951_868_800));
    assert_eq!(iso_seconds("2026-11-27T20:00:00.000Z"), Some(1_795_809_600));
    for bad in [
        "",
        "2026-11-27",
        "2026-13-01T00:00:00Z",
        "2026-11-27T20:00:00",
    ] {
        assert_eq!(iso_seconds(bad), None, "{bad}");
    }
    assert_eq!(parse_size("1 KiB"), Some(1024));
    assert_eq!(parse_size("1.5 GB"), Some(1_500_000_000));
    for bad in ["", "12", "12 parsecs", "-1 GiB", "NaN GiB"] {
        assert_eq!(parse_size(bad), None, "{bad}");
    }
}

#[test]
fn covers_from_heroic_s_image_cache() {
    let (home, places) = Home::new("art");
    home.heroic(".config/heroic");
    let heroic = Heroic::find(&places).expect("its configuration folder");
    assert_eq!(heroic.install(), Install::Native);
    let config = heroic.config().to_owned();
    // The cache names a picture by the SHA-256 of its address, in hexadecimal.
    let abc = home.file(
        ".config/heroic/images-cache/ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        "png",
    );
    assert_eq!(cached_image(&config, "abc"), Some(abc));
    let fortnite = Id::parse("heroic:legendary:Fortnite").unwrap();
    assert_eq!(heroic.art(&fortnite, Art::Portrait), None, "not cached yet");
    // Heroic's cards ask Epic for a smaller picture: that address is the one cached.
    let square = "https://cdn1.epicgames.com/offer/fn/EGS_Fortnite_1200x1600.jpg";
    std::fs::write(
        images(&config, &format!("{square}?h=400&resize=1&w=300")),
        "jpg",
    )
    .unwrap();
    assert!(heroic.art(&fortnite, Art::Portrait).is_some());
    assert_eq!(heroic.art(&fortnite, Art::Header), None);
    let cover = "https://cdn1.epicgames.com/offer/fn/EGS_Fortnite_2560x1440.jpg";
    let header = images(&config, cover);
    std::fs::write(&header, "jpg").unwrap();
    assert_eq!(heroic.art(&fortnite, Art::Header), Some(header.clone()));
    assert_eq!(
        heroic.art(&fortnite, Art::Hero),
        Some(header),
        "no background"
    );
    // GOG's page shows its background, its cards the plain address.
    let gwent = Id::parse("heroic:gog:1207658924").unwrap();
    let background = images(&config, "https://images.gog-statics.com/9b1e4c77.jpg");
    std::fs::write(&background, "jpg").unwrap();
    assert_eq!(heroic.art(&gwent, Art::Hero), Some(background));
    let vertical = images(
        &config,
        "https://images.gog-statics.com/2f3c6d8a_glx_vertical_cover.jpg",
    );
    std::fs::write(&vertical, "jpg").unwrap();
    assert_eq!(heroic.art(&gwent, Art::Portrait), Some(vertical));
    // An empty file (a download stopped half way) is no picture.
    let stardew = Id::parse("heroic:gog:1453375253").unwrap();
    std::fs::write(
        images(&config, "https://images.gog-statics.com/5d0f7d.jpg"),
        "",
    )
    .unwrap();
    assert_eq!(heroic.art(&stardew, Art::Header), None);
    assert_eq!(heroic.art(&stardew, Art::Portrait), None, "`fallback`");
    assert_eq!(heroic.art(&Id::new("steam", "70"), Art::Portrait), None);
}

/// Where Heroic's cache keeps the picture at `url`.
fn images(config: &Path, url: &str) -> PathBuf {
    use sha2::Digest as _;
    let hex: String = sha2::Sha256::digest(url.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let dir = config.join("images-cache");
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(hex)
}

#[test]
fn the_flatpak_and_its_launch_through_heroic() {
    let (home, places) = Home::new("flatpak");
    let flatpak = home.file("bin/flatpak", "");
    home.heroic(".var/app/com.heroicgameslauncher.hgl/config/heroic");
    let heroic = Heroic::find(&places).expect("the Flatpak's configuration");
    assert_eq!(heroic.install(), Install::Flatpak);
    assert_eq!(heroic.games().len(), 4);
    let play = heroic.launch(&Id::parse(FALLOUT).unwrap()).unwrap();
    assert_eq!(play.program, flatpak);
    assert_eq!(
        play.args,
        [
            "run",
            "com.heroicgameslauncher.hgl",
            "--no-gui",
            "heroic://launch?appName=amzn1.adg.product.5c6b1bc4-3d5e-4c43-9b8e-0e0d5b84c9e1&runner=nile",
        ]
    );
    let open = heroic.launcher().unwrap();
    assert_eq!(
        open.args,
        ["run", "com.heroicgameslauncher.hgl"],
        "no helper"
    );
    assert!(heroic.launch(&Id::new("steam", "70")).is_err());
    assert!(heroic.launch(&Id::new(KEY, "gog:a&b")).is_err());
}

#[test]
fn the_helper_alone_offers_to_install_heroic() {
    let (home, places) = Home::new("helper");
    assert!(Heroic::find(&places).is_none(), "nothing of Heroic's");
    let helper = home.file("bin/sherlockos-heroic", "");
    let heroic = Heroic::find(&places).expect("found by its helper");
    assert_eq!(heroic.install(), Install::Flatpak);
    assert!(heroic.games().is_empty());
    let open = heroic.launcher().unwrap();
    assert_eq!((open.program, open.args), (helper, vec!["open".to_owned()]));
    let system = Path::new("/var/lib/flatpak/app").join(FLATPAK).is_dir();
    if !system {
        assert_eq!(heroic.launcher_state(), LauncherState::Missing);
    }
    // The helper installing: its progress, while its process lives.
    let me = std::process::id();
    home.file(
        &format!(".local/share/{STATE_FILE}"),
        &format!("running {me} 150 600\n"),
    );
    assert_eq!(heroic.launcher_state(), LauncherState::Installing(Some(25)));
    home.file(
        &format!(".local/share/{STATE_FILE}"),
        &format!("running {me} 0 0\n"),
    );
    assert_eq!(heroic.launcher_state(), LauncherState::Installing(None));
    home.file(
        &format!(".local/share/{STATE_FILE}"),
        "running 4194305 150 600\n",
    );
    if !system {
        assert_eq!(heroic.launcher_state(), LauncherState::Missing, "it died");
    }
    // Installed for the user: ready.
    home.file("bin/flatpak", "");
    std::fs::create_dir_all(home.0.join(".local/share/flatpak/app").join(FLATPAK)).unwrap();
    assert_eq!(heroic.launcher_state(), LauncherState::Ready);
    for bad in ["", "done", "running 0 1 2", "running x 1 2", "running 1 2"] {
        assert_eq!(parse_state(bad), None, "{bad}");
    }
}

#[test]
fn a_native_heroic_and_its_settings_per_game() {
    let (home, places) = Home::new("native");
    let program = home.file("bin/heroic", "");
    home.heroic(".config/heroic");
    let heroic = Heroic::find(&places).unwrap();
    assert_eq!(heroic.launcher_state(), LauncherState::Ready);
    let fortnite = Id::parse("heroic:legendary:Fortnite").unwrap();
    let play = heroic.launch(&fortnite).unwrap();
    assert_eq!(play.program, program);
    assert_eq!(
        play.args,
        [
            "--no-gui",
            "heroic://launch?appName=Fortnite&runner=legendary"
        ]
    );
    assert_eq!(
        heroic.chosen_tool(&fortnite).as_deref(),
        Some("GE-Proton10-25")
    );
    assert_eq!(heroic.details(&fortnite).runtime, Runtime::Compat);
    let stardew = Id::parse("heroic:gog:1453375253").unwrap();
    assert_eq!(heroic.details(&stardew).runtime, Runtime::Native, "linux");
    assert_eq!(heroic.chosen_tool(&stardew), None);
    assert_eq!(
        heroic.details(&Id::parse(FALLOUT).unwrap()).runtime,
        Runtime::Compat
    );
    // A new game installed in Heroic changes the stamp: the library is read again at once.
    let before = heroic.stamp();
    home.file(
        ".config/heroic/nile_config/nile/installed.json",
        "[{\"id\": \"amzn1.x\", \"path\": \"/jeux/X\", \"size\": 1}]",
    );
    assert_ne!(heroic.stamp(), before);
}

#[test]
fn a_game_by_its_processes() {
    let (home, _) = Home::new("proc");
    let proc = home.0.join("proc");
    let process = |pid: u32, environ: &str, cmdline: &str| {
        home.file(&format!("proc/{pid}/environ"), environ);
        home.file(&format!("proc/{pid}/cmdline"), cmdline);
    };
    let uid = own_uid();
    let fortnite = "HOME=/home/joueur\0HEROIC_APP_NAME=Fortnite\0HEROIC_APP_RUNNER=legendary\0";
    process(1, "HOME=/root\0", "/sbin/init\0");
    process(30, "HOME=/home/joueur\0", "C:\\Games\\Other.exe\0");
    assert_eq!(
        processes(&proc, uid, &[]),
        Running::default(),
        "not Heroic's"
    );
    process(
        40,
        fortnite,
        "/usr/bin/python3\0/app/bin/legendary\0launch\0Fortnite\0",
    );
    process(
        41,
        fortnite,
        "C:\\windows\\system32\\steam.exe\0Z:\\x\\Fortnite.exe\0",
    );
    assert_eq!(
        processes(&proc, uid, &[]),
        Running {
            game: None,
            preparing: Some("legendary:Fortnite".into()),
            pids: vec![
                ("legendary:Fortnite".into(), 40),
                ("legendary:Fortnite".into(), 41)
            ],
        }
    );
    process(
        42,
        fortnite,
        "Z:\\home\\joueur\\Games\\Heroic\\Fortnite\\FortniteLauncher.exe\0-epicapp=Fortnite\0",
    );
    let running = processes(&proc, uid, &[]);
    assert_eq!(running.game.as_deref(), Some("legendary:Fortnite"));
    assert_eq!(running.preparing, None, "the game runs");
    let mut pids: Vec<u32> = running.pids.iter().map(|(_, pid)| *pid).collect();
    pids.sort_unstable();
    assert_eq!(pids, [40, 41, 42], "every process of the game, Wine's too");
    assert_eq!(
        processes(&proc, uid.wrapping_add(1), &[]),
        Running::default(),
        "another user's"
    );
    // A name that is not one of Heroic's: nothing.
    assert_eq!(
        game_of(b"HEROIC_APP_NAME=a&b\0HEROIC_APP_RUNNER=gog\0"),
        None
    );
    assert_eq!(game_of(b"HEROIC_APP_NAME=x\0"), None);
}

/// Lot G-14: a native game runs once a program under its folder does; gogdl alone is its start.
#[test]
fn a_native_game_by_its_folder() {
    let (home, _) = Home::new("proc-native");
    let proc = home.0.join("proc");
    let uid = own_uid();
    let gog = "HEROIC_APP_NAME=1207658930\0HEROIC_APP_RUNNER=gog\0";
    home.file("proc/50/environ", gog);
    home.file(
        "proc/50/cmdline",
        "/app/bin/gogdl\0launch\0/home/joueur/Games/Heroic/Stardew\0",
    );
    let natives = [(
        "gog:1207658930".to_owned(),
        PathBuf::from("/home/joueur/Games/Heroic/Stardew"),
    )];
    let running = processes(&proc, uid, &natives);
    assert_eq!(running.game, None);
    assert_eq!(running.preparing.as_deref(), Some("gog:1207658930"));
    home.file("proc/51/environ", gog);
    home.file(
        "proc/51/cmdline",
        "/home/joueur/Games/Heroic/Stardew/game/StardewValley\0",
    );
    assert_eq!(
        processes(&proc, uid, &natives).game.as_deref(),
        Some("gog:1207658930")
    );
    assert_eq!(
        processes(&proc, uid, &[]).game,
        None,
        "a Windows game is told by its program only"
    );
    assert!(
        !native_program(b"/home/x\0", Path::new("/")),
        "never the root"
    );
}

/// Lot G-15, called by G-14: `fix-games` runs before a Heroic game starts; its failure does not
/// stop the game.
#[test]
fn fix_games_runs_before_a_launch() {
    use std::os::unix::fs::PermissionsExt as _;
    let (home, places) = Home::new("fix-games");
    let mark = home.0.join("fixed");
    let helper = home.file(
        "bin/sherlockos-heroic",
        &format!("#!/bin/sh\necho \"$1\" > '{}'\nexit 3\n", mark.display()),
    );
    std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o755)).unwrap();
    let heroic = Heroic::find(&places).unwrap();
    let documents = home.0.join("Documents");
    assert!(
        heroic
            .before_launch(&Id::new(KEY, "legendary:Fortnite"), &documents)
            .is_ok(),
        "best effort"
    );
    assert_eq!(std::fs::read_to_string(&mark).unwrap(), "fix-games\n");
    std::fs::remove_file(&mark).unwrap();
    assert!(
        heroic
            .before_launch(&Id::new("steam", "70"), &documents)
            .is_ok()
    );
    assert!(!mark.exists(), "only for Heroic's games");
}

const MIB: u64 = 1024 * 1024;

/// Lot G-14e: a download's progress from what Legendary and gogdl print, as Heroic reads it.
#[test]
fn a_download_s_progress_from_legendary_s_and_gogdl_s_words() {
    let legendary = "[cli] INFO: Install size: 1234.56 MiB\n\
                     [cli] INFO: Download size: 1000.00 MiB\n\
                     [DLManager] INFO: = Progress: 10.00% (100/1000), Running for 00:00:05, ETA: 00:01:00\n\
                     [DLManager] INFO:  - Downloaded: 100.00 MiB, Written: 110.00 MiB\n\
                     [DLManager] INFO: = Progress: 25.00% (250/1000), Running for 00:00:10, ETA: 00:00:40\n\
                     [DLManager] INFO:  - Downloaded: 250.00 MiB, Written: 260.00 MiB\n";
    assert_eq!(parse_download(legendary), Some((250 * MIB, 1000 * MIB)));
    // gogdl says no size: the percentage and the bytes give it.
    let gogdl = "[PROGRESS] INFO: = Progress: 40.00 400/1000, Running for: 00:00:10, ETA: 00:00:15\n\
                 [PROGRESS] INFO: = Downloaded: 200.00 MiB, Written: 210.00 MiB\n";
    assert_eq!(parse_download(gogdl), Some((200 * MIB, 500 * MIB)));
    // The share alone.
    assert_eq!(parse_download("= Progress: 12.50 "), Some((1250, 10_000)));
    assert_eq!(
        parse_download("= Progress: 100.00% (1000/1000)"),
        None,
        "done"
    );
    assert_eq!(parse_download("[cli] INFO: Download size: 10 MiB"), None);
    assert_eq!(
        log_game("Fortnite_legendary").as_deref(),
        Some("legendary:Fortnite")
    );
    assert_eq!(log_game("my_game_gog").as_deref(), Some("gog:my_game"));
    assert_eq!(log_game("Fortnite_steam"), None);
}

/// Lot G-14e: Heroic's logs followed while they are written; a game downloaded for the first
/// time listed, not installed, named by Heroic's library; a log quiet for 30 s is not followed.
#[test]
fn heroic_s_downloads_from_its_logs() {
    let (home, places) = Home::new("downloads");
    home.heroic(".config/heroic");
    let logs = ".local/state/Heroic/logs/games";
    // GWENT is installed in the fixtures: an update. Hades is new.
    home.file(
        &format!("{logs}/1207658924_gog/update.log"),
        "[PROGRESS] INFO: = Progress: 50.00 5/10, ETA: 00:00:01\n= Downloaded: 50.00 MiB\n",
    );
    home.file(
        &format!("{logs}/Hades_legendary/install.log"),
        "Download size: 400.00 MiB\n= Progress: 25.00% (1/4)\n - Downloaded: 100.00 MiB\n",
    );
    let old = home.file(
        &format!("{logs}/Fortnite_legendary/install.log"),
        "Download size: 400.00 MiB\n= Progress: 25.00% (1/4)\n - Downloaded: 100.00 MiB\n",
    );
    let long_ago = SystemTime::now() - std::time::Duration::from_secs(120);
    std::fs::File::options()
        .write(true)
        .open(&old)
        .unwrap()
        .set_modified(long_ago)
        .unwrap();
    let heroic = Heroic::find(&places).unwrap();
    let hades = Id::new(KEY, "legendary:Hades");
    let gwent = Id::new(KEY, "gog:1207658924");
    assert_eq!(
        heroic.downloads(),
        [
            (
                gwent.clone(),
                Progress {
                    status: Status::Downloading,
                    done: 50 * MIB,
                    total: 100 * MIB
                }
            ),
            (
                hades.clone(),
                Progress {
                    status: Status::Downloading,
                    done: 100 * MIB,
                    total: 400 * MIB
                }
            ),
        ]
    );
    assert_eq!(heroic.progress(&hades).map(|p| p.done), Some(100 * MIB));
    let games = heroic.games();
    let new = games.iter().find(|g| g.id == hades).unwrap();
    assert_eq!((new.name.as_str(), new.installed), ("Hades", false));
    assert_eq!(
        games.iter().filter(|g| g.id == gwent).count(),
        1,
        "listed once"
    );
    assert!(games.iter().find(|g| g.id == gwent).unwrap().installed);
    // Done: the game leaves the downloads, and the list until Heroic writes it installed.
    let before = heroic.stamp();
    home.file(
        &format!("{logs}/Hades_legendary/install.log"),
        "= Progress: 100.00% (4/4)\n",
    );
    assert_eq!(heroic.progress(&hades), None);
    assert_ne!(heroic.stamp(), before);
    assert!(!heroic.games().iter().any(|g| g.id == hades));
}
