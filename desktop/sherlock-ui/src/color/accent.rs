//! The accent colour (lot PZ-01): the green of the fills, the controls, the selection and the
//! focus ring, chosen among eight colours or taken from the wallpaper, in every program of the
//! desktop at once.
//!
//! The green, the default, is the palettes as they were: nothing moves for whoever keeps it.
//! Another colour gives each palette its accent roles again (`Palette::accented`), and the
//! palettes of every step of the theme fade are built once per colour, then kept for the life
//! of the process in one of `SLOTS` places, so that `palette()` stays a load and an index.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::{Color, DEEPEST, MIX_STEPS, Palette, TEXT_PRIMARY, Theme};

/// The colours offered, in the order of the rainbow, as on macOS; graphite last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Accent {
    /// The green of Sherlock's scarf, the identity's: the default.
    #[default]
    Green,
    Blue,
    Purple,
    Pink,
    Red,
    Orange,
    Yellow,
    Graphite,
}

impl Accent {
    pub const ALL: [Self; 8] = [
        Self::Green,
        Self::Blue,
        Self::Purple,
        Self::Pink,
        Self::Red,
        Self::Orange,
        Self::Yellow,
        Self::Graphite,
    ];

    /// The word of the appearance file.
    pub fn key(self) -> &'static str {
        match self {
            Self::Green => "green",
            Self::Blue => "blue",
            Self::Purple => "purple",
            Self::Pink => "pink",
            Self::Red => "red",
            Self::Orange => "orange",
            Self::Yellow => "yellow",
            Self::Graphite => "graphite",
        }
    }

    /// The colour as a fill in the dark theme: as light as the scarf's green, so that the
    /// night blue of a text on it reads at 4.5 to 1 at least (`tests`).
    pub const fn fill(self) -> Color {
        match self {
            Self::Green => super::ACCENT,
            Self::Blue => Color::rgb(0x7F, 0xB2, 0xE5),
            Self::Purple => Color::rgb(0xB4, 0x9C, 0xE0),
            Self::Pink => Color::rgb(0xE8, 0x9C, 0xC4),
            Self::Red => Color::rgb(0xEC, 0x8E, 0x86),
            Self::Orange => Color::rgb(0xEE, 0xA8, 0x6A),
            Self::Yellow => Color::rgb(0xE6, 0xC8, 0x62),
            Self::Graphite => Color::rgb(0xA4, 0xAE, 0xBC),
        }
    }
}

/// Distinct colours one process can take in its life before it keeps the green: eight
/// presets and as many wallpapers as anyone tries in a session.
const SLOTS: usize = 64;

/// The palettes of one accent, at every step of the fade, plain, opaque and contrasted.
struct Accented {
    fill: [u8; 3],
    plain: Vec<Palette>,
    opaque: Vec<Palette>,
    contrasted: Vec<Palette>,
    frosted: Vec<Palette>,
}

impl Accented {
    fn new(fill: Color) -> Self {
        let dark = Palette::DARK.accented(fill, Theme::Dark);
        let light = Palette::LIGHT.accented(fill, Theme::Light);
        let plain: Vec<Palette> = (0..=MIX_STEPS)
            .map(|s| dark.mix(&light, f32::from(s) / f32::from(MIX_STEPS)))
            .collect();
        let opaque = plain.iter().map(Palette::opaque).collect();
        let contrasted = plain.iter().map(Palette::contrasted).collect();
        let frosted = plain.iter().map(Palette::frosted).collect();
        Self {
            fill: [fill.r, fill.g, fill.b],
            plain,
            opaque,
            contrasted,
            frosted,
        }
    }
}

static PLACES: [OnceLock<Accented>; SLOTS] = [const { OnceLock::new() }; SLOTS];
/// 0: the green, the palettes as they are; `n`: the accent in `PLACES[n - 1]`.
static CURRENT: AtomicUsize = AtomicUsize::new(0);

/// Makes `fill` the accent of the whole process, `None` for the green. The program then
/// redraws: every component reads `palette()`. Past `SLOTS` colours in one process, the
/// green stays (and the log says so): never a process that grows with each try.
pub fn set_accent(fill: Option<Color>) {
    let Some(fill) = fill.filter(|f| [f.r, f.g, f.b] != rgb(super::ACCENT)) else {
        CURRENT.store(0, Ordering::Relaxed);
        return;
    };
    match place(fill) {
        Some(n) => CURRENT.store(n, Ordering::Relaxed),
        None => {
            tracing::warn!("too many accent colours in one process: the green stays");
            CURRENT.store(0, Ordering::Relaxed);
        }
    }
}

