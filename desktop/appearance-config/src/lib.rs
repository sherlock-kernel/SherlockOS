//! The appearance settings file, `$XDG_CONFIG_HOME/appearance/appearance.conf`: the theme, and
//! the hours of the automatic mode. Every program reads it the same way and follows it live
//! (`follow`); the settings application (Control Room, D-26a) writes it (`write_into`). Depends on the
//! tokens of sherlock-ui, on `libc` and on `tracing`.
//!
//! ```text
//! [Appearance]
//! Theme=auto
//! AutoLightFrom=07:00
//! AutoDarkFrom=19:00
//! ReduceMotion=false
//! ReduceTransparency=false
//! Effects=full
//! IncreaseContrast=false
//! Accent=green
//! AccentColor=#7FB2E5
//! IconTheme=Papirus
//! TextSize=110
//! InterfaceFont=Cantarell
//! MonospaceFont=Fira Code
//! ```
//!
//! `ReduceMotion` to `IncreaseContrast` are the Accessibility page of Control Room (lot D-26p):
//! every program that follows the file applies them to itself (`Accessibility::apply`), live.
//! `Accent` is the accent colour (lot PZ-01): a preset, or `wallpaper`, the colour Control Room
//! drew from the wallpaper and wrote in `AccentColor`; applied the same way (`apply_accent`).
//! `IconTheme` is the icon theme of the applications (lot PZ-11): `sherlockos`, the default, or
//! the folder name of an installed freedesktop theme, looked in first (`icon_theme`).
//! `TextSize`, `InterfaceFont` and `MonospaceFont` are the text (lot PZ-06): its size in percent
//! and the families, `sherlockos` for the house ones; applied the same way (`Text::apply`).
//!
//! Every key is optional. A value that cannot be read gives the default and a `Problem` that
//! the caller logs: a bad file never stops a program. See `docs/appearance.md`.

mod watch;

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

pub use sherlock_ui::color::Theme;
pub use watch::{Event, follow, follow_icon_theme, follow_themes};

const GROUP: &str = "Appearance";
const THEME: &str = "Theme";
const LIGHT_FROM: &str = "AutoLightFrom";
const DARK_FROM: &str = "AutoDarkFrom";
const REDUCE_MOTION: &str = "ReduceMotion";
const REDUCE_TRANSPARENCY: &str = "ReduceTransparency";
const EFFECTS: &str = "Effects";
const INCREASE_CONTRAST: &str = "IncreaseContrast";
const ACCENT: &str = "Accent";
const ACCENT_COLOR: &str = "AccentColor";
const WINDOW_CORNERS: &str = "WindowCorners";
const GLASS: &str = "Glass";
const BLUR: &str = "Blur";
const ANIMATION_SPEED: &str = "AnimationSpeed";
const FOCUS_FOLLOWS_POINTER: &str = "FocusFollowsPointer";
const MINIMIZE_EFFECT: &str = "MinimizeEffect";
const ICON_THEME: &str = "IconTheme";
const TEXT_SIZE: &str = "TextSize";
const INTERFACE_FONT: &str = "InterfaceFont";
const MONOSPACE_FONT: &str = "MonospaceFont";

/// The value of `InterfaceFont` and `MonospaceFont` for SherlockOS's own fonts, the default
/// (lot PZ-06): Inter and Space Grotesk, JetBrains Mono.
pub const HOUSE_FONT: &str = "sherlockos";

/// The value of `IconTheme` for SherlockOS's own icons, the default (lot PZ-11).
pub const HOUSE_ICON_THEME: &str = "sherlockos";

/// Where a minimized window goes (lot PZ-08, « Réduire dans l'icône de l'application » on
/// « Dock »): into its application's icon in the dock, or shrunk and faded toward the bottom of
/// its screen. « Réduire les animations » and the visual effects still have the last word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum MinimizeEffect {
    /// The genie into the dock's icon, as designed.
    #[default]
    IntoIcon,
    Scale,
}

impl MinimizeEffect {
    pub const ALL: [Self; 2] = [Self::IntoIcon, Self::Scale];

    pub fn key(self) -> &'static str {
        match self {
            Self::IntoIcon => "genie",
            Self::Scale => "scale",
        }
    }
}

pub use sherlock_ui::blur::Strength as BlurStrength;
pub use sherlock_ui::color::Glass;

/// The corners of the windows (lot PZ-05), from square to round.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Corners {
    Square,
    Small,
    /// As designed: `metrics::WINDOW_RADIUS`.
    #[default]
    Round,
    Rounder,
}

impl Corners {
    pub const ALL: [Self; 4] = [Self::Square, Self::Small, Self::Round, Self::Rounder];

    pub fn key(self) -> &'static str {
        match self {
            Self::Square => "square",
            Self::Small => "small",
            Self::Round => "round",
            Self::Rounder => "rounder",
        }
    }

    /// The radius of a window, in logical pixels.
    pub fn radius(self) -> f32 {
        match self {
            Self::Square => 0.0,
            Self::Small => 8.0,
            Self::Round => sherlock_ui::metrics::WINDOW_RADIUS,
            Self::Rounder => 24.0,
        }
    }
}

/// The speed of the animations (lot PZ-05).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Speed {
    Slow,
    #[default]
    Normal,
    Fast,
}

impl Speed {
    pub const ALL: [Self; 3] = [Self::Slow, Self::Normal, Self::Fast];

    pub fn key(self) -> &'static str {
        match self {
            Self::Slow => "slow",
            Self::Normal => "normal",
            Self::Fast => "fast",
        }
    }

    /// How much faster than the tokens the animations run.
    pub fn factor(self) -> f32 {
        match self {
            Self::Slow => 0.67,
            Self::Normal => 1.0,
            Self::Fast => 1.5,
        }
    }
}

/// The look of the windows (lot PZ-05): their corners, the glass, the blur behind it, the speed
/// of the animations, and whether the focus follows the pointer. The defaults are the desktop
/// as designed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Look {
    pub corners: Corners,
    pub glass: Glass,
    pub blur: BlurStrength,
    pub speed: Speed,
    pub focus_follows_pointer: bool,
    /// Into the application's icon or not (lot PZ-08).
    pub minimize: MinimizeEffect,
}

