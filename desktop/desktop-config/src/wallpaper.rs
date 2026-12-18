//! The wallpaper setting, `<config dir>/wallpaper.conf`, and the geometry that applies it to a
//! screen: which variant to load, which part of it to draw, and where.
//!
//! ```text
//! # A wallpaper of the collection, by id: first-clue by default.
//! wallpaper = first-clue
//! # true (default): in the other theme, its pendant if it has one.
//! follow-theme = true
//! # Or an image of your own (PNG or JPEG), or a folder of variants named
//! # <width>x<height>.png: it comes before `wallpaper`.
//! path = /home/me/Images/wall.png
//! # cover (default), contain or center.
//! mode = cover
//! # The images of the user's offered in Control Room's picker (lot PZ-03), most recent first.
//! own = /home/me/Images/wall.png;/home/me/Images/sea.jpg
//! # The picture of `path` in the light theme, when it follows the theme (lot PZ-04).
//! path-light = /home/me/Images/day.png
//! # A slideshow (lot PZ-04): empty (default) for none, `collection`, or a folder of pictures.
//! slideshow = /home/me/Images/Walls
//! # Minutes between two pictures (30 by default), or `login`: a new one at each session.
//! interval = 30
//! # true: in a shuffled order; false (default): in the order of their names.
//! shuffle = false
//! # A video of the user's, played in a loop without sound over `path`, its still frame (lot
//! # PZ-13): it comes before the slideshow.
//! video = /home/me/.cache/sherlockos/wallpaper-videos/waves.webm
//! # On battery (lot PZ-14): pause (default), play, or a percentage below which it pauses.
//! video-on-battery = pause
//! # Frames per second at most: native (default, the video's own), or a number such as 30.
//! video-fps = native
//! # The videos of the user's offered in Control Room's picker (lot PZ-15), most recent first.
//! videos = /home/me/Videos/waves.mp4;/home/me/.cache/sherlockos/wallpaper-videos/rain.webm
//! ```

use sherlock_ui::wallpapers::{self, ThemeVariant};
use std::{
    ffi::OsString,
    fmt, fs, io,
    path::{Path, PathBuf},
    str::FromStr,
};

/// Name of the settings file, in the desktop's configuration folder.
pub const FILE: &str = "wallpaper.conf";

/// Folder of the installed wallpapers, in each data folder of the desktop: one folder of
/// variants per wallpaper, named by its id.
pub const DATA_SUBDIR: &str = "wallpapers";

/// What can go wrong when reading the settings.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot read {path}: {source}")]
    Read { path: PathBuf, source: io::Error },
    #[error("line {line}: {reason}")]
    Line { line: usize, reason: String },
}

/// How the image fills a screen. Its aspect ratio is always kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// Fills the screen, centered: what overflows is cut.
    #[default]
    Cover,
    /// Whole image, centered: the desktop color fills the bands around it.
    Contain,
    /// One image pixel per screen pixel, centered: cut if larger, bands if smaller.
    Center,
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cover => "cover",
            Self::Contain => "contain",
            Self::Center => "center",
        }
    }
}

impl FromStr for Mode {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        [Self::Cover, Self::Contain, Self::Center]
            .into_iter()
            .find(|mode| mode.as_str() == s)
            .ok_or_else(|| format!("unknown mode {s:?}, expected cover, contain or center"))
    }
}

impl fmt::Display for Mode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The wallpaper setting. By default, the default pair of the collection, following the theme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// An image or a folder of variants of the user's: comes before `wallpaper`.
    pub path: Option<PathBuf>,
    /// Id of a wallpaper of the collection; `wallpapers::DEFAULT` without one.
    pub wallpaper: Option<String>,
    /// The wallpaper changes with the theme, to its pendant when it has one.
    pub follow_theme: bool,
    pub mode: Mode,
    /// The images of the user's offered in Control Room's picker (lot PZ-03), most recent
    /// first, `MAX_OWN` at most. Only Control Room reads it: what shows is `path`.
    pub own: Vec<PathBuf>,
    /// The picture of `path` in the light theme, when `follow_theme` (lot PZ-04): an own pair
    /// of day and night.
    pub path_light: Option<PathBuf>,
    /// The pictures that follow one another, if any (lot PZ-04): they come before the rest.
    pub slideshow: Slideshow,
    pub interval: Interval,
    pub shuffle: bool,
    /// A video played in a loop, without sound, over `path`, its still frame (lot PZ-13): the
    /// compositor shows the still first, then the video once its first frame is there. Every
    /// other reader (the lock screen, the backdrops, the accent) takes the still.
    pub video: Option<PathBuf>,
    /// What the video does on battery (lot PZ-14).
    pub on_battery: OnBattery,
    /// Frames per second the video shows at most, `None` for its own (lot PZ-14).
    pub video_fps: Option<u32>,
    /// The videos of the user's offered in Control Room's picker (lot PZ-15), most recent
    /// first, `MAX_OWN` at most.
    pub videos: Vec<PathBuf>,
}

/// What a video wallpaper does while the machine runs on its battery (lot PZ-14).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OnBattery {
    /// Paused as soon as the machine is unplugged, as Wallpaper Engine does by default.
    #[default]
    Pause,
    /// Paused once the charge is below this percentage.
    Below(u8),
    /// Plays on.
    Play,
}

impl OnBattery {
    /// What Control Room offers: paused, below 50 % or 20 %, or always playing.
    pub const OFFERED: [Self; 4] = [Self::Pause, Self::Below(50), Self::Below(20), Self::Play];

    /// Whether the video waits, on battery at `percent`; plugged in (`None`), it never does.
    pub fn pauses(self, battery: Option<u8>) -> bool {
        match (self, battery) {
            (_, None) | (Self::Play, _) => false,
            (Self::Pause, Some(_)) => true,
            (Self::Below(limit), Some(percent)) => percent < limit,
        }
    }
}

impl fmt::Display for OnBattery {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pause => f.write_str("pause"),
            Self::Play => f.write_str("play"),
            Self::Below(percent) => write!(f, "{percent}"),
        }
    }
}

