//! The desktop's icons, `<config dir>/desktop.conf` (lot DK-04, `docs/desktop.md`): whether the
//! files of the desktop folder show on the wallpaper, their size and their labels', their order,
//! the grid, and the places shown beside them (the home folder, the trash, the disks, the
//! servers). `desktop-icons` reads it at start and follows it live; Control Room's « Bureau »
//! page writes it, and so does the desktop itself when « Ranger par » is chosen in its menu, an
//! icon is moved by hand or Ctrl + the wheel resizes the icons.
//!
//! ```text
//! # The files of the desktop folder on the wallpaper (on by default).
//! icons = on
//! # The side of the icons, from 32 to 128, and the size of their names, from 10 to 16.
//! icon-size = 64
//! label-size = 12
//! # « Ranger par »: none (each icon where it was put), name, kind, date or size.
//! arrange = none
//! # Icons snap to the cells of the grid; off, they stay where they are dropped.
//! snap = on
//! # Photos, PDFs and videos show their content; hidden files (.name) are left out.
//! previews = on
//! hidden = off
//! # Beside the files: the home folder, the trash, external disks, connected servers.
//! home = on
//! trash = on
//! disks = on
//! servers = on
//! ```

use std::{
    ffi::OsString,
    io,
    path::{Path, PathBuf},
};

/// Name of the settings file, in the desktop's configuration folder.
pub const FILE: &str = "desktop.conf";

/// The icons' side: the Finder's default, and the range Control Room offers.
pub const ICON_SIZE_DEFAULT: u16 = 64;
pub const ICON_SIZE_MIN: u16 = 32;
pub const ICON_SIZE_MAX: u16 = 128;
/// The icons' side moves by this many points, as the Finder's slider.
pub const ICON_SIZE_STEP: u16 = 4;
/// The labels' text size.
pub const LABEL_SIZE_DEFAULT: u16 = 12;
pub const LABEL_SIZE_MIN: u16 = 10;
pub const LABEL_SIZE_MAX: u16 = 16;

/// What can go wrong when reading the settings.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot read {path}: {source}")]
    Read { path: PathBuf, source: io::Error },
    #[error("line {line}: {reason}")]
    Line { line: usize, reason: String },
}

/// An order of « Ranger par ».
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Arrange {
    Name,
    Kind,
    /// The last changed first.
    Date,
    /// The largest first.
    Size,
}

impl Arrange {
    pub const ALL: [Self; 4] = [Self::Name, Self::Kind, Self::Date, Self::Size];

    /// Its word in the file.
    pub fn word(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Kind => "kind",
            Self::Date => "date",
            Self::Size => "size",
        }
    }

    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.word() == word.trim())
    }
}

/// The corner of the screen that shows the desktop when the pointer reaches it (lot DK-06), as
/// macOS's « Coins actifs » and the sliver at the end of Windows' taskbar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum HotCorner {
    None,
    TopLeft,
    TopRight,
    BottomLeft,
    /// Where Windows puts « Afficher le bureau », away from the bar and the dock's middle.
    #[default]
    BottomRight,
}

impl HotCorner {
    pub const ALL: [Self; 5] = [
        Self::None,
        Self::TopLeft,
        Self::TopRight,
        Self::BottomLeft,
        Self::BottomRight,
    ];

    /// The word of the file.
    pub fn word(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::TopLeft => "top-left",
            Self::TopRight => "top-right",
            Self::BottomLeft => "bottom-left",
            Self::BottomRight => "bottom-right",
        }
    }

    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.word() == word.trim())
    }
}

/// The desktop's icons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Config {
    /// The files of the desktop folder show on the wallpaper.
    pub icons: bool,
    /// The icons' side and their names' text size, in points.
    pub icon_size: u16,
    pub label_size: u16,
    /// The order of « Ranger par », kept until an icon is moved by hand; none keeps each icon
    /// where it was put.
    pub arrange: Option<Arrange>,
    /// The icons snap to the cells of the grid; off, each stays where it is dropped.
    pub snap: bool,
    /// Photos, PDFs and videos show their content instead of their type's icon.
    pub previews: bool,
    /// Files whose name starts with a dot show.
    pub hidden: bool,
    /// The places beside the files: the home folder, the trash, the external disks mounted,
    /// the servers connected.
    pub home: bool,
    pub trash: bool,
    pub disks: bool,
    pub servers: bool,
    /// What AirDrop receives and what the browser downloads lands on the desktop instead of in
    /// « Téléchargements » (lot DK-05): the owner's choice, off by default as on macOS.
    pub airdrop_on_desktop: bool,
    pub downloads_on_desktop: bool,
    /// Items that arrive on the desktop are marked until looked at (lot DK-05).
    pub mark_new: bool,
    /// The corner that shows the desktop (lot DK-06).
    pub corner: HotCorner,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            icons: true,
            icon_size: ICON_SIZE_DEFAULT,
            label_size: LABEL_SIZE_DEFAULT,
            arrange: None,
            snap: true,
            previews: true,
            hidden: false,
            home: true,
            trash: true,
            disks: true,
            servers: true,
            airdrop_on_desktop: false,
            downloads_on_desktop: false,
            mark_new: true,
            corner: HotCorner::BottomRight,
        }
    }
}