static INTO_ICON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Whether a minimized window goes into its application's icon in this process (the
/// compositor reads it, lot PZ-08).
pub fn minimize_into_icon() -> bool {
    INTO_ICON.load(std::sync::atomic::Ordering::Relaxed)
}

static FOCUS_FOLLOWS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the focus follows the pointer in this process (the compositor reads it).
pub fn focus_follows_pointer() -> bool {
    FOCUS_FOLLOWS.load(std::sync::atomic::Ordering::Relaxed)
}

impl Look {
    /// Applies the look to the whole process: sherlock-ui's metrics, palette, blur and motion
    /// read it at once. `follow` calls it each time the file changes it, `theme_now` at start.
    pub fn apply(self) {
        sherlock_ui::metrics::set_window_radius(self.corners.radius());
        sherlock_ui::color::set_glass(self.glass);
        sherlock_ui::blur::set_strength(self.blur);
        sherlock_ui::motion::set_speed(self.speed.factor());
        FOCUS_FOLLOWS.store(
            self.focus_follows_pointer,
            std::sync::atomic::Ordering::Relaxed,
        );
        INTO_ICON.store(
            self.minimize == MinimizeEffect::IntoIcon,
            std::sync::atomic::Ordering::Relaxed,
        );
    }
}

/// The size of the text, in percent of the sizes as designed (lot PZ-06).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TextSize(u16);

impl Default for TextSize {
    fn default() -> Self {
        Self(100)
    }
}

impl TextSize {
    /// The sizes offered on « Apparence »: 90, 100, 110, 125 and 150 %.
    pub fn offered() -> [Self; 5] {
        sherlock_ui::typography::SCALES.map(Self)
    }

    /// The size of `percent`, or `None` outside `MIN_SCALE` to `MAX_SCALE`.
    pub fn new(percent: u16) -> Option<Self> {
        use sherlock_ui::typography::{MAX_SCALE, MIN_SCALE};
        (MIN_SCALE..=MAX_SCALE)
            .contains(&percent)
            .then_some(Self(percent))
    }

    pub fn percent(self) -> u16 {
        self.0
    }

    /// The factor of every text size.
    pub fn factor(self) -> f32 {
        f32::from(self.0) / 100.0
    }

    fn parse(value: &str) -> Option<Self> {
        let value = value.strip_suffix('%').unwrap_or(value).trim();
        value.parse().ok().and_then(Self::new)
    }
}

/// The text (lot PZ-06): its size, and the interface and monospace families, `None` for the
/// house ones. The defaults are the desktop as designed.
#[derive(Debug, Clone, PartialEq, Eq, Default, Hash)]
pub struct Text {
    pub size: TextSize,
    pub interface_font: Option<String>,
    pub monospace_font: Option<String>,
}

impl Text {
    /// Applies the text to the whole process: sherlock-ui's typography reads it at once.
    /// `follow` calls it each time the file changes it, `theme_now` at start.
    pub fn apply(&self) {
        use sherlock_ui::typography;
        typography::set_scale(self.size.factor());
        typography::set_interface_family(self.interface_font.as_deref());
        typography::set_monospace_family(self.monospace_font.as_deref());
    }
}

/// The family a value of `InterfaceFont` or `MonospaceFont` names: `Some(None)` for the house
/// one (`sherlockos` or nothing), `None` for what cannot be a family name.
fn font_name(value: &str) -> Option<Option<String>> {
    if value.is_empty() || value == HOUSE_FONT {
        return Some(None);
    }
    let name = value.chars().count() <= 128 && !value.chars().any(char::is_control);
    name.then(|| Some(value.to_owned()))
}

/// The value of `word` among `all`, by their `key`.
fn word<T: Copy>(all: &[T], key: impl Fn(T) -> &'static str, word: &str) -> Option<T> {
    all.iter().copied().find(|v| key(*v) == word)
}

pub use sherlock_ui::color::Accent;

/// The accent colour of the file (lot PZ-01).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AccentChoice {
    /// One of the colours offered; the green by default.
    Preset(Accent),
    /// The colour of the wallpaper, as `AccentColor` says.
    Wallpaper,
}

impl Default for AccentChoice {
    fn default() -> Self {
        Self::Preset(Accent::Green)
    }
}

impl AccentChoice {
    /// The word written in the file.
    pub fn key(self) -> &'static str {
        match self {
            Self::Preset(accent) => accent.key(),
            Self::Wallpaper => "wallpaper",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        if value == "wallpaper" {
            return Some(Self::Wallpaper);
        }
        Accent::ALL
            .into_iter()
            .find(|a| a.key() == value)
            .map(Self::Preset)
    }
}

/// An opaque colour of the file, `#RRGGBB`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgb(pub [u8; 3]);

impl Rgb {
    pub fn parse(text: &str) -> Option<Self> {
        let hex = text.trim().strip_prefix('#')?;
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
        Some(Self([byte(0)?, byte(2)?, byte(4)?]))
    }

    pub fn color(self) -> sherlock_ui::color::Color {
        let [r, g, b] = self.0;
        sherlock_ui::color::Color::rgb(r, g, b)
    }

    pub fn of(color: sherlock_ui::color::Color) -> Self {
        Self([color.r, color.g, color.b])
    }
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [r, g, b] = self.0;
        write!(f, "#{r:02X}{g:02X}{b:02X}")
    }
}

pub use sherlock_ui::motion::Effects;

/// The Accessibility settings (lot D-26p), each off by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Accessibility {
    /// « Réduire les animations »: what only decorates a change jumps to its end.
    pub reduce_motion: bool,
    /// « Réduire la transparence »: an opaque veil instead of the glass.
    pub reduce_transparency: bool,
    /// « Effets visuels »: full, reduced (the light mode), none.
    pub effects: Effects,
    /// « Augmenter le contraste ».
    pub increase_contrast: bool,
}

impl Accessibility {
    /// Applies these settings to the whole process: sherlock-ui's motion and palette read them
    /// at once. `follow` calls it each time the file changes them.
    pub fn apply(self) {
        let no_motion = self.reduce_motion || self.effects == Effects::None;
        sherlock_ui::motion::set_reduced(no_motion);
        sherlock_ui::motion::set_effects(self.effects);
        sherlock_ui::color::set_reduced_transparency(self.reduce_transparency);
        sherlock_ui::color::set_increased_contrast(self.increase_contrast);
    }
}