/// The place of the palettes of `fill`, built the first time: its number, from 1.
fn place(fill: Color) -> Option<usize> {
    let fill = Color { a: 1.0, ..fill };
    PLACES.iter().enumerate().find_map(|(i, place)| {
        let taken = place.get_or_init(|| Accented::new(fill));
        (taken.fill == rgb(fill)).then_some(i + 1)
    })
}

/// The accent shown, `None` for the green.
pub fn accent() -> Option<Color> {
    let [r, g, b] = accented()?.fill;
    Some(Color::rgb(r, g, b))
}

fn rgb(c: Color) -> [u8; 3] {
    [c.r, c.g, c.b]
}

fn accented() -> Option<&'static Accented> {
    match CURRENT.load(Ordering::Relaxed) {
        0 => None,
        n => PLACES.get(n - 1)?.get(),
    }
}

/// The palette of the accent shown at `step`, `None` for the green.
pub(super) fn palette_at(
    step: u8,
    opaque: bool,
    contrasted: bool,
    frosted: bool,
) -> Option<&'static Palette> {
    let set = accented()?;
    let steps = match (contrasted, opaque, frosted) {
        (true, _, _) => &set.contrasted,
        (false, true, _) => &set.opaque,
        (false, false, true) => &set.frosted,
        (false, false, false) => &set.plain,
    };
    steps.get(usize::from(step.min(MIX_STEPS)))
}

/// Night blue toward which a colour is darkened to be read on the light theme.
const NAVY: Color = Color::rgb(0x14, 0x23, 0x3B);

/// What an accent text needs on its worst background, as the light texts of the table.
const LEGIBLE: f32 = 4.5;

impl Palette {
    /// This palette with `fill` as its accent, in `theme`: the fills, the controls, the soft
    /// badges, the selection and the focus ring take it. In the light theme, what the accent
    /// colours as a text or a thin line is the fill darkened toward the night blue until it
    /// reads at 4.5 to 1 on every surface it is drawn on. The logo's ring keeps the scarf's
    /// green: it is the mark, not a setting.
    pub fn accented(&self, fill: Color, theme: Theme) -> Self {
        let fill = Color { a: 1.0, ..fill };
        let alpha = |a: f32| Color { a, ..fill };
        let hover = fill.mix(TEXT_PRIMARY, 0.18);
        let pressed = fill.mix(DEEPEST, 0.14);
        let (ink, ink_hover, ink_pressed) = match theme {
            Theme::Dark => (fill, hover, pressed),
            Theme::Light => {
                let ink = self.legible(fill);
                (ink, ink.mix(NAVY, 0.14), ink.mix(NAVY, 0.26))
            }
        };
        Self {
            accent: fill,
            accent_text: ink,
            accent_hover: hover,
            accent_pressed: pressed,
            accent_control: ink,
            accent_control_hover: ink_hover,
            accent_control_pressed: ink_pressed,
            accent_soft: alpha(super::ACCENT_SOFT.a),
            accent_border: alpha(super::ACCENT_BORDER.a),
            active_entry: alpha(super::ACTIVE_ENTRY.a),
            selected_row: alpha(super::SELECTED_ROW.a),
            focus_ring: ink,
            ..*self
        }
    }

    /// `fill`, darkened toward the night blue just enough to read at `LEGIBLE` on the
    /// surfaces of this palette, and on its own soft badge over the title bar.
    fn legible(&self, fill: Color) -> Color {
        let white = Color::rgb(0xFF, 0xFF, 0xFF);
        let badge = Color {
            a: super::ACCENT_SOFT.a,
            ..fill
        };
        let grounds = [
            self.window.over(white),
            self.card.over(white),
            self.sidebar.over(white),
            self.title_bar.over(white),
            self.deepest.over(white),
            self.desktop.over(white),
            badge.over(self.title_bar.over(white)),
        ];
        let worst = |c: Color| {
            grounds
                .iter()
                .map(|g| c.contrast(*g))
                .fold(f32::INFINITY, f32::min)
        };
        (0..=100)
            .map(|i| fill.mix(NAVY, i as f32 / 100.0))
            .find(|c| worst(*c) >= LEGIBLE)
            .unwrap_or(NAVY)
    }
}