impl FromStr for OnBattery {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        match s {
            "pause" => Ok(Self::Pause),
            "play" => Ok(Self::Play),
            _ => match s.parse::<u8>() {
                Ok(p) if (1..=99).contains(&p) => Ok(Self::Below(p)),
                _ => Err(format!("expected pause, play or 1 to 99, not {s:?}")),
            },
        }
    }
}

/// The frame rates Control Room offers for a video, `None` for the video's own (lot PZ-14).
pub const FPS_OFFERED: [Option<u32>; 3] = [None, Some(30), Some(15)];

/// Where the pictures of a slideshow come from (lot PZ-04).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Slideshow {
    /// No slideshow: one wallpaper.
    #[default]
    Off,
    /// The wallpapers of the collection made for the theme of the moment (all of them when
    /// the wallpaper does not follow the theme).
    Collection,
    /// The PNG and JPEG pictures of a folder of the user's, by name.
    Folder(PathBuf),
}

/// How often a slideshow changes picture (lot PZ-04).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interval {
    /// Every so many minutes, at least one.
    Minutes(u32),
    /// At each start of a session.
    Login,
}

impl Default for Interval {
    fn default() -> Self {
        Self::Minutes(30)
    }
}

impl Interval {
    /// What Control Room offers: 5 minutes to a day, then at each session.
    pub const OFFERED: [Self; 7] = [
        Self::Minutes(5),
        Self::Minutes(15),
        Self::Minutes(30),
        Self::Minutes(60),
        Self::Minutes(180),
        Self::Minutes(1440),
        Self::Login,
    ];
}

impl fmt::Display for Interval {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Minutes(m) => write!(f, "{m}"),
            Self::Login => f.write_str("login"),
        }
    }
}

impl FromStr for Interval {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        if s == "login" {
            return Ok(Self::Login);
        }
        match s.parse::<u32>() {
            Ok(m) if m > 0 => Ok(Self::Minutes(m)),
            _ => Err(format!("expected minutes above 0 or login, not {s:?}")),
        }
    }
}

/// The pictures a folder slideshow takes, by their extension.
const PICTURES: [&str; 3] = ["png", "jpg", "jpeg"];

/// Most pictures of a folder a slideshow looks at: a folder of a photo library is cut there.
pub const MAX_SLIDES: usize = 1000;

/// The PNG and JPEG pictures of `dir`, sorted by name, `MAX_SLIDES` at most; hidden files left
/// out. An unreadable folder has none.
pub fn pictures(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or(".");
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
            !name.starts_with('.')
                && PICTURES.iter().any(|x| x.eq_ignore_ascii_case(ext))
                && p.is_file()
        })
        .take(MAX_SLIDES * 4)
        .collect();
    found.sort();
    found.truncate(MAX_SLIDES);
    found
}

/// The place in a slideshow of `count` pictures at `slot` (the number of intervals since the
/// epoch, or of sessions): in order, or shuffled anew at each round, every picture once a
/// round, the first of a round never the last of the one before.
pub fn slide(count: usize, slot: u64, shuffle: bool) -> usize {
    if count == 0 {
        return 0;
    }
    let n = count as u64;
    let (round, at) = (slot / n, (slot % n) as usize);
    // Two pictures cannot be shuffled without one coming twice in a row: they alternate.
    if !shuffle || count <= 2 {
        return at;
    }
    let order = |round: u64| {
        let mut order: Vec<usize> = (0..count).collect();
        let mut seed = round ^ 0x5EED_5EED;
        for i in (1..count).rev() {
            seed = splitmix(seed);
            order.swap(i, (seed % (i as u64 + 1)) as usize);
        }
        order
    };
    let mut this = order(round);
    // The last of a round is never moved: the next round knows it.
    if round > 0 && this[0] == order(round - 1)[count - 1] {
        this.swap(0, 1);
    }
    this[at]
}

/// SplitMix64: a well-mixed number from another, the same on every machine.
fn splitmix(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The file that counts the sessions, for the slideshows that change at each one:
/// `$XDG_STATE_HOME/sherlockos/wallpaper-sessions` (`~/.local/state/…`).
pub fn sessions_file(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let absolute = |key: &str| var(key).map(PathBuf::from).filter(|p| p.is_absolute());
    let state =
        absolute("XDG_STATE_HOME").or_else(|| absolute("HOME").map(|h| h.join(".local/state")));
    state.map(|dir| dir.join("sherlockos/wallpaper-sessions"))
}

/// The number of sessions counted in `file`, 0 without one.
pub fn sessions(file: &Path) -> u64 {
    fs::read_to_string(file)
        .ok()
        .and_then(|t| t.trim().parse().ok())
        .unwrap_or(0)
}

/// Counts one more session in `file` (the compositor, at its start) and returns the number.
pub fn count_session(file: &Path) -> io::Result<u64> {
    let next = sessions(file).wrapping_add(1);
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    mime_apps::write_bytes_atomically(file, format!("{next}\n").as_bytes(), Some(0o644))?;
    Ok(next)
}

/// Seconds since 1970 now.
pub fn epoch_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// The images of the user's the picker keeps.
pub const MAX_OWN: usize = 12;

/// Separates the images of `own`: a path holding it cannot be kept in the list.
pub const OWN_SEPARATOR: char = ';';

impl Default for Config {
    fn default() -> Self {
        Self {
            path: None,
            wallpaper: None,
            follow_theme: true,
            mode: Mode::default(),
            own: Vec::new(),
            path_light: None,
            slideshow: Slideshow::Off,
            interval: Interval::default(),
            shuffle: false,
            video: None,
            on_battery: OnBattery::default(),
            video_fps: None,
            videos: Vec::new(),
        }
    }
}

/// What a setting shows in a theme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    /// The user's image or folder of variants.
    Path(PathBuf),
    /// A wallpaper installed in the data folders, by id (see `find`).
    Installed(String),
}