/// The theme chosen in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Dark,
    Light,
    /// Light from `light_from`, dark from `dark_from`.
    Auto,
}

impl Mode {
    pub const ALL: [Self; 3] = [Self::Dark, Self::Light, Self::Auto];

    /// The word written in the file.
    pub fn key(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
            Self::Auto => "auto",
        }
    }
}

/// A local time of day, to the second.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct TimeOfDay(u32);

impl TimeOfDay {
    /// `None` outside a day.
    pub const fn new(hour: u32, minute: u32, second: u32) -> Option<Self> {
        if hour < 24 && minute < 60 && second < 60 {
            Some(Self(hour * 3600 + minute * 60 + second))
        } else {
            None
        }
    }

    /// Minutes since midnight, the seconds dropped: what the file and Control Room show.
    pub const fn minutes(self) -> u32 {
        self.0 / 60
    }

    /// Reads `HH:MM` or `HH:MM:SS`.
    pub fn parse(text: &str) -> Option<Self> {
        // Digits only: `u32::from_str` would also take a sign.
        let digits = |f: &str| (1..=2).contains(&f.len()) && f.bytes().all(|b| b.is_ascii_digit());
        let mut fields = text
            .trim()
            .split(':')
            .map(|f| f.parse::<u32>().ok().filter(|_| digits(f)));
        let (hour, minute) = (fields.next()??, fields.next()??);
        let second = fields.next().unwrap_or(Some(0))?;
        if fields.next().is_some() {
            return None;
        }
        Self::new(hour, minute, second)
    }

    /// The local time of day at `epoch` (seconds since 1970), in the time zone of the system
    /// as it is now.
    pub fn at(epoch: i64) -> io::Result<Self> {
        let tm = local(epoch)?;
        let field = |v: libc::c_int| u32::try_from(v).unwrap_or(0);
        Self::new(
            field(tm.tm_hour),
            field(tm.tm_min),
            field(tm.tm_sec).min(59),
        )
        .ok_or_else(|| io::Error::other("local time out of a day"))
    }

    /// The first instant after `epoch` whose local time is `self`, in seconds since 1970.
    /// `mktime` places it in the right day across a change of daylight saving time.
    pub fn next_after(self, epoch: i64) -> io::Result<i64> {
        let mut day = local(epoch)?;
        for _ in 0..2 {
            let mut tm = day;
            (tm.tm_hour, tm.tm_min, tm.tm_sec) = (
                (self.0 / 3600) as libc::c_int,
                (self.0 / 60 % 60) as libc::c_int,
                (self.0 % 60) as libc::c_int,
            );
            // Unknown: `mktime` finds whether daylight saving time applies at that hour.
            tm.tm_isdst = -1;
            // `time_t` is 64 bits on the target, x86-64 (ADR 0001).
            // SAFETY: `tm` is a valid, initialized `struct tm` that we own.
            let instant: i64 = unsafe { libc::mktime(&mut tm) };
            if instant == -1 {
                return Err(io::Error::other("mktime cannot place the local time"));
            }
            if instant > epoch {
                return Ok(instant);
            }
            // Already passed today: the same time tomorrow, `mktime` normalizes the day.
            day.tm_mday += 1;
        }
        Err(io::Error::other("no next local time"))
    }
}

/// Seconds since 1970, from the real-time clock.
pub fn epoch_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// Broken-down local time of `epoch`, in seconds since 1970. The time zone is read again
/// first: glibc's `mktime` runs `tzset` (POSIX requires it), which notices a new
/// `/etc/localtime`; `localtime_r` alone would keep the zone it read first. The top bar reads
/// its clock with it too.
pub fn local(epoch: i64) -> io::Result<libc::tm> {
    let time = libc::time_t::try_from(epoch).map_err(io::Error::other)?;
    // SAFETY: `tm` is plain data; zeroed, then filled by the calls below.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    tm.tm_mday = 1;
    tm.tm_year = 70;
    // SAFETY: `tm` is a valid `struct tm` that we own; the result is not needed.
    unsafe { libc::mktime(&mut tm) };
    // SAFETY: both pointers are valid for the call: `time` is read, `tm` written.
    if unsafe { libc::localtime_r(&time, &mut tm) }.is_null() {
        return Err(io::Error::last_os_error());
    }
    Ok(tm)
}

impl fmt::Display for TimeOfDay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02}:{:02}", self.0 / 3600, self.0 / 60 % 60)
    }
}

/// A value of the file that was not taken: the default is used instead.
#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    pub key: &'static str,
    pub value: String,
    pub expected: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { key, value, .. } = self;
        write!(f, "{key}={value} ignored, expected {}", self.expected)
    }
}

/// The appearance settings, each with its default.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppearanceConfig {
    pub mode: Mode,
    pub light_from: TimeOfDay,
    pub dark_from: TimeOfDay,
    pub accessibility: Accessibility,
    /// The accent colour (lot PZ-01), and the one drawn from the wallpaper last.
    pub accent: AccentChoice,
    pub wallpaper_accent: Option<Rgb>,
    /// The look of the windows (lot PZ-05).
    pub look: Look,
    /// The icon theme of the applications (lot PZ-11), `None` for SherlockOS's.
    pub icon_theme: Option<String>,
    /// The text's size and fonts (lot PZ-06).
    pub text: Text,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self {
            mode: Mode::Dark,
            light_from: TimeOfDay(7 * 3600),
            dark_from: TimeOfDay(19 * 3600),
            accessibility: Accessibility::default(),
            accent: AccentChoice::default(),
            wallpaper_accent: None,
            look: Look::default(),
            icon_theme: None,
            text: Text::default(),
        }
    }
}