/// The accent of a picture (the wallpaper), from its pixels, RGBA row by row: the hue that
/// holds the most colour, weighted by how vivid each pixel is, made as light and as vivid as
/// the presets so that it reads as they do. A picture with almost no colour gives graphite.
pub fn from_pixels(rgba: &[u8]) -> Color {
    const BINS: usize = 36;
    let pixels = rgba.len() / 4;
    // Some four thousand pixels are enough to find a hue, whatever the size of the picture.
    let stride = (pixels / 4096).max(1);
    let mut weights = [0.0f32; BINS];
    let mut vectors = [(0.0f32, 0.0f32); BINS];
    let mut total = 0.0f32;
    for pixel in rgba.as_chunks::<4>().0.iter().step_by(stride) {
        let [r, g, b] = [pixel[0], pixel[1], pixel[2]].map(|c| f32::from(c) / 255.0);
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let chroma = max - min;
        total += 1.0;
        // Black, white and greys carry no hue.
        if chroma < 0.08 || max < 0.12 {
            continue;
        }
        let hue = hue_of(r, g, b, max, chroma);
        // Vivid and bright counts most: a dark blue sky behind a lit subject is a background.
        let weight = chroma * chroma * max;
        let bin = ((hue / 360.0 * BINS as f32) as usize).min(BINS - 1);
        weights[bin] += weight;
        let angle = hue.to_radians();
        vectors[bin].0 += angle.cos() * weight;
        vectors[bin].1 += angle.sin() * weight;
    }
    let coloured: f32 = weights.iter().sum();
    if total == 0.0 || coloured / total < 0.004 {
        return Accent::Graphite.fill();
    }
    // The strongest hue with its two neighbours, so that a hue astride two bins counts whole.
    let around = |i: usize| [(i + BINS - 1) % BINS, i, (i + 1) % BINS];
    let best = (0..BINS)
        .max_by(|a, b| {
            let sum = |i: usize| around(i).iter().map(|j| weights[*j]).sum::<f32>();
            sum(*a).total_cmp(&sum(*b))
        })
        .unwrap_or(0);
    let (x, y) = around(best).iter().fold((0.0, 0.0), |(x, y), j| {
        (x + vectors[*j].0, y + vectors[*j].1)
    });
    let hue = y.atan2(x).to_degrees().rem_euclid(360.0);
    readable(hsl(hue, 0.58, 0.70))
}

/// `c`, made lighter until a night blue text reads on it at 4.5 to 1, as on the presets.
fn readable(c: Color) -> Color {
    let white = Color::rgb(0xFF, 0xFF, 0xFF);
    (0..=100)
        .map(|i| c.mix(white, i as f32 / 100.0))
        .find(|c| DEEPEST.contrast(*c) >= LEGIBLE)
        .unwrap_or(white)
}

fn hue_of(r: f32, g: f32, b: f32, max: f32, chroma: f32) -> f32 {
    let h = if max == r {
        ((g - b) / chroma).rem_euclid(6.0)
    } else if max == g {
        (b - r) / chroma + 2.0
    } else {
        (r - g) / chroma + 4.0
    };
    h * 60.0
}