impl Config {
    /// What to show in the theme `variant`: the user's path, or else the chosen wallpaper (the
    /// default one without a choice), replaced by its pendant in that theme when it follows
    /// the theme and has one.
    pub fn choice(&self, variant: ThemeVariant) -> Choice {
        if let Some(path) = &self.path {
            // An own pair of day and night (lot PZ-04).
            if let (true, ThemeVariant::Light, Some(light)) =
                (self.follow_theme, variant, &self.path_light)
            {
                return Choice::Path(light.clone());
            }
            return Choice::Path(path.clone());
        }
        let id = self.wallpaper.as_deref().unwrap_or(wallpapers::DEFAULT);
        let id = if self.follow_theme {
            wallpapers::for_theme(id, variant)
        } else {
            id
        };
        Choice::Installed(id.to_owned())
    }

    /// The slot of the slideshow at `epoch` (seconds since 1970) in the `sessions`-th session:
    /// the number of intervals since the epoch, or of sessions.
    pub fn slot(&self, epoch: i64, sessions: u64) -> u64 {
        match self.interval {
            Interval::Minutes(m) => epoch.max(0) as u64 / (u64::from(m.max(1)) * 60),
            Interval::Login => sessions,
        }
    }

    /// The pictures of the slideshow in the theme `variant`, none when it is off: the
    /// collection's ids installed in `dirs`, or the pictures of the folder.
    pub fn slides(&self, variant: ThemeVariant, dirs: &[PathBuf]) -> Vec<Choice> {
        match &self.slideshow {
            Slideshow::Off => Vec::new(),
            Slideshow::Collection => wallpapers::ALL
                .iter()
                .filter(|w| !self.follow_theme || w.variant == variant)
                .filter(|w| dirs.is_empty() || find(w.id, dirs).is_some())
                .map(|w| Choice::Installed(w.id.to_owned()))
                .collect(),
            Slideshow::Folder(dir) => pictures(dir).into_iter().map(Choice::Path).collect(),
        }
    }

    /// What shows in the theme `variant` at the `slot` of the slideshow (`slot`): its picture
    /// of the moment, or `choice` without a slideshow or when it has no picture. With a video
    /// (lot PZ-13), its still: the video comes before the slideshow.
    pub fn shown(&self, variant: ThemeVariant, dirs: &[PathBuf], slot: u64) -> Choice {
        if self.video.is_some() {
            return self.choice(variant);
        }
        let mut slides = self.slides(variant, dirs);
        if slides.is_empty() {
            return self.choice(variant);
        }
        let at = slide(slides.len(), slot, self.shuffle);
        slides.swap_remove(at)
    }

    /// `shown` now, the session counted by the compositor read from `var`'s state folder: what
    /// the lock screen and the backdrops show.
    pub fn shown_now(
        &self,
        variant: ThemeVariant,
        var: impl Fn(&str) -> Option<OsString>,
    ) -> Choice {
        if self.slideshow == Slideshow::Off {
            return self.choice(variant);
        }
        let sessions = sessions_file(&var).map_or(0, |f| sessions(&f));
        let slot = self.slot(epoch_now(), sessions);
        self.shown(variant, &dirs(&var), slot)
    }

    /// Reads `key = value` lines; `#` starts a comment line. Unknown keys and values are
    /// refused, so that a typo does not go unnoticed: the error of the first one is returned.
    pub fn parse(text: &str) -> Result<Self, Error> {
        let (config, mut problems) = Self::parse_lenient(text);
        match problems.is_empty() {
            true => Ok(config),
            false => Err(problems.remove(0)),
        }
    }

    /// Reads what can be read: each line that cannot is left at its default and listed.
    pub fn parse_lenient(text: &str) -> (Self, Vec<Error>) {
        let mut config = Self::default();
        let mut problems = Vec::new();
        for (line, pair) in crate::conf::pairs(text) {
            if let Err(reason) = pair.and_then(|(key, value)| config.take(key, value)) {
                problems.push(Error::Line { line, reason });
            }
        }
        (config, problems)
    }

    fn take(&mut self, key: &str, value: &str) -> Result<(), String> {
        match key {
            "path" if value.is_empty() => self.path = None,
            "path" => self.path = Some(value.into()),
            "wallpaper" if value.is_empty() => self.wallpaper = None,
            "wallpaper" => self.wallpaper = Some(value.into()),
            "follow-theme" => {
                self.follow_theme = value
                    .parse()
                    .map_err(|_| format!("expected true or false, not {value:?}"))?;
            }
            "mode" => self.mode = value.parse()?,
            "videos" => {
                self.videos = value
                    .split(OWN_SEPARATOR)
                    .filter(|p| p.starts_with('/'))
                    .map(PathBuf::from)
                    .take(MAX_OWN)
                    .collect();
            }
            "own" => {
                self.own = value
                    .split(OWN_SEPARATOR)
                    .filter(|p| p.starts_with('/'))
                    .map(PathBuf::from)
                    .take(MAX_OWN)
                    .collect();
            }
            "path-light" if value.is_empty() => self.path_light = None,
            "path-light" => self.path_light = Some(value.into()),
            "slideshow" => {
                self.slideshow = match value {
                    "" => Slideshow::Off,
                    "collection" => Slideshow::Collection,
                    dir if dir.starts_with('/') => Slideshow::Folder(dir.into()),
                    other => {
                        return Err(format!(
                            "expected collection or a folder from /, not {other:?}"
                        ));
                    }
                };
            }
            "interval" => self.interval = value.parse()?,
            "shuffle" => {
                self.shuffle = value
                    .parse()
                    .map_err(|_| format!("expected true or false, not {value:?}"))?;
            }
            "video" if value.is_empty() => self.video = None,
            "video" if value.starts_with('/') => self.video = Some(value.into()),
            "video" => return Err(format!("expected a video from /, not {value:?}")),
            "video-on-battery" => self.on_battery = value.parse()?,
            "video-fps" if value == "native" => self.video_fps = None,
            "video-fps" => match value.parse::<u32>() {
                Ok(fps) if (1..=240).contains(&fps) => self.video_fps = Some(fps),
                _ => return Err(format!("expected native or 1 to 240, not {value:?}")),
            },
            key => return Err(format!("unknown key {key:?}")),
        }
        Ok(())
    }