impl AppearanceConfig {
    /// Reads `text`, the content of the file. Values that cannot be taken are listed.
    pub fn parse(text: &str) -> (Self, Vec<Problem>) {
        let mut config = Self::default();
        let mut problems = Vec::new();
        let mut group = "";
        for line in text.lines().map(str::trim) {
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                group = name;
                continue;
            }
            let Some((key, value)) = line.split_once('=').filter(|_| group == GROUP) else {
                continue;
            };
            let (key, value) = (key.trim(), value.trim());
            match key {
                THEME => match Mode::ALL.into_iter().find(|m| m.key() == value) {
                    Some(mode) => config.mode = mode,
                    None => problems.push(problem(THEME, value, "one of dark, light, auto")),
                },
                LIGHT_FROM => read_time(LIGHT_FROM, value, &mut config.light_from, &mut problems),
                REDUCE_MOTION | REDUCE_TRANSPARENCY | INCREASE_CONTRAST => {
                    let a = &mut config.accessibility;
                    let slot = match key {
                        REDUCE_MOTION => &mut a.reduce_motion,
                        REDUCE_TRANSPARENCY => &mut a.reduce_transparency,
                        _ => &mut a.increase_contrast,
                    };
                    match value {
                        "true" => *slot = true,
                        "false" => *slot = false,
                        _ => {
                            let key = [REDUCE_MOTION, REDUCE_TRANSPARENCY, INCREASE_CONTRAST]
                                .into_iter()
                                .find(|k| *k == key)
                                .unwrap_or(REDUCE_MOTION);
                            problems.push(problem(key, value, "true or false"));
                        }
                    }
                }
                EFFECTS => match Effects::ALL.into_iter().find(|e| e.key() == value) {
                    Some(effects) => config.accessibility.effects = effects,
                    None => problems.push(problem(EFFECTS, value, "one of full, reduced, none")),
                },
                DARK_FROM => read_time(DARK_FROM, value, &mut config.dark_from, &mut problems),
                ACCENT => match AccentChoice::parse(value) {
                    Some(accent) => config.accent = accent,
                    None => problems.push(problem(
                        ACCENT,
                        value,
                        "one of green, blue, purple, pink, red, orange, yellow, graphite, wallpaper",
                    )),
                },
                WINDOW_CORNERS => match word(&Corners::ALL, Corners::key, value) {
                    Some(corners) => config.look.corners = corners,
                    None => problems.push(problem(
                        WINDOW_CORNERS,
                        value,
                        "one of square, small, round, rounder",
                    )),
                },
                GLASS => match word(&Glass::ALL, Glass::key, value) {
                    Some(glass) => config.look.glass = glass,
                    None => problems.push(problem(GLASS, value, "one of clear, frosted, solid")),
                },
                BLUR => match word(&BlurStrength::ALL, BlurStrength::key, value) {
                    Some(blur) => config.look.blur = blur,
                    None => problems.push(problem(BLUR, value, "one of light, normal, strong")),
                },
                ANIMATION_SPEED => match word(&Speed::ALL, Speed::key, value) {
                    Some(speed) => config.look.speed = speed,
                    None => {
                        problems.push(problem(ANIMATION_SPEED, value, "one of slow, normal, fast"));
                    }
                },
                FOCUS_FOLLOWS_POINTER => match value {
                    "true" => config.look.focus_follows_pointer = true,
                    "false" => config.look.focus_follows_pointer = false,
                    _ => problems.push(problem(FOCUS_FOLLOWS_POINTER, value, "true or false")),
                },
                MINIMIZE_EFFECT => match word(&MinimizeEffect::ALL, MinimizeEffect::key, value) {
                    Some(effect) => config.look.minimize = effect,
                    None => problems.push(problem(MINIMIZE_EFFECT, value, "genie or scale")),
                },
                ICON_THEME => match icon_theme_name(value) {
                    Some(name) => config.icon_theme = name,
                    None => problems.push(problem(
                        ICON_THEME,
                        value,
                        "sherlockos or the folder name of an installed icon theme",
                    )),
                },
                TEXT_SIZE => match TextSize::parse(value) {
                    Some(size) => config.text.size = size,
                    None => problems.push(problem(TEXT_SIZE, value, "a percentage from 75 to 200")),
                },
                INTERFACE_FONT | MONOSPACE_FONT => {
                    let key = if key == INTERFACE_FONT {
                        INTERFACE_FONT
                    } else {
                        MONOSPACE_FONT
                    };
                    match font_name(value) {
                        Some(name) if key == INTERFACE_FONT => config.text.interface_font = name,
                        Some(name) => config.text.monospace_font = name,
                        None => problems.push(problem(
                            key,
                            value,
                            "sherlockos or the family name of an installed font",
                        )),
                    }
                }
                ACCENT_COLOR => match Rgb::parse(value) {
                    Some(rgb) => config.wallpaper_accent = Some(rgb),
                    None => problems.push(problem(ACCENT_COLOR, value, "a colour such as #7FB2E5")),
                },
                _ => {}
            }
        }
        if config.light_from == config.dark_from {
            let defaults = Self::default();
            let value = config.dark_from.to_string();
            problems.push(problem(
                DARK_FROM,
                &value,
                "a time other than AutoLightFrom",
            ));
            (config.light_from, config.dark_from) = (defaults.light_from, defaults.dark_from);
        }
        (config, problems)
    }

    /// Reads the file at `path`; an absent file is the default configuration.
    pub fn load(path: &Path) -> io::Result<(Self, Vec<Problem>)> {
        match mime_apps::read_bounded(path, mime_apps::MAX_SETTINGS_SIZE) {
            Ok(text) => Ok(Self::parse(&text)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                Ok((Self::default(), Vec::new()))
            }
            Err(error) => Err(error),
        }
    }

    /// `text`, the file as it is, with the keys whose value differs from what it says set to
    /// these settings': the line of the key in `[Appearance]` is replaced, or the key is added
    /// at the end of the group (the group at the end of the file without one). Comments, other
    /// groups, unknown keys and the order stay. Control Room writes the file so.
    pub fn write_into(&self, text: &str) -> String {
        let (read, _) = Self::parse(text);
        let values = |c: &Self| {
            let a = c.accessibility;
            [
                (THEME, c.mode.key().to_owned()),
                (LIGHT_FROM, c.light_from.to_string()),
                (DARK_FROM, c.dark_from.to_string()),
                (REDUCE_MOTION, a.reduce_motion.to_string()),
                (REDUCE_TRANSPARENCY, a.reduce_transparency.to_string()),
                (EFFECTS, a.effects.key().to_owned()),
                (INCREASE_CONTRAST, a.increase_contrast.to_string()),
                (ACCENT, c.accent.key().to_owned()),
                (WINDOW_CORNERS, c.look.corners.key().to_owned()),
                (GLASS, c.look.glass.key().to_owned()),
                (BLUR, c.look.blur.key().to_owned()),
                (ANIMATION_SPEED, c.look.speed.key().to_owned()),
                (
                    FOCUS_FOLLOWS_POINTER,
                    c.look.focus_follows_pointer.to_string(),
                ),
                (MINIMIZE_EFFECT, c.look.minimize.key().to_owned()),
                (
                    ICON_THEME,
                    c.icon_theme
                        .as_deref()
                        .unwrap_or(HOUSE_ICON_THEME)
                        .to_owned(),
                ),
                (TEXT_SIZE, c.text.size.percent().to_string()),
                (
                    INTERFACE_FONT,
                    c.text
                        .interface_font
                        .as_deref()
                        .unwrap_or(HOUSE_FONT)
                        .to_owned(),
                ),
                (
                    MONOSPACE_FONT,
                    c.text
                        .monospace_font
                        .as_deref()
                        .unwrap_or(HOUSE_FONT)
                        .to_owned(),
                ),
                // Kept when another colour is chosen: the wallpaper's comes back as it was.
                (
                    ACCENT_COLOR,
                    c.wallpaper_accent
                        .map(|rgb| rgb.to_string())
                        .unwrap_or_default(),
                ),
            ]
        };
        let mut text = text.to_owned();
        for ((key, value), (_, before)) in values(self).into_iter().zip(values(&read)) {
            if value != before && !value.is_empty() {
                text = set(&text, key, &value);
            }
        }
        text
    }

    /// The fill of the accent to show, `None` for the green: the wallpaper's colour while it
    /// has none yet is the green too.
    pub fn accent_fill(&self) -> Option<sherlock_ui::color::Color> {
        match self.accent {
            AccentChoice::Preset(Accent::Green) => None,
            AccentChoice::Preset(accent) => Some(accent.fill()),
            AccentChoice::Wallpaper => self.wallpaper_accent.map(Rgb::color),
        }
    }

    /// Makes the accent of these settings the whole process's: sherlock-ui's palette reads it
    /// at once. `follow` calls it each time the file changes it, `theme_now` before the first
    /// frame.
    pub fn apply_accent(&self) {
        sherlock_ui::color::set_accent(self.accent_fill());
    }

    /// The theme at `now`, and the time of day of the next switch of the automatic mode;
    /// `None` when it never switches by itself.
    pub fn theme_at(&self, now: TimeOfDay) -> (Theme, Option<TimeOfDay>) {
        let (light, dark, now) = (self.light_from.0, self.dark_from.0, now.0);
        let is_light = if light < dark {
            (light..dark).contains(&now)
        } else {
            now >= light || now < dark
        };
        let (theme, next) = match (self.mode, is_light) {
            (Mode::Dark, _) => return (Theme::Dark, None),
            (Mode::Light, _) => return (Theme::Light, None),
            (Mode::Auto, true) => (Theme::Light, self.dark_from),
            (Mode::Auto, false) => (Theme::Dark, self.light_from),
        };
        (theme, Some(next))
    }
}