/// The sRGB colour of a hue (degrees), a saturation and a lightness, each from 0 to 1.
fn hsl(hue: f32, saturation: f32, lightness: f32) -> Color {
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let h = hue.rem_euclid(360.0) / 60.0;
    let x = chroma * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (chroma, x, 0.0),
        1 => (x, chroma, 0.0),
        2 => (0.0, chroma, x),
        3 => (0.0, x, chroma),
        4 => (x, 0.0, chroma),
        _ => (chroma, 0.0, x),
    };
    let m = lightness - chroma / 2.0;
    let channel = |c: f32| ((c + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    Color::rgb(channel(r), channel(g), channel(b))
}

/// The hue of a colour in degrees, `None` for a grey: what tells two accents apart in tests.
pub fn hue(c: Color) -> Option<f32> {
    let [r, g, b] = [c.r, c.g, c.b].map(|v| f32::from(v) / 255.0);
    let max = r.max(g).max(b);
    let chroma = max - r.min(g).min(b);
    (chroma > 0.02).then(|| hue_of(r, g, b, max, chroma))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_night_blue_text_reads_on_every_accent() {
        for accent in Accent::ALL {
            let fill = accent.fill();
            let ratio = Palette::DARK.text_on_accent.contrast(fill);
            assert!(ratio >= LEGIBLE, "{accent:?}: {ratio}");
        }
    }

    #[test]
    fn the_light_accent_texts_read_on_the_light_surfaces() {
        for accent in Accent::ALL {
            let light = Palette::LIGHT.accented(accent.fill(), Theme::Light);
            for ground in [light.window, light.card, light.sidebar, light.title_bar] {
                let ratio = light.accent_text.contrast(ground);
                assert!(ratio >= LEGIBLE, "{accent:?} on {ground:?}: {ratio}");
                assert!(light.focus_ring.contrast(ground) >= 3.0, "{accent:?}");
                assert!(light.accent_control.contrast(ground) >= 3.0, "{accent:?}");
            }
            // The dark theme takes the fill as it is: pastel on night blue.
            let dark = Palette::DARK.accented(accent.fill(), Theme::Dark);
            assert!(
                dark.accent_text.contrast(dark.window) >= LEGIBLE,
                "{accent:?}"
            );
        }
    }

    #[test]
    fn the_green_leaves_the_palettes_as_they_were() {
        // The default keeps today's look: no palette of an accent at all.
        set_accent(Some(Accent::Green.fill()));
        assert_eq!(accent(), None);
        assert!(palette_at(0, false, false, false).is_none());
    }

    #[test]
    fn another_accent_colours_the_fills_the_selection_and_the_focus() {
        let blue = Accent::Blue.fill();
        let dark = Palette::DARK.accented(blue, Theme::Dark);
        assert_eq!(dark.accent, blue);
        assert_eq!(dark.accent_control, blue);
        assert_eq!(dark.focus_ring, blue);
        assert_eq!(rgb(dark.selected_row), rgb(blue));
        assert_eq!(rgb(dark.accent_soft), rgb(blue));
        // The mark keeps its green, the rest of the palette does not move.
        assert_eq!(dark.logo_ring, Palette::DARK.logo_ring);
        assert_eq!(dark.window, Palette::DARK.window);
        assert_eq!(dark.salmon, Palette::DARK.salmon);
    }

    #[test]
    fn the_palettes_of_an_accent_are_built_once_and_kept() {
        // Without making it the process's: the other tests read the palette meanwhile.
        let purple = Accent::Purple.fill();
        let first = place(purple).unwrap();
        assert_eq!(place(purple), Some(first));
        assert_ne!(place(Accent::Pink.fill()), Some(first));
        let set = PLACES[first - 1].get().unwrap();
        assert_eq!(set.plain.len(), usize::from(MIX_STEPS) + 1);
        let light = &set.plain[usize::from(MIX_STEPS)];
        assert_eq!(
            light.accent_text,
            Palette::LIGHT.accented(purple, Theme::Light).accent_text
        );
        assert_eq!(set.plain[0].accent, purple);
        assert_eq!(set.opaque[0].glass, set.plain[0].opaque().glass);
    }

    fn picture(colours: &[([u8; 3], usize)]) -> Vec<u8> {
        colours
            .iter()
            .flat_map(|(c, n)| std::iter::repeat_n([c[0], c[1], c[2], 255], *n))
            .flatten()
            .collect()
    }

    #[test]
    fn a_wallpaper_gives_the_hue_that_holds_the_most_colour() {
        // A night sky with a blue glow: the blue, not the black that fills most of it.
        let sky = picture(&[([0x05, 0x08, 0x10], 9000), ([0x20, 0x60, 0xD0], 1000)]);
        let accent = from_pixels(&sky);
        let h = hue(accent).unwrap();
        assert!((205.0..=230.0).contains(&h), "{h}");
        assert!(DEEPEST.contrast(accent) >= LEGIBLE);
        // A sunset: orange wins over a little purple.
        let sunset = picture(&[([0xE0, 0x70, 0x20], 3000), ([0x60, 0x30, 0x90], 500)]);
        let h = hue(from_pixels(&sunset)).unwrap();
        assert!((15.0..=35.0).contains(&h), "{h}");
        // A red astride the turn of the circle stays red.
        let red = picture(&[([0xD0, 0x20, 0x30], 500), ([0xD0, 0x30, 0x20], 500)]);
        let h = hue(from_pixels(&red)).unwrap();
        assert!(!(15.0..=345.0).contains(&h), "{h}");
    }

    #[test]
    fn a_grey_wallpaper_gives_graphite() {
        let grey = picture(&[([0x80, 0x80, 0x80], 5000), ([0x20, 0x20, 0x20], 5000)]);
        assert_eq!(from_pixels(&grey), Accent::Graphite.fill());
        assert_eq!(from_pixels(&[]), Accent::Graphite.fill());
    }

    /// Lot PZ-05: « Givré » takes every glass half way to opaque, its colour kept, and
    /// nothing else; the accented palettes have their frosted steps too.
    #[test]
    fn frosted_glass_is_half_way_to_opaque() {
        for palette in [Palette::DARK, Palette::LIGHT] {
            let frosted = palette.frosted();
            for (glass, frost) in [
                (palette.glass, frosted.glass),
                (palette.menu_glass, frosted.menu_glass),
                (palette.dock_glass, frosted.dock_glass),
                (palette.top_bar_glass, frosted.top_bar_glass),
            ] {
                assert!((frost.a - (glass.a + 1.0) / 2.0).abs() < 1e-6);
                assert_eq!((frost.r, frost.g, frost.b), (glass.r, glass.g, glass.b));
            }
            assert_eq!(frosted.window, palette.window);
            assert_eq!(frosted.accent, palette.accent);
        }
        let set = Accented::new(Accent::Blue.fill());
        assert_eq!(set.frosted.len(), set.plain.len());
        assert_eq!(set.frosted[0], set.plain[0].frosted());
    }
}
