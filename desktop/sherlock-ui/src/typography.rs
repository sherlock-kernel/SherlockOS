//! Fonts and text sizes. The three fonts are embedded, under the OFL license: see `fonts/`
//! and `docs/sherlock-ui.md`.
//!
//! The constants are the sizes and families as designed, at a text size of 100 %. What a
//! program draws reads the functions of the same names in lower case (`ui_size()`, `ui()`…):
//! they follow the text size and the fonts chosen on Control Room's « Apparence » (lot PZ-06),
//! which `appearance-config` applies to the whole process (`set_scale`, `set_interface_family`,
//! `set_monospace_family`) as it does the accent. At the defaults they give the constants,
//! bit for bit.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, RwLock};

/// Interface family: Inter, variable version (internal name "Inter Variable").
pub const UI_FAMILY: &str = "Inter Variable";
/// Title family.
pub const TITLE_FAMILY: &str = "Space Grotesk";
/// Family of code and the terminal.
pub const CODE_FAMILY: &str = "JetBrains Mono";

/// Font files, to load at the start of each program.
pub const FONTS: [&[u8]; 3] = [
    include_bytes!("../fonts/InterVariable.ttf"),
    include_bytes!("../fonts/SpaceGrotesk-Variable.ttf"),
    include_bytes!("../fonts/JetBrainsMono-Regular.ttf"),
];

/// The other faces of JetBrains Mono, version 2.304 as the regular: medium for the commands of
/// the terminal's blocks, bold and italic for what programs write in them, so that a bold cell
/// keeps the grid (lot T-02). Loaded by the terminal only.
pub const CODE_FACES: [&[u8]; 4] = [
    include_bytes!("../fonts/JetBrainsMono-Medium.ttf"),
    include_bytes!("../fonts/JetBrainsMono-Bold.ttf"),
    include_bytes!("../fonts/JetBrainsMono-Italic.ttf"),
    include_bytes!("../fonts/JetBrainsMono-BoldItalic.ttf"),
];

/// Interface text.
pub const UI_SIZE: f32 = 13.0;
/// Interface text on the system screens, from 14 to 15.
pub const SYSTEM_SIZE: f32 = 15.0;
/// Shortcuts, short descriptions.
pub const SMALL_SIZE: f32 = 12.0;
/// Description under a card title.
pub const DESCRIPTION_SIZE: f32 = 12.5;
/// Card title, page subtitle.
pub const CARD_TITLE_SIZE: f32 = 15.0;
/// Titles in Space Grotesk: small, page, large system screen. The range goes from 17 to 44.
pub const TITLE_SMALL_SIZE: f32 = 17.0;
pub const TITLE_SIZE: f32 = 26.0;
pub const TITLE_LARGE_SIZE: f32 = 44.0;
/// Code and terminal, from 12 to 12.5, on a line height of 20.
pub const CODE_SIZE: f32 = 12.5;
pub const CODE_LINE_HEIGHT: f32 = 20.0;
/// Code in a narrow panel: file preview, branch badge.
pub const CODE_SMALL_SIZE: f32 = 12.0;
/// Column headers of a listing and status badges, uppercase for the former.
pub const COLUMN_HEADER_SIZE: f32 = 11.5;
pub const BADGE_SIZE: f32 = 11.5;
/// Section label, from 11 to 11.5, in uppercase.
pub const SECTION_LABEL_SIZE: f32 = 11.0;
/// Letter spacing of the section label, as a share of the size. iced 0.14 cannot apply it:
/// see the known gap in `docs/sherlock-ui.md`.
pub const SECTION_LABEL_TRACKING: f32 = 0.06;
/// Average advance of a character of Inter at the interface size, to estimate how much of
/// a name fits in a column without shaping it.
pub const UI_CHAR_WIDTH: f32 = 7.2;
/// Line height of body text, as a share of the size.
pub const LINE_HEIGHT: f32 = 1.4;

/// Weights in use: regular, medium (setting label), semibold (titles, labels).
pub const WEIGHT_REGULAR: u16 = 400;
pub const WEIGHT_MEDIUM: u16 = 500;
pub const WEIGHT_SEMIBOLD: u16 = 600;

#[cfg(feature = "iced")]
pub use fonts::*;

#[cfg(feature = "iced")]
mod fonts {
    use iced::Font;
    use iced::font::{Family, Weight};