    /// Reads the settings file as `read_lenient` does, without the list of its wrong lines.
    pub fn read(path: &Path) -> Result<Self, Error> {
        Self::read_lenient(path).map(|(config, _)| config)
    }

    /// Reads the settings file. A missing file is the default setting. A line that cannot be
    /// taken is left out and listed, and the other lines still count: one typo never turns
    /// the whole file back to the defaults (a lock set to never would lock after 5 minutes).
    /// Only a file that cannot be read at all is an error.
    pub fn read_lenient(path: &Path) -> Result<(Self, Vec<Error>), Error> {
        match mime_apps::read_bounded(path, mime_apps::MAX_SETTINGS_SIZE) {
            Ok(text) => Ok(Self::parse_lenient(&text)),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok((Self::default(), Vec::new())),
            Err(source) => Err(Error::Read {
                path: path.into(),
                source,
            }),
        }
    }

    /// Each key and its value as written in the file; an absent one is an empty value.
    fn values(&self) -> [(&'static str, String); 13] {
        let path = self.path.as_ref().map(|p| p.display().to_string());
        let own: Vec<String> = self.own.iter().map(|p| p.display().to_string()).collect();
        let videos: Vec<String> = self
            .videos
            .iter()
            .map(|p| p.display().to_string())
            .collect();
        let light = self.path_light.as_ref().map(|p| p.display().to_string());
        let video = self.video.as_ref().map(|p| p.display().to_string());
        let fps = self
            .video_fps
            .map_or_else(|| String::from("native"), |f| f.to_string());
        let slideshow = match &self.slideshow {
            Slideshow::Off => String::new(),
            Slideshow::Collection => String::from("collection"),
            Slideshow::Folder(dir) => dir.display().to_string(),
        };
        [
            ("wallpaper", self.wallpaper.clone().unwrap_or_default()),
            ("follow-theme", self.follow_theme.to_string()),
            ("path", path.unwrap_or_default()),
            ("mode", self.mode.to_string()),
            ("own", own.join(&OWN_SEPARATOR.to_string())),
            ("path-light", light.unwrap_or_default()),
            ("slideshow", slideshow),
            ("interval", self.interval.to_string()),
            ("shuffle", self.shuffle.to_string()),
            ("video", video.unwrap_or_default()),
            ("video-on-battery", self.on_battery.to_string()),
            ("video-fps", fps),
            ("videos", videos.join(&OWN_SEPARATOR.to_string())),
        ]
    }

    /// Shows the user's image `image`, kept first among the own images (lot PZ-03). A path
    /// that the list cannot hold (with the separator, or relative) is shown without being kept.
    pub fn show_own(&mut self, image: &Path) {
        self.path = Some(image.to_owned());
        self.video = None;
        let text = image.to_string_lossy();
        if !image.is_absolute() || text.contains(OWN_SEPARATOR) {
            return;
        }
        self.own.retain(|p| p != image);
        self.own.insert(0, image.to_owned());
        self.own.truncate(MAX_OWN);
    }

    /// Shows the video `video` over its still `still` (lot PZ-15), kept first among the own
    /// videos; the slideshow stops. A path the list cannot hold is shown without being kept.
    pub fn show_video(&mut self, video: &Path, still: &Path) {
        self.video = Some(video.to_owned());
        self.path = Some(still.to_owned());
        self.path_light = None;
        self.slideshow = Slideshow::Off;
        let text = video.to_string_lossy();
        if !video.is_absolute() || text.contains(OWN_SEPARATOR) {
            return;
        }
        self.videos.retain(|p| p != video);
        self.videos.insert(0, video.to_owned());
        self.videos.truncate(MAX_OWN);
    }

    /// Takes `video` out of the own videos; shown, the collection's wallpaper comes back.
    pub fn forget_video(&mut self, video: &Path) {
        self.videos.retain(|p| p != video);
        if self.video.as_deref() == Some(video) {
            self.video = None;
            self.path = None;
        }
    }

    /// Takes `image` out of the own images; shown, the collection's wallpaper comes back.
    pub fn forget_own(&mut self, image: &Path) {
        self.own.retain(|p| p != image);
        if self.path.as_deref() == Some(image) {
            self.path = None;
            self.path_light = None;
        }
    }

    /// `text`, the file as it is, with the keys whose value changed set again; everything
    /// else stays (see `touchpad::Config::write_into`). Control Room writes the file so.
    pub fn write_into(&self, text: &str) -> String {
        let (read, _) = Self::parse_lenient(text);
        crate::conf::update(text, &self.values(), &read.values())
    }
}

/// `<config dir>/wallpaper.conf`.
pub fn config_file(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    crate::config_dir(var).map(|dir| dir.join(FILE))
}

/// A folder of installed wallpapers looked in before the data folders: the session sets it to
/// `target/wallpapers`, what `just wallpapers` writes, when it runs from the repository.
pub const DIR_VAR: &str = "SHERLOCKOS_WALLPAPERS";

/// The folders of installed wallpapers, most important first: `$SHERLOCKOS_WALLPAPERS` when it
/// is an absolute path, then `wallpapers` in each data folder of the desktop
/// (`crate::data_dirs`). `var` reads the environment.
pub fn dirs(var: impl Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    let own = var(DIR_VAR)
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute());
    own.into_iter()
        .chain(
            crate::data_dirs(var)
                .into_iter()
                .map(|dir| dir.join(DATA_SUBDIR)),
        )
        .collect()
}

/// Folder of variants of the installed wallpaper `id`, in the first of `dirs` (see `dirs`)
/// that has it.
pub fn find(id: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    dirs.iter().map(|dir| dir.join(id)).find(|dir| dir.is_dir())
}

/// A variant of a wallpaper: a PNG at one definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variant {
    pub path: PathBuf,
    pub size: (u32, u32),
}

