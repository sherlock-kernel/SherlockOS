//! The colors of the desktop for the applications that draw their own interface: a GTK 3 and
//! GTK 4 theme over the built-in one (or adw-gtk3), the libadwaita named colors, a qt5ct and
//! qt6ct palette and a KDE color scheme, each in a dark and a light variant, all generated from
//! the palettes of sherlock-ui with the accent colour of the appearance file. `install` puts them in the user's folders with a backup of
//! every file it replaces, `apply` switches the session to a theme. See
//! `docs/third-party-theming.md`.

pub mod apply;
pub mod gtk;
pub mod install;
pub mod qt;

use sherlock_ui::color::{Color, Palette, Theme};

/// The palette of a variant with the accent of the appearance file (lot PZ-02): `None`, the
/// green, gives the palette as it is, byte for byte; another fill gives the palette that every
/// shell program shows with it (`Palette::accented`, lot PZ-01).
pub fn palette(theme: Theme, accent: Option<Color>) -> Palette {
    let base = *theme.palette();
    match accent {
        Some(fill) => base.accented(fill, theme),
        None => base,
    }
}

/// Name of the GTK theme of a variant, which is also the folder it goes in.
pub fn gtk_theme_name(theme: Theme) -> &'static str {
    match theme {
        Theme::Dark => "SherlockOS-dark",
        Theme::Light => "SherlockOS-light",
    }
}

/// Name of a variant as the theme pickers of GTK and KDE show it, in French.
pub fn shown_name(theme: Theme) -> &'static str {
    use sherlock_ui::strings::toolkit_theme;
    match theme {
        Theme::Dark => toolkit_theme::DARK,
        Theme::Light => toolkit_theme::LIGHT,
    }
}

/// `shown_name` in English, written as `Name[en]` beside it: a picker in English shows it.
pub fn shown_name_en(theme: Theme) -> &'static str {
    use sherlock_ui::strings::toolkit_theme;
    match theme {
        Theme::Dark => toolkit_theme::DARK_EN,
        Theme::Light => toolkit_theme::LIGHT_EN,
    }
}

/// Short name of a variant in file names.
pub fn variant(theme: Theme) -> &'static str {
    match theme {
        Theme::Dark => "dark",
        Theme::Light => "light",
    }
}

/// The opaque color seen when `color` lies over `below`: the toolkits have no glass, and Qt
/// and KDE palettes take no opacity.
pub fn flat(color: Color, below: Color) -> Color {
    let c = color.over(below);
    Color::rgb(c.r, c.g, c.b)
}

/// CSS form: `#RRGGBB` when opaque, `rgba(r, g, b, a)` otherwise.
pub fn css(c: Color) -> String {
    if c.a >= 1.0 {
        format!("#{:02X}{:02X}{:02X}", c.r, c.g, c.b)
    } else {
        format!("rgba({}, {}, {}, {})", c.r, c.g, c.b, round(c.a))
    }
}

/// An opacity with at most three decimals, as written in CSS.
fn round(a: f32) -> f32 {
    (a * 1000.0).round() / 1000.0
}

/// Background of popovers, menus and tooltips: the glass of the menus laid on the window.
pub fn popover(p: &Palette) -> Color {
    flat(p.menu_glass, p.window)
}

/// Background of the selected row, laid on the window.
pub fn selection(p: &Palette) -> Color {
    flat(p.selected_row, p.window)
}