    const fn font(family: &'static str, weight: Weight) -> Font {
        Font {
            family: Family::Name(family),
            weight,
            ..Font::DEFAULT
        }
    }

    /// Interface, regular weight, as designed. What draws reads `ui()`.
    pub const UI: Font = font(super::UI_FAMILY, Weight::Normal);
    /// Interface, medium weight.
    pub const UI_MEDIUM: Font = font(super::UI_FAMILY, Weight::Medium);
    /// Interface, semibold.
    pub const UI_SEMIBOLD: Font = font(super::UI_FAMILY, Weight::Semibold);
    /// Titles, semibold.
    pub const TITLE: Font = font(super::TITLE_FAMILY, Weight::Semibold);
    /// Code.
    pub const CODE: Font = font(super::CODE_FAMILY, Weight::Normal);
    /// Code, medium and bold (`CODE_FACES`).
    pub const CODE_MEDIUM: Font = font(super::CODE_FAMILY, Weight::Medium);
    pub const CODE_BOLD: Font = font(super::CODE_FAMILY, Weight::Bold);

    /// The interface, regular weight, in the family of the moment (lot PZ-06).
    pub fn ui() -> Font {
        font(super::interface_family(), Weight::Normal)
    }
    /// The interface, medium weight, in the family of the moment.
    pub fn ui_medium() -> Font {
        font(super::interface_family(), Weight::Medium)
    }
    /// The interface, semibold, in the family of the moment.
    pub fn ui_semibold() -> Font {
        font(super::interface_family(), Weight::Semibold)
    }
    /// Titles, semibold, in the family of the moment.
    pub fn title() -> Font {
        font(super::title_family(), Weight::Semibold)
    }
    /// Code, in the family of the moment.
    pub fn code() -> Font {
        font(super::code_family(), Weight::Normal)
    }
    /// Code, medium, in the family of the moment.
    pub fn code_medium() -> Font {
        font(super::code_family(), Weight::Medium)
    }
    /// Code, bold, in the family of the moment.
    pub fn code_bold() -> Font {
        font(super::code_family(), Weight::Bold)
    }
    /// The families of the installed fonts the text engine draws with, sorted and each once:
    /// the proportional ones and the monospaced ones, to choose on « Apparence » (lot PZ-06).
    /// The house families, and the fonts of icons and emoji, are left out. Read from iced's
    /// font database, which loads the system's fonts at its start: a font installed later
    /// shows at the next start of the program.
    pub fn installed_families() -> (Vec<String>, Vec<String>) {
        let mut system = iced_renderer::graphics::text::font_system()
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let faces = system
            .raw()
            .db()
            .faces()
            .filter_map(|face| Some((face.families.first()?.0.clone(), face.monospaced)))
            .collect::<Vec<_>>();
        drop(system);
        families_of(faces)
    }

    /// `installed_families` from the faces' family names and whether each is monospaced. A
    /// family with monospaced faces and others is offered in both lists.
    pub fn families_of(faces: Vec<(String, bool)>) -> (Vec<String>, Vec<String>) {
        let house = [
            super::UI_FAMILY,
            super::TITLE_FAMILY,
            super::CODE_FAMILY,
            "Inter",
        ];
        let symbols = ["Emoji", "Icons", "Symbol", "Awesome", "Glyphs", "Iced"];
        let (mut proportional, mut monospaced) = (Vec::new(), Vec::new());
        for (family, mono) in faces {
            if house.contains(&family.as_str())
                || symbols.iter().any(|s| family.contains(s))
                || family.starts_with('.')
                || family.is_empty()
            {
                continue;
            }
            if mono {
                monospaced.push(family);
            } else {
                proportional.push(family);
            }
        }
        for list in [&mut proportional, &mut monospaced] {
            list.sort_by_key(|f| f.to_lowercase());
            list.dedup();
        }
        (proportional, monospaced)
    }

    /// The advance of a glyph of the monospace family of the moment, in em: what a grid of
    /// cells is laid on (the terminal, lot PZ-06). JetBrains Mono's, 0.6, for the house one;
    /// another family is measured once, with iced's text engine, at each change of the fonts.
    pub fn code_advance() -> f32 {
        static MEASURED: std::sync::Mutex<Option<(u64, f32)>> = std::sync::Mutex::new(None);
        const HOUSE: f32 = 0.6;
        let Some(family) = super::chosen_monospace_family() else {
            return HOUSE;
        };
        let generation = super::generation();
        let mut measured = MEASURED
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((at, advance)) = *measured
            && at == generation
        {
            return advance;
        }
        let advance = advance_of(family).unwrap_or(HOUSE);
        *measured = Some((generation, advance));
        advance
    }