/// The variants of a folder: the files named `<width>x<height>.png`, smallest first.
pub fn variants(dir: &Path) -> io::Result<Vec<Variant>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        let size = path
            .file_name()
            .and_then(|name| name.to_str()?.strip_suffix(".png"))
            .and_then(|name| name.split_once('x'))
            .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
        if let Some(size @ (w, h)) = size
            && w > 0
            && h > 0
        {
            found.push(Variant { path, size });
        }
    }
    found.sort_by_key(|v| u64::from(v.size.0) * u64::from(v.size.1));
    Ok(found)
}

/// The variant to load for a screen of `screen` pixels: the smallest one that is not enlarged
/// to fill it, so that it stays sharp without loading more than needed; failing that, the
/// largest. `variants` comes from `variants`, smallest first.
pub fn pick(variants: &[Variant], screen: (u32, u32), mode: Mode) -> Option<&Variant> {
    let factor = |v: &Variant| scale(mode, v.size, screen);
    variants
        .iter()
        .filter(|v| factor(v) <= 1.0 + 1e-9)
        .max_by(|a, b| factor(a).total_cmp(&factor(b)))
        .or_else(|| {
            variants
                .iter()
                .min_by(|a, b| factor(a).total_cmp(&factor(b)))
        })
}

/// A rectangle, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// Which part of the image is drawn (`src`, in image pixels) and where (`dst`, in screen
/// pixels from its top left corner). Outside `dst`, the desktop color shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    pub src: Rect,
    pub dst: Rect,
}

/// How many screen pixels an image pixel takes in `mode`.
fn scale(mode: Mode, image: (u32, u32), screen: (u32, u32)) -> f64 {
    let sx = f64::from(screen.0) / f64::from(image.0.max(1));
    let sy = f64::from(screen.1) / f64::from(image.1.max(1));
    match mode {
        Mode::Cover => sx.max(sy),
        Mode::Contain => sx.min(sy),
        Mode::Center => 1.0,
    }
}

