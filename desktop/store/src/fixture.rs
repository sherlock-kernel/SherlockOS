//! A system for the tests, in a temporary folder, never the machine's: Arch's `extra` and
//! Flathub's catalogs of `tests/fixtures`, Flathub's icons (made-up discs), GIMP and Thunderbird
//! installed by pacman, Spotify in the system's Flatpak installation, and a hicolor theme that
//! holds the icons of the two packages installed, as their packages would. `flatpak` and `curl`
//! are stood in for (lot ST-05), and `sherlockos-update module list` (ST-06b): `flatpak remote-info --show-metadata` answers the metadata of
//! `flathub/<id>` and fails for any other (Flathub out of reach), `remote-ls --updates` answers
//! `flathub-updates` or fails, `update --appstream` succeeds, each call written to `flatpak.log`; `curl` copies the picture of
//! `mirror/<name>` (`screenshots::file_name`) and fails for any other, each call written to
//! `curl.log`.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use app_catalog::Locations;
use icon_theme::Lookup;

use crate::system::Paths;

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
    pub paths: Paths,
}

/// The screenshots the mirror of the tests has: their address, and the colors of their halves.
pub const SHOTS: [(&str, [u8; 3], [u8; 3]); 4] = [
    (
        "https://dl.flathub.org/media/org/gimp/GIMP/0a1b/screenshots/image-1_1248x702.png",
        [0x3c, 0x3a, 0x36],
        [0x9c, 0x8b, 0x6e],
    ),
    (
        "https://dl.flathub.org/media/org/gimp/GIMP/0a1b/screenshots/image-2_1248x702.png",
        [0x2e, 0x40, 0x4f],
        [0xd9, 0xd4, 0xc7],
    ),
    (
        "https://dl.flathub.org/media/org/inkscape/Inkscape/5c6d/screenshots/image-1_1248x702.png",
        [0xf4, 0xf1, 0xea],
        [0x2b, 0x5d, 0x8c],
    ),
    (
        "https://dl.flathub.org/media/com/spotify/Client/9f8e/screenshots/image-1_1248x702.png",
        [0x12, 0x12, 0x12],
        [0x1e, 0xd7, 0x60],
    ),
];

/// The metadata Flathub answers for its applications of the tests.
const METADATA: [(&str, &str); 2] = [
    (
        "org.inkscape.Inkscape",
        "[Application]\nname=org.inkscape.Inkscape\n\n[Context]\nshared=ipc;\nsockets=x11;wayland;\n\
         devices=dri;\nfilesystems=host;xdg-config/inkscape;\n",
    ),
    (
        "com.discordapp.Discord",
        "[Application]\nname=com.discordapp.Discord\n\n[Context]\nshared=network;ipc;\n\
         sockets=x11;pulseaudio;\ndevices=all;\nfilesystems=xdg-download;xdg-pictures:ro;\n",
    ),
];

/// A program of the tests: a shell script.
fn script(path: &Path, body: &str) {
    use std::os::unix::fs::PermissionsExt;
    write(path, &format!("#!/bin/sh\n{body}"));
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// A picture `width` by `height`, its left half `left`, its right half `right`.
fn picture(path: &Path, width: u32, height: u32, left: [u8; 3], right: [u8; 3]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let picture = image::RgbImage::from_fn(width, height, |x, _| {
        image::Rgb(if x < width / 2 { left } else { right })
    });
    picture.save(path).unwrap();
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
    let lookup = icon_theme::session_lookup(
        &[root.join("usr/share")],
        None,
        &icon_theme::SessionThemes::default(),
    )
    .context("Applications");
    for (url, left, right) in SHOTS {
        let name = crate::screenshots::file_name(url).unwrap();
        picture(&dir.join("mirror").join(name), 1248, 702, left, right);
    }
    for (id, metadata) in METADATA {
        write(&dir.join("flathub").join(id), metadata);
    }
    let flatpak = dir.join("bin/flatpak");
    script(
        &flatpak,
        &format!(
            "echo \"$*\" >> \"{dir}/flatpak.log\"\n\
             if [ \"$1 $2\" = \"remote-ls --updates\" ]; then\n\
             cat \"{dir}/flathub-updates\" 2>/dev/null && exit 0\n\
             echo 'error: Unable to load summary from remote flathub' >&2; exit 1\nfi\n\
             [ \"$1 $2\" = \"update --appstream\" ] && exit 0\n\
             [ \"$1 $3\" = \"remote-info --show-metadata\" ] || exit 2\n\
             id=$(echo \"$5\" | cut -d/ -f2)\n\
             cat \"{dir}/flathub/$id\" 2>/dev/null && exit 0\n\
             echo 'error: Unable to load summary from remote flathub' >&2\nexit 1\n",
            dir = dir.display()
        ),
    );
    let curl = dir.join("bin/curl");
    script(
        &curl,
        &format!(
            "echo \"$*\" >> \"{dir}/curl.log\"\n\
             while [ $# -gt 1 ]; do\n  [ \"$1\" = --output ] && out=$2\n  shift\ndone\n\
             name=$(echo \"$1\" | sed 's|^https://dl.flathub.org/media/||; s|/|_|g')\n\
             cp \"{dir}/mirror/$name\" \"$out\" 2>/dev/null || exit 22\n",
            dir = dir.display()
        ),
    );
    let paths = Paths::under(&dir, &flatpak, &curl);
    // What « Découvrir » puts forward (an id the catalog lacks among them), and the modules as
    // `sherlockos-update module list` says them (lot ST-06b).
    std::fs::write(
        &paths.featured,
        "# Put forward\norg.gimp.GIMP\norg.example.Missing\ncom.spotify.Client\norg.mozilla.Thunderbird\n",
    )
    .unwrap();
    script(
        Path::new(&paths.update),
        "[ \"$1 $2\" = \"module list\" ] || exit 2\n\
         printf 'office installed\\noffice-wps absent option-of=office\\ngaming absent\\n\
         development absent\\ncreation absent\\n'\n",
    );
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
        paths,
    }
}