    /// The advance of `family`'s « M », in em, as iced's text engine shapes it.
    pub fn advance_of(family: &str) -> Option<f32> {
        use iced_renderer::graphics::text::cosmic_text as ct;
        const EM: f32 = 1000.0;
        const RUN: usize = 10;
        let mut system = iced_renderer::graphics::text::font_system()
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let raw = system.raw();
        let mut buffer = ct::Buffer::new(raw, ct::Metrics::new(EM, EM));
        let attrs = ct::Attrs::new().family(ct::Family::Name(family));
        buffer.set_text(raw, &"M".repeat(RUN), &attrs, ct::Shaping::Advanced, None);
        buffer.shape_until_scroll(raw, false);
        let width = buffer.layout_runs().next()?.line_w;
        (width > 0.0).then(|| width / EM / RUN as f32)
    }
}

const _: () = {
    assert!(TITLE_SMALL_SIZE >= 17.0 && TITLE_LARGE_SIZE <= 44.0);
    assert!(CODE_SIZE >= 12.0 && CODE_SIZE <= 12.5);
    assert!(CODE_SMALL_SIZE >= 12.0 && CODE_SMALL_SIZE <= CODE_SIZE);
    assert!(SECTION_LABEL_SIZE >= 11.0 && SECTION_LABEL_SIZE <= 11.5);
    assert!(SYSTEM_SIZE >= 14.0 && SYSTEM_SIZE <= 15.0);
};

// The text size and fonts of the moment (lot PZ-06).

/// The text sizes offered on « Apparence », in percent, as macOS, GNOME and Windows offer them.
pub const SCALES: [u16; 5] = [90, 100, 110, 125, 150];
/// The bounds of the text size a settings file may give, in percent.
pub const MIN_SCALE: u16 = 75;
pub const MAX_SCALE: u16 = 200;

/// The factor of every text size, as the bits of an `f32`.
static SCALE: AtomicU32 = AtomicU32::new(1.0_f32.to_bits());
/// Counts the changes of the text size and of the fonts: what keeps measured text (a grid's
/// cell, a cache of glyphs) measures it again when it moved.
static GENERATION: AtomicU64 = AtomicU64::new(0);
/// The interface and monospace families chosen, `None` for the house ones.
static INTERFACE: RwLock<Option<&'static str>> = RwLock::new(None);
static MONOSPACE: RwLock<Option<&'static str>> = RwLock::new(None);

/// Sets the factor of every text size for the whole process, 1 for the sizes as designed;
/// kept within `MIN_SCALE` and `MAX_SCALE`, and 1 for what is not a number.
pub fn set_scale(scale: f32) {
    let scale = if scale.is_finite() {
        scale.clamp(f32::from(MIN_SCALE) / 100.0, f32::from(MAX_SCALE) / 100.0)
    } else {
        1.0
    };
    if SCALE.swap(scale.to_bits(), Ordering::Relaxed) != scale.to_bits() {
        GENERATION.fetch_add(1, Ordering::Relaxed);
    }
}

/// The factor of every text size of the moment: 1 unless the appearance file says otherwise.
pub fn scale() -> f32 {
    f32::from_bits(SCALE.load(Ordering::Relaxed))
}

/// `size`, a size as designed, at the text size of the moment. A measure that holds text
/// (a line, a row's height, a column's width) is scaled with it, so that the text keeps room.
pub fn scaled(size: f32) -> f32 {
    let scale = scale();
    if scale == 1.0 { size } else { size * scale }
}

/// The number of changes of the text size and fonts since the start of the process.
pub fn generation() -> u64 {
    GENERATION.load(Ordering::Relaxed)
}

/// Sets the interface family for the whole process, `None` for Inter, the house one. Titles
/// take it too: the interface then reads as one font, as on GNOME and Plasma.
pub fn set_interface_family(family: Option<&str>) {
    set_family(&INTERFACE, family, UI_FAMILY);
}