/// Places an image of `image` pixels on a screen of `screen` pixels: the image is scaled
/// (`mode`), centered, then cut to the screen. The scale of the screen does not matter: it is
/// already in its size in pixels.
pub fn fit(mode: Mode, image: (u32, u32), screen: (u32, u32)) -> Fit {
    let s = scale(mode, image, screen);
    // Along one axis: the visible span on screen, and the image span it shows.
    let axis = |image: u32, screen: u32| {
        let (image, screen) = (f64::from(image), f64::from(screen));
        let drawn = image * s;
        let start = (screen - drawn) / 2.0;
        let (lo, hi) = (start.max(0.0), (start + drawn).min(screen));
        let src = ((lo - start) / s, (hi - lo) / s);
        ((lo, hi - lo), src)
    };
    let ((dx, dw), (sx, sw)) = axis(image.0, screen.0);
    let ((dy, dh), (sy, sh)) = axis(image.1, screen.1);
    Fit {
        src: Rect {
            x: sx,
            y: sy,
            w: sw,
            h: sh,
        },
        dst: Rect {
            x: dx,
            y: dy,
            w: dw,
            h: dh,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect { x, y, w, h }
    }

    #[track_caller]
    fn close(a: Rect, b: Rect) {
        let d = [a.x - b.x, a.y - b.y, a.w - b.w, a.h - b.h];
        assert!(d.iter().all(|d| d.abs() < 1e-6), "{a:?} != {b:?}");
    }

    #[test]
    fn the_settings_are_read_and_written_back() {
        let text = "# comment\n\npath = /walls/first-clue \nmode=contain\n";
        let config = Config::parse(text).unwrap();
        assert_eq!(config.path.as_deref(), Some(Path::new("/walls/first-clue")));
        assert_eq!(config.mode, Mode::Contain);
        assert_eq!(Config::parse(&config.write_into("")).unwrap(), config);
        // Empty: the default wallpaper, in cover; nothing to write.
        assert_eq!(Config::parse("").unwrap(), Config::default());
        assert_eq!(Config::default().write_into(""), "");
        // Choosing a wallpaper of the collection empties the path in place, the comment stays.
        let mut chosen = config.clone();
        (chosen.wallpaper, chosen.path) = (Some("ring".into()), None);
        assert_eq!(
            chosen.write_into(text),
            "# comment\n\npath = \nmode=contain\nwallpaper = ring\n"
        );
        let config = Config::parse("wallpaper = ring\nfollow-theme = false\n").unwrap();
        assert_eq!(config.wallpaper.as_deref(), Some("ring"));
        assert!(!config.follow_theme);
        assert_eq!(Config::parse(&config.write_into("")).unwrap(), config);
    }

    #[test]
    fn the_choice_follows_the_theme_variant() {
        use ThemeVariant::{Dark, Light};
        let installed = |id: &str| Choice::Installed(id.into());
        // By default: the default pair.
        let config = Config::default();
        assert_eq!(config.choice(Dark), installed("first-clue"));
        assert_eq!(config.choice(Light), installed("first-clue-light"));
        // Without following the theme, the chosen one stays.
        let fixed = Config {
            follow_theme: false,
            ..Config::default()
        };
        assert_eq!(fixed.choice(Light), installed("first-clue"));
        // A wallpaper without a pendant stays itself in both themes.
        let ring = Config {
            wallpaper: Some("ring".into()),
            ..Config::default()
        };
        assert_eq!(ring.choice(Light), installed("ring"));
        // The user's path comes first, whatever the theme.
        let own = Config {
            path: Some("/walls/mine.png".into()),
            ..ring
        };
        assert_eq!(own.choice(Light), Choice::Path("/walls/mine.png".into()));
    }

    #[test]
    fn a_wrong_line_is_refused_with_its_number() {
        let err = Config::parse("mode = cover\nmode = stretch").unwrap_err();
        assert!(matches!(err, Error::Line { line: 2, .. }), "{err}");
        assert!(matches!(
            Config::parse("size = 3"),
            Err(Error::Line { line: 1, .. })
        ));
        assert!(matches!(
            Config::parse("follow-theme = yes"),
            Err(Error::Line { line: 1, .. })
        ));
        assert!(matches!(
            Config::parse("path"),
            Err(Error::Line { line: 1, .. })
        ));
    }

    #[test]
    fn a_missing_file_is_the_default_setting() {
        let missing = Path::new("/nonexistent/wallpaper.conf");
        assert_eq!(Config::read(missing).unwrap(), Config::default());
        // A folder cannot be read as a file.
        assert!(matches!(
            Config::read(Path::new("/")),
            Err(Error::Read { .. })
        ));
    }

    #[test]
    fn the_settings_file_is_in_the_config_dir() {
        let var = |key: &str| (key == "XDG_CONFIG_HOME").then(|| "/cfg".into());
        assert_eq!(
            config_file(var),
            Some("/cfg/sherlockos/wallpaper.conf".into())
        );
    }

    fn variant(w: u32, h: u32) -> Variant {
        Variant {
            path: format!("{w}x{h}.png").into(),
            size: (w, h),
        }
    }

    #[test]
    fn the_variant_is_the_smallest_that_stays_sharp() {
        let all = [
            variant(1920, 1080),
            variant(2560, 1440),
            variant(3840, 2160),
        ];
        let pick = |w, h, mode| pick(&all, (w, h), mode).map(|v| v.size);
        // 16:9 screens.
        assert_eq!(pick(1920, 1080, Mode::Cover), Some((1920, 1080)));
        assert_eq!(pick(1366, 768, Mode::Cover), Some((1920, 1080)));
        assert_eq!(pick(2560, 1440, Mode::Cover), Some((2560, 1440)));
        // 16:10: the height decides in cover. 1440 × 900 at scale 1, then the same screen at
        // scale 2 (2880 × 1800 pixels).
        assert_eq!(pick(1440, 900, Mode::Cover), Some((1920, 1080)));
        assert_eq!(pick(2560, 1600, Mode::Cover), Some((3840, 2160)));
        assert_eq!(pick(2880, 1800, Mode::Cover), Some((3840, 2160)));
        // In contain, the width decides: 2560 × 1600 shows 2560 × 1440 without enlarging it.
        assert_eq!(pick(2560, 1600, Mode::Contain), Some((2560, 1440)));
        // Larger than every variant: the largest.
        assert_eq!(pick(5120, 2880, Mode::Cover), Some((3840, 2160)));
        assert_eq!(super::pick(&[], (1920, 1080), Mode::Cover), None);
    }

    #[test]
    fn cover_fills_the_screen_and_cuts_the_overflow() {
        // 16:9 image on a 16:10 screen: the sides are cut.
        let fit = fit(Mode::Cover, (1920, 1080), (1440, 900));
        close(fit.dst, rect(0.0, 0.0, 1440.0, 900.0));
        close(fit.src, rect(96.0, 0.0, 1728.0, 1080.0));
        // The same screen at scale 2 shows the same part of the 4K variant.
        let fit = super::fit(Mode::Cover, (3840, 2160), (2880, 1800));
        close(fit.dst, rect(0.0, 0.0, 2880.0, 1800.0));
        close(fit.src, rect(192.0, 0.0, 3456.0, 2160.0));
        // Same ratio: the whole image.
        let fit = super::fit(Mode::Cover, (1920, 1080), (2560, 1440));
        close(fit.src, rect(0.0, 0.0, 1920.0, 1080.0));
    }

    #[test]
    fn contain_shows_the_whole_image_between_bands() {
        // 16:9 on 16:10: bands at the top and the bottom.
        let fit = fit(Mode::Contain, (1920, 1080), (1440, 900));
        close(fit.src, rect(0.0, 0.0, 1920.0, 1080.0));
        close(fit.dst, rect(0.0, 45.0, 1440.0, 810.0));
        // At scale 2, everything doubles.
        let fit = super::fit(Mode::Contain, (3840, 2160), (2880, 1800));
        close(fit.dst, rect(0.0, 90.0, 2880.0, 1620.0));
    }

    #[test]
    fn center_keeps_one_image_pixel_per_screen_pixel() {
        // Smaller image: centered, bands around.
        let fit = fit(Mode::Center, (1000, 500), (1440, 900));
        close(fit.src, rect(0.0, 0.0, 1000.0, 500.0));
        close(fit.dst, rect(220.0, 200.0, 1000.0, 500.0));
        // Larger image: its middle.
        let fit = super::fit(Mode::Center, (3840, 2160), (1440, 900));
        close(fit.src, rect(1200.0, 630.0, 1440.0, 900.0));
        close(fit.dst, rect(0.0, 0.0, 1440.0, 900.0));
    }

    #[test]
    fn the_variants_of_a_folder_are_found_and_sorted() {
        let dir = std::env::temp_dir().join(format!("desktop-config-{}", std::process::id()));
        let wallpaper = dir.join(DATA_SUBDIR).join("first-clue");
        fs::create_dir_all(&wallpaper).unwrap();
        for name in [
            "3840x2160.png",
            "1920x1080.png",
            "notes.txt",
            "0x10.png",
            "axb.png",
        ] {
            fs::write(wallpaper.join(name), b"").unwrap();
        }
        let found = variants(&wallpaper).unwrap();
        let sizes: Vec<_> = found.iter().map(|v| v.size).collect();
        assert_eq!(sizes, [(1920, 1080), (3840, 2160)]);
        let dirs = [dir.join("missing"), dir.join(DATA_SUBDIR)];
        assert_eq!(find("first-clue", &dirs), Some(wallpaper));
        assert_eq!(find("ring", &dirs), None);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_folder_of_the_session_comes_before_the_data_folders() {
        let env = |pairs: &'static [(&str, &str)]| {
            move |key: &str| pairs.iter().find(|(k, _)| *k == key).map(|(_, v)| v.into())
        };
        assert_eq!(
            dirs(env(&[
                ("HOME", "/home/u"),
                ("XDG_DATA_DIRS", "/usr/share"),
                (DIR_VAR, "/repo/target/wallpapers"),
            ])),
            [
                PathBuf::from("/repo/target/wallpapers"),
                "/home/u/.local/share/sherlockos/wallpapers".into(),
                "/usr/share/sherlockos/wallpapers".into(),
            ]
        );
        // A relative folder is ignored, like the XDG ones.
        assert_eq!(
            dirs(env(&[("HOME", "/home/u"), (DIR_VAR, "target/wallpapers")])).len(),
            3
        );
    }

    /// Lot PZ-03: the user's images, kept most recent first, bounded, and taken away.
    #[test]
    fn own_images_are_kept_in_the_picker() {
        let mut config = Config::default();
        config.show_own(Path::new("/walls/sea.jpg"));
        config.show_own(Path::new("/walls/hill.png"));
        assert_eq!(config.path.as_deref(), Some(Path::new("/walls/hill.png")));
        // Shown again: first, not twice.
        config.show_own(Path::new("/walls/sea.jpg"));
        let own: Vec<_> = config.own.iter().map(|p| p.to_str().unwrap()).collect();
        assert_eq!(own, ["/walls/sea.jpg", "/walls/hill.png"]);
        let text = config.write_into("# mine\n");
        assert_eq!(
            text,
            "# mine\npath = /walls/sea.jpg\nown = /walls/sea.jpg;/walls/hill.png\n"
        );
        assert_eq!(Config::parse(&text).unwrap().own, config.own);
        // A path the list cannot hold is shown, not kept.
        config.show_own(Path::new("/walls/a;b.png"));
        assert_eq!(config.path.as_deref(), Some(Path::new("/walls/a;b.png")));
        assert_eq!(config.own.len(), 2);
        // Bounded, the oldest going.
        for i in 0..20 {
            config.show_own(&PathBuf::from(format!("/walls/{i}.png")));
        }
        assert_eq!(config.own.len(), MAX_OWN);
        assert_eq!(config.own[0], Path::new("/walls/19.png"));
        // Taken away while shown: the collection comes back.
        config.forget_own(Path::new("/walls/19.png"));
        assert_eq!(config.path, None);
        assert!(!config.own.iter().any(|p| p == Path::new("/walls/19.png")));
        // Relative paths in the file are left out.
        let read = Config::parse("own = walls/x.png;/walls/y.png").unwrap();
        assert_eq!(read.own, [PathBuf::from("/walls/y.png")]);
    }

    /// Lot PZ-13: a video, read and written back; its still shows, before any slideshow.
    #[test]
    fn a_video_comes_before_the_slideshow_with_its_still() {
        let text = "video = /cache/waves.webm\npath = /cache/waves.png\nslideshow = collection\n";
        let config = Config::parse(text).unwrap();
        assert_eq!(
            config.video.as_deref(),
            Some(Path::new("/cache/waves.webm"))
        );
        assert_eq!(Config::parse(&config.write_into("")).unwrap(), config);
        let still = Choice::Path("/cache/waves.png".into());
        assert_eq!(config.shown(ThemeVariant::Dark, &[], 3), still);
        // Taken away: the slideshow again; a relative video is refused.
        let mut off = config.clone();
        off.video = None;
        let written = Config::parse(&off.write_into(text)).unwrap();
        assert_eq!(written.video, None);
        assert!(matches!(
            written.shown(ThemeVariant::Dark, &[], 0),
            Choice::Installed(_)
        ));
        assert!(Config::parse("video = waves.webm").is_err());
        assert_eq!(Config::default().video, None);
    }

    /// Lot PZ-15: the own videos, shown over their still, kept, forgotten; a picture chosen
    /// stops the video.
    #[test]
    fn own_videos_are_kept_in_the_picker() {
        let mut config = Config::default();
        config.show_video(Path::new("/v/sea.mp4"), Path::new("/cache/sea.png"));
        config.show_video(Path::new("/v/rain.webm"), Path::new("/cache/rain.png"));
        assert_eq!(config.video.as_deref(), Some(Path::new("/v/rain.webm")));
        assert_eq!(config.path.as_deref(), Some(Path::new("/cache/rain.png")));
        assert_eq!(config.videos.len(), 2);
        assert_eq!(Config::parse(&config.write_into("")).unwrap(), config);
        config.forget_video(Path::new("/v/rain.webm"));
        assert_eq!((config.video.clone(), config.path.clone()), (None, None));
        assert_eq!(config.videos, [PathBuf::from("/v/sea.mp4")]);
        config.show_video(Path::new("/v/sea.mp4"), Path::new("/cache/sea.png"));
        config.show_own(Path::new("/walls/hill.png"));
        assert_eq!(config.video, None);
        assert_eq!(config.videos.len(), 1);
    }

    /// Lot PZ-14: the video's power, read and written back; nothing written by default.
    #[test]
    fn the_videos_power_is_read_and_written_back() {
        let config = Config::parse("video-on-battery = 20\nvideo-fps = 30\n").unwrap();
        assert_eq!(config.on_battery, OnBattery::Below(20));
        assert_eq!(config.video_fps, Some(30));
        assert_eq!(Config::parse(&config.write_into("")).unwrap(), config);
        assert_eq!(Config::default().write_into(""), "");
        assert_eq!(Config::default().on_battery, OnBattery::Pause);
        for wrong in [
            "video-on-battery = 0",
            "video-on-battery = 100",
            "video-fps = 0",
        ] {
            assert!(Config::parse(wrong).is_err(), "{wrong}");
        }
        for offered in OnBattery::OFFERED {
            assert_eq!(offered.to_string().parse::<OnBattery>(), Ok(offered));
        }
        // Plugged in, it plays; on battery, as the rule says.
        assert!(!OnBattery::Pause.pauses(None));
        assert!(OnBattery::Pause.pauses(Some(100)));
        assert!(!OnBattery::Below(20).pauses(Some(20)));
        assert!(OnBattery::Below(20).pauses(Some(19)));
        assert!(!OnBattery::Play.pauses(Some(3)));
    }

    /// Lot PZ-04: the slideshow's keys, read and written back.
    #[test]
    fn the_slideshow_is_read_and_written_back() {
        let config = Config::parse(
            "slideshow = /walls/holidays\ninterval = login\nshuffle = true\npath-light = /walls/day.png\n",
        )
        .unwrap();
        assert_eq!(
            config.slideshow,
            Slideshow::Folder("/walls/holidays".into())
        );
        assert_eq!(config.interval, Interval::Login);
        assert!(config.shuffle);
        assert_eq!(
            config.path_light.as_deref(),
            Some(Path::new("/walls/day.png"))
        );
        assert_eq!(Config::parse(&config.write_into("")).unwrap(), config);
        let collection = Config::parse("slideshow = collection\ninterval = 5\n").unwrap();
        assert_eq!(collection.slideshow, Slideshow::Collection);
        assert_eq!(collection.interval, Interval::Minutes(5));
        // The defaults: no slideshow, half an hour, in order; nothing written.
        let none = Config::default();
        assert_eq!(
            (none.slideshow.clone(), none.interval, none.shuffle),
            (Slideshow::Off, Interval::Minutes(30), false)
        );
        assert_eq!(none.write_into(""), "");
        for wrong in [
            "interval = 0",
            "interval = soon",
            "slideshow = walls",
            "shuffle = yes",
        ] {
            assert!(Config::parse(wrong).is_err(), "{wrong}");
        }
        for offered in Interval::OFFERED {
            assert_eq!(offered.to_string().parse::<Interval>(), Ok(offered));
        }
    }

    /// Lot PZ-04: an own pair of day and night follows the theme, unless the theme is not
    /// followed; forgetting the picture forgets its pair.
    #[test]
    fn an_own_pair_follows_the_theme() {
        use ThemeVariant::{Dark, Light};
        let mut config = Config {
            path: Some("/walls/night.png".into()),
            path_light: Some("/walls/day.png".into()),
            ..Config::default()
        };
        assert_eq!(config.choice(Dark), Choice::Path("/walls/night.png".into()));
        assert_eq!(config.choice(Light), Choice::Path("/walls/day.png".into()));
        config.follow_theme = false;
        assert_eq!(
            config.choice(Light),
            Choice::Path("/walls/night.png".into())
        );
        config.forget_own(Path::new("/walls/night.png"));
        assert_eq!((config.path, config.path_light), (None, None));
    }

    /// Lot PZ-04: in order, each picture once a round; shuffled, too, in another order each
    /// round, never twice in a row across two rounds.
    #[test]
    fn the_slides_come_each_once_a_round() {
        assert_eq!(
            (0..7).map(|s| slide(3, s, false)).collect::<Vec<_>>(),
            [0, 1, 2, 0, 1, 2, 0]
        );
        assert_eq!(slide(0, 5, true), 0);
        assert_eq!(slide(1, 5, true), 0);
        let mut previous = None;
        let mut orders = std::collections::HashSet::new();
        for round in 0..50_u64 {
            let order: Vec<usize> = (0..6).map(|i| slide(6, round * 6 + i, true)).collect();
            let mut sorted = order.clone();
            sorted.sort_unstable();
            assert_eq!(sorted, [0, 1, 2, 3, 4, 5], "round {round}");
            assert_ne!(Some(order[0]), previous, "round {round}");
            previous = order.last().copied();
            orders.insert(order);
        }
        assert!(orders.len() > 40, "{}", orders.len());
    }

    /// Lot PZ-04: the slot counts intervals or sessions; the pictures of a folder are its PNG
    /// and JPEG files by name; the collection's are those of the theme.
    #[test]
    fn the_slideshow_shows_its_picture_of_the_moment() {
        use ThemeVariant::{Dark, Light};
        let dir = std::env::temp_dir().join(format!("slideshow-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("sub.png")).unwrap();
        for name in ["b.JPG", "a.png", "c.jpeg", "notes.txt", ".hidden.png"] {
            fs::write(dir.join(name), b"").unwrap();
        }
        let names: Vec<_> = pictures(&dir)
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["a.png", "b.JPG", "c.jpeg"]);
        let mut config = Config {
            slideshow: Slideshow::Folder(dir.clone()),
            interval: Interval::Minutes(15),
            ..Config::default()
        };
        assert_eq!(config.slot(15 * 60 * 7 + 59, 3), 7);
        assert_eq!(config.shown(Dark, &[], 7), Choice::Path(dir.join("b.JPG")));
        config.interval = Interval::Login;
        assert_eq!(config.slot(1_000_000, 3), 3);
        assert_eq!(config.shown(Dark, &[], 3), Choice::Path(dir.join("a.png")));
        // An empty folder: the wallpaper chosen.
        config.slideshow = Slideshow::Folder(dir.join("sub.png"));
        assert_eq!(config.shown(Dark, &[], 3), config.choice(Dark));
        // The collection: the wallpapers of the theme, all of them without following it.
        config.slideshow = Slideshow::Collection;
        let ids = |c: &Config, v| -> Vec<String> {
            c.slides(v, &[])
                .into_iter()
                .map(|s| match s {
                    Choice::Installed(id) => id,
                    Choice::Path(p) => p.display().to_string(),
                })
                .collect()
        };
        let dark = ids(&config, Dark);
        assert!(dark.contains(&"ring".to_owned()) && !dark.contains(&"porcelain".to_owned()));
        assert!(ids(&config, Light).contains(&"porcelain".to_owned()));
        config.follow_theme = false;
        assert_eq!(ids(&config, Dark).len(), wallpapers::ALL.len());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_sessions_are_counted_in_the_state_folder() {
        let dir = std::env::temp_dir().join(format!("sessions-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let var = |key: &str| (key == "XDG_STATE_HOME").then(|| dir.clone().into_os_string());
        let file = sessions_file(var).unwrap();
        assert_eq!(file, dir.join("sherlockos/wallpaper-sessions"));
        assert_eq!(sessions(&file), 0);
        assert_eq!(count_session(&file).unwrap(), 1);
        assert_eq!(count_session(&file).unwrap(), 2);
        assert_eq!(sessions(&file), 2);
        fs::remove_dir_all(&dir).unwrap();
    }
}