fn switch(value: &str) -> Result<bool, String> {
    match value {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(format!("expected on or off, not {value:?}")),
    }
}

fn word(on: bool) -> String {
    String::from(if on { "on" } else { "off" })
}

/// A size between `min` and `max`.
fn size(value: &str, min: u16, max: u16) -> Result<u16, String> {
    match value.parse::<u16>() {
        Ok(v) if (min..=max).contains(&v) => Ok(v),
        _ => Err(format!(
            "expected a size from {min} to {max}, not {value:?}"
        )),
    }
}

/// `side` brought to the range of the icons and onto their steps.
pub fn icon_size(side: f32) -> u16 {
    let step = f32::from(ICON_SIZE_STEP);
    let snapped = (side / step).round() * step;
    snapped.clamp(f32::from(ICON_SIZE_MIN), f32::from(ICON_SIZE_MAX)) as u16
}

/// `size` brought to the range of the labels.
pub fn label_size(size: f32) -> u16 {
    size.round()
        .clamp(f32::from(LABEL_SIZE_MIN), f32::from(LABEL_SIZE_MAX)) as u16
}

impl Config {
    /// Reads what can be read: each line that cannot is left at its default and listed.
    pub fn parse_lenient(text: &str) -> (Self, Vec<Error>) {
        let mut config = Self::default();
        let mut problems = Vec::new();
        for (line, pair) in crate::conf::pairs(text) {
            let taken = pair.and_then(|(key, value)| match key {
                "icons" => switch(value).map(|on| config.icons = on),
                "icon-size" => size(value, ICON_SIZE_MIN, ICON_SIZE_MAX)
                    .map(|v| config.icon_size = icon_size(f32::from(v))),
                "label-size" => {
                    size(value, LABEL_SIZE_MIN, LABEL_SIZE_MAX).map(|v| config.label_size = v)
                }
                "arrange" if value == "none" => {
                    config.arrange = None;
                    Ok(())
                }
                "arrange" => Arrange::parse(value)
                    .map(|a| config.arrange = Some(a))
                    .ok_or_else(|| {
                        format!("expected none, name, kind, date or size, not {value:?}")
                    }),
                "snap" => switch(value).map(|on| config.snap = on),
                "previews" => switch(value).map(|on| config.previews = on),
                "hidden" => switch(value).map(|on| config.hidden = on),
                "home" => switch(value).map(|on| config.home = on),
                "trash" => switch(value).map(|on| config.trash = on),
                "disks" => switch(value).map(|on| config.disks = on),
                "servers" => switch(value).map(|on| config.servers = on),
                "airdrop-on-desktop" => switch(value).map(|on| config.airdrop_on_desktop = on),
                "downloads-on-desktop" => switch(value).map(|on| config.downloads_on_desktop = on),
                "mark-new" => switch(value).map(|on| config.mark_new = on),
                "hot-corner" => HotCorner::parse(value)
                    .map(|c| config.corner = c)
                    .ok_or_else(|| {
                        format!(
                            "expected none, top-left, top-right, bottom-left or bottom-right, not {value:?}"
                        )
                    }),
                key => Err(format!("unknown key {key:?}")),
            });
            if let Err(reason) = taken {
                problems.push(Error::Line { line, reason });
            }
        }
        (config, problems)
    }

    /// Reads the settings file: the default without one, a wrong line at its default.
    pub fn read(path: &Path) -> Result<Self, Error> {
        match mime_apps::read_bounded(path, mime_apps::MAX_SETTINGS_SIZE) {
            Ok(text) => Ok(Self::parse_lenient(&text).0),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(source) => Err(Error::Read {
                path: path.into(),
                source,
            }),
        }
    }