/// `text` with `key=value` in the `[Appearance]` group: its last line there replaced, or a
/// line added at the end of the group, after its last line that is not blank.
fn set(text: &str, key: &str, value: &str) -> String {
    let line = format!("{key}={value}");
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let mut group = "";
    let (mut found, mut end) = (None, None);
    for (i, raw) in text.lines().enumerate() {
        let trimmed = raw.trim();
        if let Some(name) = trimmed.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            group = name;
            continue;
        }
        if group != GROUP {
            continue;
        }
        if !trimmed.is_empty() {
            end = Some(i);
        }
        let is_key = trimmed
            .split_once('=')
            .is_some_and(|(k, _)| !trimmed.starts_with('#') && k.trim() == key);
        if is_key {
            found = Some(i);
        }
    }
    let header = lines.iter().position(|l| l.trim() == format!("[{GROUP}]"));
    match (found, end, header) {
        (Some(at), _, _) => lines[at] = line,
        (None, Some(at), _) => lines.insert(at + 1, line),
        (None, None, Some(at)) => lines.insert(at + 1, line),
        (None, None, None) => {
            if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.push(format!("[{GROUP}]"));
            lines.push(line);
        }
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// The theme a value of `IconTheme` names: `Some(None)` for SherlockOS's (`sherlockos` or
/// nothing), `None` for what cannot name a folder of `icons` (a path, `..`).
fn icon_theme_name(value: &str) -> Option<Option<String>> {
    if value.is_empty() || value == HOUSE_ICON_THEME {
        return Some(None);
    }
    let folder = !value.contains('/') && value != "." && value != ".." && !value.contains('\0');
    folder.then(|| Some(value.to_owned()))
}

fn problem(key: &'static str, value: &str, expected: &str) -> Problem {
    Problem {
        key,
        value: value.to_owned(),
        expected: expected.to_owned(),
    }
}

/// Sets `slot` to the time `value` of `key`, or leaves it and adds a problem.
fn read_time(key: &'static str, value: &str, slot: &mut TimeOfDay, problems: &mut Vec<Problem>) {
    match TimeOfDay::parse(value) {
        Some(time) => *slot = time,
        None => problems.push(problem(key, value, "a time such as 07:00")),
    }
}

/// The theme of the file at `path` now, read once: a program makes it active before its first
/// frame, then follows the file (`follow_themes`), so that a light session never shows a dark
/// frame at start. Its accent colour is applied to the process at once, for the same reason
/// (lot PZ-01). What cannot be read gives the default and goes to the log.
pub fn theme_now(path: &Path) -> Theme {
    let config = match AppearanceConfig::load(path) {
        Ok((config, problems)) => {
            for problem in problems {
                tracing::warn!(%problem, "appearance file");
            }
            config
        }
        Err(error) => {
            tracing::warn!(%error, path = %path.display(), "cannot read the appearance file");
            AppearanceConfig::default()
        }
    };
    config.apply_accent();
    config.look.apply();
    config.text.apply();
    match TimeOfDay::at(epoch_now()) {
        Ok(now) => config.theme_at(now).0,
        Err(error) => {
            tracing::warn!(%error, "no local time: the default theme");
            Theme::default()
        }
    }
}

/// Path of the file: `$XDG_CONFIG_HOME/appearance/appearance.conf`, `~/.config` by default.
pub fn path() -> Option<PathBuf> {
    let home = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(home.join("appearance/appearance.conf"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(hour: u32, minute: u32, second: u32) -> TimeOfDay {
        TimeOfDay::new(hour, minute, second).unwrap()
    }

    fn auto(light: &str, dark: &str) -> AppearanceConfig {
        let text =
            format!("[Appearance]\nTheme=auto\nAutoLightFrom={light}\nAutoDarkFrom={dark}\n");
        let (config, problems) = AppearanceConfig::parse(&text);
        assert!(problems.is_empty(), "{problems:?}");
        config
    }

    /// Lot D-26p: the Accessibility keys, read tolerantly, and applied to the process.
    #[test]
    fn the_accessibility_keys_are_read_and_applied() {
        let text = "[Appearance]\nReduceMotion=true\nReduceTransparency=maybe\nEffects=none\n";
        let (config, problems) = AppearanceConfig::parse(text);
        let a = config.accessibility;
        assert!(a.reduce_motion && !a.reduce_transparency && !a.increase_contrast);
        assert_eq!(a.effects, Effects::None);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert_eq!(problems[0].key, "ReduceTransparency");
        a.apply();
        assert!(sherlock_ui::motion::reduced());
        assert_eq!(sherlock_ui::motion::effects(), Effects::None);
        Accessibility::default().apply();
        assert!(!sherlock_ui::motion::reduced());
        assert_eq!(sherlock_ui::motion::effects(), Effects::Full);
    }

    #[test]
    fn what_control_room_writes_reads_back() {
        let config = AppearanceConfig {
            mode: Mode::Auto,
            light_from: at(6, 30, 0),
            dark_from: at(20, 0, 0),
            accessibility: Accessibility {
                reduce_motion: true,
                reduce_transparency: false,
                effects: Effects::Reduced,
                increase_contrast: true,
            },
            accent: AccentChoice::Wallpaper,
            wallpaper_accent: Some(Rgb([0x7F, 0xB2, 0xE5])),
            look: Look::default(),
            icon_theme: Some(String::from("Papirus")),
            text: Text {
                size: TextSize::new(90).unwrap(),
                interface_font: Some("Noto Sans".into()),
                monospace_font: None,
            },
        };
        let (read, problems) = AppearanceConfig::parse(&config.write_into(""));
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(read, config);
        assert_eq!(config.light_from.minutes(), 6 * 60 + 30);
        assert_eq!(AppearanceConfig::default().write_into(""), "");
    }

    /// Lot PZ-11: SherlockOS's icons by default; going back to them writes `sherlockos`; a
    /// value that is no folder name is refused.
    #[test]
    fn the_icon_theme_is_a_folder_name() {
        let (read, _) = AppearanceConfig::parse("[Appearance]\nIconTheme=Papirus-Dark\n");
        assert_eq!(read.icon_theme.as_deref(), Some("Papirus-Dark"));
        let back = AppearanceConfig {
            icon_theme: None,
            ..read
        };
        let text = back.write_into("[Appearance]\nIconTheme=Papirus-Dark\n");
        assert_eq!(text, "[Appearance]\nIconTheme=sherlockos\n");
        assert_eq!(AppearanceConfig::parse(&text).0.icon_theme, None);
        for bad in ["../../etc", "a/b", ".."] {
            let (read, problems) =
                AppearanceConfig::parse(&format!("[Appearance]\nIconTheme={bad}"));
            assert_eq!(read.icon_theme, None, "{bad}");
            assert_eq!(problems.len(), 1, "{bad}");
        }
    }

    #[test]
    fn control_room_changes_one_key_and_keeps_the_rest() {
        let text = "# mine\n[Other]\nA=1\n\n[Appearance]\n# my hours\nTheme=dark\nFuture=x\n\n[Last]\nB=2\n";
        let (mut config, _) = AppearanceConfig::parse(text);
        config.mode = Mode::Light;
        assert_eq!(
            config.write_into(text),
            "# mine\n[Other]\nA=1\n\n[Appearance]\n# my hours\nTheme=light\nFuture=x\n\n[Last]\nB=2\n"
        );
        // A key not there yet goes at the end of its group.
        config.light_from = at(8, 0, 0);
        assert_eq!(
            config.write_into(text),
            "# mine\n[Other]\nA=1\n\n[Appearance]\n# my hours\nTheme=light\nFuture=x\nAutoLightFrom=08:00\n\n[Last]\nB=2\n"
        );
        // Without the group, it is added at the end.
        assert_eq!(
            config.write_into("[Other]\nA=1\n"),
            "[Other]\nA=1\n\n[Appearance]\nTheme=light\nAutoLightFrom=08:00\n"
        );
    }

    #[test]
    fn every_setting_is_read() {
        let config = auto("06:30", "20:15");
        assert_eq!(config.mode, Mode::Auto);
        assert_eq!(
            (config.light_from, config.dark_from),
            (at(6, 30, 0), at(20, 15, 0))
        );
        assert_eq!(config.dark_from.to_string(), "20:15");
        let (config, problems) = AppearanceConfig::parse("[Appearance]\nTheme=light\n");
        assert!(problems.is_empty());
        assert_eq!(config.theme_at(at(3, 0, 0)), (Theme::Light, None));
    }

    #[test]
    fn without_a_file_the_theme_is_dark() {
        let (config, problems) = AppearanceConfig::parse("");
        assert!(problems.is_empty());
        assert_eq!(config, AppearanceConfig::default());
        assert_eq!(config.theme_at(at(12, 0, 0)), (Theme::Dark, None));
        let path = std::env::temp_dir().join(format!("appearance-absent-{}", std::process::id()));
        assert_eq!(AppearanceConfig::load(&path).unwrap().0, config);
    }

    #[test]
    fn invalid_values_give_the_default_and_a_problem() {
        let (config, problems) = AppearanceConfig::parse(
            "[Other]\nTheme=light\n[Appearance]\nTheme=sepia\nAutoLightFrom=25:00\nAutoDarkFrom=7h\n",
        );
        assert_eq!(config, AppearanceConfig::default());
        let keys: Vec<&str> = problems.iter().map(|p| p.key).collect();
        assert_eq!(keys, [THEME, LIGHT_FROM, DARK_FROM]);
        assert_eq!(
            problems[0].to_string(),
            "Theme=sepia ignored, expected one of dark, light, auto"
        );
        let (config, problems) =
            AppearanceConfig::parse("[Appearance]\nAutoLightFrom=08:00\nAutoDarkFrom=08:00\n");
        assert_eq!(config.light_from, AppearanceConfig::default().light_from);
        assert_eq!(problems.len(), 1);
    }

    #[test]
    fn the_automatic_mode_switches_at_its_bounds() {
        let config = auto("07:00", "19:00");
        let (seven, nineteen) = (Some(at(7, 0, 0)), Some(at(19, 0, 0)));
        assert_eq!(config.theme_at(at(7, 0, 0)), (Theme::Light, nineteen));
        assert_eq!(config.theme_at(at(6, 59, 59)), (Theme::Dark, seven));
        assert_eq!(config.theme_at(at(19, 0, 0)), (Theme::Dark, seven));
        assert_eq!(config.theme_at(at(18, 59, 59)), (Theme::Light, nineteen));
    }

    #[test]
    fn the_automatic_mode_crosses_midnight() {
        let config = auto("07:00", "19:00");
        let seven = Some(at(7, 0, 0));
        assert_eq!(config.theme_at(at(23, 59, 59)), (Theme::Dark, seven));
        assert_eq!(config.theme_at(at(0, 0, 0)), (Theme::Dark, seven));
        // A light night, for whoever works at night: the light span holds midnight.
        let night = auto("22:00", "06:00");
        let (six, ten) = (Some(at(6, 0, 0)), Some(at(22, 0, 0)));
        assert_eq!(night.theme_at(at(21, 59, 59)), (Theme::Dark, ten));
        assert_eq!(night.theme_at(at(22, 0, 0)), (Theme::Light, six));
        assert_eq!(night.theme_at(at(0, 0, 0)), (Theme::Light, six));
        assert_eq!(night.theme_at(at(5, 59, 59)), (Theme::Light, six));
        assert_eq!(night.theme_at(at(6, 0, 0)), (Theme::Dark, ten));
    }

    #[test]
    fn times_of_day_are_read_strictly() {
        assert_eq!(TimeOfDay::parse("07:05"), Some(at(7, 5, 0)));
        assert_eq!(TimeOfDay::parse("7:05"), Some(at(7, 5, 0)));
        assert_eq!(TimeOfDay::parse(" 23:59:59\n"), Some(at(23, 59, 59)));
        for bad in [
            "24:00",
            "7",
            "07:60",
            "07:00:00:00",
            "",
            "aa:bb",
            "+7:00",
            "07:+5",
            "007:00",
        ] {
            assert_eq!(TimeOfDay::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_theme_of_a_file_is_read_before_the_first_frame() {
        let dir = std::env::temp_dir().join(format!("appearance-now-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("appearance.conf");
        std::fs::write(&file, "[Appearance]\nTheme=light\n").unwrap();
        assert_eq!(theme_now(&file), Theme::Light);
        std::fs::remove_file(&file).unwrap();
        assert_eq!(theme_now(&file), Theme::Dark, "no file: the default");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_next_switch_is_an_instant_of_the_local_clock() {
        let now = epoch_now();
        let local = TimeOfDay::at(now).unwrap();
        // The same time of day: tomorrow, about a day later.
        let next = local.next_after(now).unwrap();
        assert!(
            (now + 22 * 3600..=now + 26 * 3600).contains(&next),
            "{now} {next}"
        );
        // One minute later, unless midnight falls in between: today.
        if local.0 < 24 * 3600 - 60 {
            let soon = TimeOfDay(local.0 + 60).next_after(now).unwrap();
            assert!((now + 59..=now + 61).contains(&soon), "{now} {soon}");
        }
    }

    /// Runs `test` in a new process of this test binary, with `TZ=Europe/Paris`: changing the
    /// environment of the running process would race with the other tests.
    fn in_paris(test: &str) {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", test, "--ignored"])
            .env("TZ", "Europe/Paris")
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success(),
            "{test} with TZ=Europe/Paris:\n{text}"
        );
        // A misspelt name would run nothing and succeed.
        assert!(text.contains("1 passed"), "{text}");
    }

    #[test]
    fn the_next_switch_follows_daylight_saving_time() {
        in_paris("tests::daylight_saving_time_in_paris");
    }

    #[test]
    #[ignore = "run by the_next_switch_follows_daylight_saving_time, with TZ=Europe/Paris"]
    fn daylight_saving_time_in_paris() {
        // Run straight, by `--include-ignored`, it would read the zone of the machine.
        if std::env::var("TZ").as_deref() != Ok("Europe/Paris") {
            println!("skipped: needs TZ=Europe/Paris, which its parent test gives");
            return;
        }
        let seven = at(7, 0, 0);
        // Saturday 28 March 2026, 20:00 in Paris (19:00 UTC). The clocks go forward that
        // night: 07:00 comes 10 hours later, at 05:00 UTC.
        let evening = 1_774_724_400;
        assert_eq!(TimeOfDay::at(evening).unwrap(), at(20, 0, 0));
        assert_eq!(seven.next_after(evening).unwrap(), 1_774_760_400);
        // Saturday 24 October 2026, 20:00 in Paris (18:00 UTC). The clocks go back that night:
        // 07:00 comes 12 hours later, at 06:00 UTC.
        let evening = 1_792_864_800;
        assert_eq!(TimeOfDay::at(evening).unwrap(), at(20, 0, 0));
        assert_eq!(seven.next_after(evening).unwrap(), 1_792_908_000);
    }

    /// Lot PZ-01: the accent, a preset or the wallpaper's colour, read, written and applied.
    #[test]
    fn the_accent_is_read_written_and_applied() {
        let (config, problems) = AppearanceConfig::parse("[Appearance]\nAccent=blue\n");
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(config.accent, AccentChoice::Preset(Accent::Blue));
        assert_eq!(config.accent_fill(), Some(Accent::Blue.fill()));
        // The default is the green, which leaves the palettes as they are.
        let (config, _) = AppearanceConfig::parse("");
        assert_eq!(config.accent, AccentChoice::Preset(Accent::Green));
        assert_eq!(config.accent_fill(), None);
        // The wallpaper's colour, or the green while Control Room has not drawn it yet.
        let text = "[Appearance]\nAccent=wallpaper\nAccentColor=#e89cc4\n";
        let (config, problems) = AppearanceConfig::parse(text);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(config.accent_fill(), Some(Accent::Pink.fill()));
        let (config, _) = AppearanceConfig::parse("[Appearance]\nAccent=wallpaper\n");
        assert_eq!(config.accent_fill(), None);
        // What cannot be read is said, and the default kept.
        let (config, problems) =
            AppearanceConfig::parse("[Appearance]\nAccent=teal\nAccentColor=#12345\n");
        assert_eq!(config.accent, AccentChoice::default());
        assert_eq!(config.wallpaper_accent, None);
        let keys: Vec<_> = problems.iter().map(|p| p.key).collect();
        assert_eq!(keys, [ACCENT, ACCENT_COLOR]);
        assert_eq!(Rgb::parse("#+12345"), None);
        // Written as one key; the wallpaper's colour stays when another is chosen.
        let mut config = AppearanceConfig {
            accent: AccentChoice::Preset(Accent::Orange),
            ..AppearanceConfig::default()
        };
        assert_eq!(config.write_into(""), "[Appearance]\nAccent=orange\n");
        config.accent = AccentChoice::Wallpaper;
        config.wallpaper_accent = Some(Rgb([0xEE, 0xA8, 0x6A]));
        let text = config.write_into("[Appearance]\nAccent=orange\n");
        assert_eq!(
            text,
            "[Appearance]\nAccent=wallpaper\nAccentColor=#EEA86A\n"
        );
        config.accent = AccentChoice::Preset(Accent::Green);
        assert_eq!(
            config.write_into(&text),
            "[Appearance]\nAccent=green\nAccentColor=#EEA86A\n"
        );
    }

    /// Lot PZ-08: a minimized window into its icon or shrunk, read, refused when wrong,
    /// written back.
    #[test]
    fn the_minimize_effect_is_read_written_and_applied() {
        let (config, problems) = AppearanceConfig::parse("[Appearance]\nMinimizeEffect=scale\n");
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(config.look.minimize, MinimizeEffect::Scale);
        let written = config.write_into("[Appearance]\n");
        assert_eq!(written, "[Appearance]\nMinimizeEffect=scale\n");
        let (wrong, problems) = AppearanceConfig::parse("[Appearance]\nMinimizeEffect=lamp\n");
        assert_eq!(wrong.look.minimize, MinimizeEffect::IntoIcon);
        assert_eq!(problems.len(), 1);
        // Applied, `minimize_into_icon` says it to the compositor: not called here, where the
        // other tests read the process's look at the same time.
        assert_eq!(Look::default().minimize, MinimizeEffect::IntoIcon);
    }

    /// Lot PZ-05: the look of the windows, read, refused when wrong, written back.
    #[test]
    fn the_look_of_the_windows_is_read_and_written() {
        let text = "[Appearance]\nWindowCorners=small\nGlass=frosted\nBlur=strong\nAnimationSpeed=slow\nFocusFollowsPointer=true\n";
        let (config, problems) = AppearanceConfig::parse(text);
        assert!(problems.is_empty(), "{problems:?}");
        let look = Look {
            corners: Corners::Small,
            glass: Glass::Frosted,
            blur: BlurStrength::Strong,
            speed: Speed::Slow,
            focus_follows_pointer: true,
            minimize: MinimizeEffect::default(),
        };
        assert_eq!(config.look, look);
        assert_eq!(AppearanceConfig::parse(&config.write_into("")).0.look, look);
        // The defaults: the desktop as designed, nothing written.
        assert_eq!(
            AppearanceConfig::default().write_into("[Appearance]\n"),
            "[Appearance]\n"
        );
        assert_eq!(
            Corners::default().radius(),
            sherlock_ui::metrics::WINDOW_RADIUS
        );
        let (config, problems) = AppearanceConfig::parse(
            "[Appearance]\nWindowCorners=oval\nGlass=x\nBlur=0\nAnimationSpeed=warp\nFocusFollowsPointer=1\n",
        );
        assert_eq!(problems.len(), 5);
        assert_eq!(config.look, Look::default());
    }

    /// Lot PZ-06: the text's size and fonts, read, refused when wrong, written back; the
    /// defaults write nothing. Applied in `tests/text.rs`, a process of its own.
    #[test]
    fn the_text_is_read_and_written() {
        let text = "[Appearance]\nTextSize=125\nInterfaceFont=Cantarell\nMonospaceFont=Fira Code\n";
        let (config, problems) = AppearanceConfig::parse(text);
        assert!(problems.is_empty(), "{problems:?}");
        let expected = Text {
            size: TextSize::new(125).unwrap(),
            interface_font: Some("Cantarell".into()),
            monospace_font: Some("Fira Code".into()),
        };
        assert_eq!(config.text, expected);
        assert_eq!(config.text.size.factor(), 1.25);
        assert_eq!(config.write_into("[Appearance]\n"), text);
        assert_eq!(
            AppearanceConfig::parse("[Appearance]\nTextSize=110%\n")
                .0
                .text
                .size
                .percent(),
            110
        );
        // The house fonts by their word, or by nothing.
        let (config, problems) =
            AppearanceConfig::parse("[Appearance]\nInterfaceFont=sherlockos\nMonospaceFont=\n");
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(config.text, Text::default());
        // Back to the defaults: the house words written over the user's choice.
        assert_eq!(
            AppearanceConfig::default().write_into(text),
            "[Appearance]\nTextSize=100\nInterfaceFont=sherlockos\nMonospaceFont=sherlockos\n"
        );
        let (config, problems) = AppearanceConfig::parse(
            "[Appearance]\nTextSize=400\nInterfaceFont=a\u{7}b\nTextSize=big\n",
        );
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert_eq!(config.text, Text::default());
        assert_eq!(
            TextSize::offered().map(TextSize::percent),
            [90, 100, 110, 125, 150]
        );
    }
}