/// Sets the family of code and the terminal for the whole process, `None` for JetBrains Mono.
pub fn set_monospace_family(family: Option<&str>) {
    set_family(&MONOSPACE, family, CODE_FAMILY);
}

fn set_family(slot: &RwLock<Option<&'static str>>, family: Option<&str>, house: &str) {
    let family = family
        .map(str::trim)
        .filter(|f| !f.is_empty() && *f != house)
        .map(intern);
    let mut now = slot
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if *now != family {
        *now = family;
        GENERATION.fetch_add(1, Ordering::Relaxed);
    }
}

fn family(slot: &RwLock<Option<&'static str>>) -> Option<&'static str> {
    *slot
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A family name that lives as long as the process: a font names its family with a
/// `&'static str`. Each name is kept once, however many times it is chosen again.
fn intern(name: &str) -> &'static str {
    static NAMES: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let mut names = NAMES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(found) = names.iter().find(|n| **n == name) {
        return found;
    }
    let leaked: &'static str = Box::leak(name.to_owned().into_boxed_str());
    names.push(leaked);
    leaked
}

/// The interface family of the moment.
pub fn interface_family() -> &'static str {
    family(&INTERFACE).unwrap_or(UI_FAMILY)
}

/// The family of titles: Space Grotesk with the house interface font, else the interface one.
pub fn title_family() -> &'static str {
    family(&INTERFACE).unwrap_or(TITLE_FAMILY)
}

/// The family of code and the terminal of the moment.
pub fn code_family() -> &'static str {
    family(&MONOSPACE).unwrap_or(CODE_FAMILY)
}

/// The interface family chosen, `None` for the house one.
pub fn chosen_interface_family() -> Option<&'static str> {
    family(&INTERFACE)
}

/// The monospace family chosen, `None` for the house one.
pub fn chosen_monospace_family() -> Option<&'static str> {
    family(&MONOSPACE)
}

/// Each size token at the text size of the moment: `ui_size()` is `UI_SIZE` scaled.
macro_rules! live_sizes {
    ($($(#[$doc:meta])* $live:ident = $token:ident;)*) => {
        $($(#[$doc])* pub fn $live() -> f32 { scaled($token) })*
    };
}

live_sizes! {
    /// `UI_SIZE` at the text size of the moment.
    ui_size = UI_SIZE;
    /// `SYSTEM_SIZE` at the text size of the moment.
    system_size = SYSTEM_SIZE;
    /// `SMALL_SIZE` at the text size of the moment.
    small_size = SMALL_SIZE;
    /// `DESCRIPTION_SIZE` at the text size of the moment.
    description_size = DESCRIPTION_SIZE;
    /// `CARD_TITLE_SIZE` at the text size of the moment.
    card_title_size = CARD_TITLE_SIZE;
    /// `TITLE_SMALL_SIZE` at the text size of the moment.
    title_small_size = TITLE_SMALL_SIZE;
    /// `TITLE_SIZE` at the text size of the moment.
    title_size = TITLE_SIZE;
    /// `TITLE_LARGE_SIZE` at the text size of the moment.
    title_large_size = TITLE_LARGE_SIZE;
    /// `CODE_SIZE` at the text size of the moment.
    code_size = CODE_SIZE;
    /// `CODE_LINE_HEIGHT` at the text size of the moment.
    code_line_height = CODE_LINE_HEIGHT;
    /// `CODE_SMALL_SIZE` at the text size of the moment.
    code_small_size = CODE_SMALL_SIZE;
    /// `COLUMN_HEADER_SIZE` at the text size of the moment.
    column_header_size = COLUMN_HEADER_SIZE;
    /// `BADGE_SIZE` at the text size of the moment.
    badge_size = BADGE_SIZE;
    /// `SECTION_LABEL_SIZE` at the text size of the moment.
    section_label_size = SECTION_LABEL_SIZE;
    /// `UI_CHAR_WIDTH` at the text size of the moment (the advance of the house font: another
    /// family is estimated as Inter).
    ui_char_width = UI_CHAR_WIDTH;
}

/// A text size the text engine takes: cosmic-text panics on a line height of 0, so on a size
/// of 0 (lot Q-32). Not a number gives a pixel too. Here, outside the `iced` feature, for the
/// tokens the compositor reads too (`apps`, lot Q-53).
pub fn at_least_a_pixel(size: f32) -> f32 {
    size.max(1.0)
}