    fn values(&self) -> [(&'static str, String); 15] {
        [
            ("icons", word(self.icons)),
            ("icon-size", self.icon_size.to_string()),
            ("label-size", self.label_size.to_string()),
            (
                "arrange",
                self.arrange.map_or("none", Arrange::word).to_owned(),
            ),
            ("snap", word(self.snap)),
            ("previews", word(self.previews)),
            ("hidden", word(self.hidden)),
            ("home", word(self.home)),
            ("trash", word(self.trash)),
            ("disks", word(self.disks)),
            ("servers", word(self.servers)),
            ("airdrop-on-desktop", word(self.airdrop_on_desktop)),
            ("downloads-on-desktop", word(self.downloads_on_desktop)),
            ("mark-new", word(self.mark_new)),
            ("hot-corner", self.corner.word().to_owned()),
        ]
    }

    /// `text`, the file as it is, with what changed set again; everything else stays.
    pub fn write_into(&self, text: &str) -> String {
        let (read, _) = Self::parse_lenient(text);
        crate::conf::update(text, &self.values(), &read.values())
    }

    /// Changes the file at `path` as `change` says, from what it holds now (Control Room or
    /// the user may have changed it since it was read): only the keys that change are written,
    /// atomically. A file that cannot be read is not written.
    pub fn update(path: &Path, change: impl FnOnce(&mut Self)) -> io::Result<Self> {
        let text = match mime_apps::read_bounded(path, mime_apps::MAX_SETTINGS_SIZE) {
            Ok(text) => text,
            Err(err) if err.kind() == io::ErrorKind::NotFound => String::new(),
            Err(err) => return Err(err),
        };
        let mut config = Self::parse_lenient(&text).0;
        change(&mut config);
        let written = config.write_into(&text);
        if written != text {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            mime_apps::write_atomically(path, &written)?;
        }
        Ok(config)
    }
}

/// `<config dir>/desktop.conf`.
pub fn config_file(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    crate::config_dir(var).map(|dir| dir.join(FILE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_shows_by_default_and_reads_back() {
        let config = Config::default();
        assert!(config.icons && config.snap && config.previews);
        assert!(config.home && config.trash && config.disks && config.servers);
        assert!(!config.hidden);
        assert_eq!(config.arrange, None);
        // What arrives lands in « Téléchargements » unless the owner chooses the desktop.
        assert!(!config.airdrop_on_desktop && !config.downloads_on_desktop && config.mark_new);
        assert_eq!(config.corner, HotCorner::BottomRight);
        assert_eq!(Config::parse_lenient("# nothing\n").0, config);
        let mine = Config {
            icons: false,
            icon_size: 96,
            label_size: 14,
            arrange: Some(Arrange::Date),
            snap: false,
            previews: false,
            hidden: true,
            home: false,
            trash: false,
            disks: false,
            servers: false,
            airdrop_on_desktop: true,
            downloads_on_desktop: true,
            mark_new: false,
            corner: HotCorner::TopLeft,
        };
        let written = mine.write_into("# mine\nicons = on\n");
        assert!(written.starts_with("# mine\nicons = off\n"), "{written}");
        let (read, problems) = Config::parse_lenient(&written);
        assert_eq!(read, mine);
        assert!(problems.is_empty());
        // Only what changed is written.
        let one = Config {
            hidden: true,
            ..Config::default()
        };
        assert_eq!(one.write_into(""), "hidden = on\n");
    }

    #[test]
    fn wrong_values_keep_their_default() {
        let (config, problems) = Config::parse_lenient(
            "icon-size = 400\nlabel-size = 9\narrange = colour\nsnap = maybe\nzoom = 2\nicon-size = 70\n",
        );
        assert_eq!(problems.len(), 5);
        assert_eq!(config.icon_size, 72, "onto the steps of the slider");
        assert_eq!(config.label_size, LABEL_SIZE_DEFAULT);
        assert_eq!(config.arrange, None);
        assert!(config.snap);
        for arrange in Arrange::ALL {
            assert_eq!(Arrange::parse(arrange.word()), Some(arrange));
        }
        assert_eq!(icon_size(500.0), ICON_SIZE_MAX);
        assert_eq!(icon_size(33.0), ICON_SIZE_MIN);
        assert_eq!(label_size(13.4), 13);
    }

    #[test]
    fn an_update_keeps_the_rest_of_the_file() {
        let dir =
            std::env::temp_dir().join(format!("desktop-config-desktop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let var = |key: &str| (key == "XDG_CONFIG_HOME").then(|| dir.clone().into_os_string());
        let path = config_file(var).expect("a path");
        assert_eq!(Config::read(&path).unwrap(), Config::default());
        let config = Config::update(&path, |c| c.arrange = Some(Arrange::Name)).unwrap();
        assert_eq!(config.arrange, Some(Arrange::Name));
        std::fs::write(&path, "# mine\narrange = name\nfuture = 1\n").unwrap();
        Config::update(&path, |c| c.icon_size = 80).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "# mine\narrange = name\nfuture = 1\nicon-size = 80\n"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
