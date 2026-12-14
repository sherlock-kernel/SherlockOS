//! A system for the tests, in a temporary folder, never the machine's: Arch's `extra` and
//! Flathub's catalogs of `tests/fixtures`, Flathub's icons (made-up discs), GIMP and Thunderbird
//! installed by pacman, Spotify in the system's Flatpak installation, and a hicolor theme that
//! holds the icons of the two packages installed, as their packages would.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use app_catalog::Locations;
use icon_theme::Lookup;

/// The Flathub applications of the fixture, and the color of their disc.
const FLATHUB_ICONS: [(&str, [u8; 3]); 9] = [
    ("org.gimp.GIMP", [0x6b, 0x5f, 0x4f]),
    ("com.spotify.Client", [0x1e, 0xd7, 0x60]),
    ("com.discordapp.Discord", [0x58, 0x65, 0xf2]),
    ("md.obsidian.Obsidian", [0x7c, 0x3a, 0xed]),
    ("com.heroicgameslauncher.hgl", [0x18, 0x9c, 0xd6]),
    ("us.zoom.Zoom", [0x2d, 0x8c, 0xff]),
    ("org.signal.Signal", [0x3a, 0x76, 0xf0]),
    ("org.blender.Blender", [0xf5, 0x79, 0x2a]),
    ("org.onlyoffice.desktopeditors", [0xe2, 0x5b, 0x3b]),
];

/// The stock icons the theme holds: those of the packages installed.
const THEME_ICONS: [(&str, [u8; 3]); 2] = [
    ("gimp", [0x8a, 0x7b, 0x62]),
    ("org.mozilla.Thunderbird", [0x2b, 0x6c, 0xd4]),
];

pub struct System {
    pub dir: PathBuf,
    pub locations: Locations,
    pub lookup: Lookup,
}

impl Drop for System {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A disc of `color` on a transparent square `side` pixels wide.
fn disc(path: &Path, side: u32, color: [u8; 3]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let r = side as f32 / 2.0;
    let picture = image::RgbaImage::from_fn(side, side, |x, y| {
        let (dx, dy) = (x as f32 + 0.5 - r, y as f32 + 0.5 - r);
        let alpha = ((r - (dx * dx + dy * dy).sqrt()) * 255.0).clamp(0.0, 255.0) as u8;
        image::Rgba([color[0], color[1], color[2], alpha])
    });
    picture.save(path).unwrap();
}

/// The system of the tests, in a folder of its own for `name`.
pub fn system(name: &str) -> System {
    static MADE: AtomicUsize = AtomicUsize::new(0);
    let n = MADE.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("store-{}-{name}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let root = dir.join("root");
    // Plain XML under the names of the compressed files: the catalog reads both.
    let xml = root.join("usr/share/swcatalog/xml/extra.xml.gz");
    std::fs::create_dir_all(xml.parent().unwrap()).unwrap();
    std::fs::copy(fixture("extra.xml"), &xml).unwrap();
    let active = root.join("var/lib/flatpak/appstream/flathub/x86_64/active");
    std::fs::create_dir_all(&active).unwrap();
    std::fs::copy(fixture("flathub.xml"), active.join("appstream.xml.gz")).unwrap();
    for (id, color) in FLATHUB_ICONS {
        disc(&active.join(format!("icons/64x64/{id}.png")), 64, color);
        disc(&active.join(format!("icons/128x128/{id}.png")), 128, color);
    }
    let local = root.join("var/lib/pacman/local");
    write(&local.join("ALPM_DB_VERSION"), "9\n");
    for (package, version) in [("gimp", "3.0.6-1"), ("thunderbird", "145.0-1")] {
        write(
            &local.join(format!("{package}-{version}/desc")),
            &format!("%NAME%\n{package}\n\n%VERSION%\n{version}\n"),
        );
    }
    std::fs::create_dir_all(
        root.join("var/lib/flatpak/app/com.spotify.Client/x86_64/stable/active"),
    )
    .unwrap();
    let hicolor = root.join("usr/share/icons/hicolor");
    write(
        &hicolor.join("index.theme"),
        "[Icon Theme]\nName=Hicolor\nDirectories=64x64/apps\n\n[64x64/apps]\nSize=64\n\
         Context=Applications\nType=Threshold\n",
    );
    for (name, color) in THEME_ICONS {
        disc(&hicolor.join(format!("64x64/apps/{name}.png")), 64, color);
    }
    let lookup =
        icon_theme::session_lookup(&[root.join("usr/share")], None, None).context("Applications");
    let locations = Locations {
        root,
        home: Some(dir.join("home")),
        arch: "x86_64".to_owned(),
        cache: None,
    };
    System {
        dir,
        locations,
        lookup,
    }
}
