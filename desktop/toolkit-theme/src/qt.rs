//! Qt and KDE: the palette of qt5ct and qt6ct, their settings file, and a KDE color scheme
//! (`.colors`).

use std::fmt::Write as _;
use std::path::Path;

use sherlock_ui::color::{Color, Theme};

use crate::{flat, popover, selection};

/// Number of roles of `QPalette` in Qt 5 (up to `PlaceholderText`) and in Qt 6 (`Accent`
/// added in 6.6). qt5ct and qt6ct read a palette only when it has exactly as many colors.
pub const QT5_ROLES: usize = 21;
pub const QT6_ROLES: usize = 22;

/// The three groups of a Qt palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Active,
    Inactive,
    Disabled,
}

/// The colors of a group, in the order of `QPalette::ColorRole`: WindowText, Button, Light,
/// Midlight, Dark, Mid, Text, BrightText, ButtonText, Base, Window, Shadow, Highlight,
/// HighlightedText, Link, LinkVisited, AlternateBase, NoRole, ToolTipBase, ToolTipText,
/// PlaceholderText, Accent.
/// `accent` is the fill of the accent colour, `None` for the green (lot PZ-02).
pub fn roles(theme: Theme, accent: Option<Color>, group: Group) -> [Color; QT6_ROLES] {
    let p = &crate::palette(theme, accent);
    let text = if group == Group::Disabled {
        p.text_tertiary
    } else {
        p.text_primary
    };
    let highlight = if group == Group::Disabled {
        flat(p.disabled, p.card)
    } else {
        selection(p)
    };
    [
        text,
        p.card,
        flat(p.chip_hover, p.card),
        flat(p.chip, p.card),
        flat(p.secondary_border, p.window),
        flat(p.border, p.window),
        text,
        p.cream,
        text,
        p.window,
        p.sidebar,
        flat(p.shadow_base, p.window),
        highlight,
        text,
        p.blue_light,
        p.blue_light,
        p.card,
        p.window,
        popover(p),
        p.text_primary,
        p.text_tertiary,
        p.accent,
    ]
}

/// A palette file of qt5ct (`roles` = `QT5_ROLES`) or qt6ct (`QT6_ROLES`).
pub fn qtct_palette(theme: Theme, accent: Option<Color>, roles_count: usize) -> String {
    let line = |group| {
        roles(theme, accent, group)
            .iter()
            .take(roles_count)
            .map(|c| format!("#ff{:02x}{:02x}{:02x}", c.r, c.g, c.b))
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!(
        "[ColorScheme]\nactive_colors={}\ndisabled_colors={}\ninactive_colors={}\n",
        line(Group::Active),
        line(Group::Disabled),
        line(Group::Inactive)
    )
}

/// Key of the settings of qt5ct and qt6ct that names the palette file.
pub const SCHEME_KEY: &str = "color_scheme_path=";

/// The settings file of qt5ct or qt6ct: the palette at `palette`, on the Fusion style, which
/// draws with the palette alone and comes with Qt; the open and save dialogs from the
/// FileChooser portal, as every other toolkit in the session (lot D-55).
pub fn qtct_settings(palette: &Path) -> String {
    format!(
        "[Appearance]\n{SCHEME_KEY}{}\ncustom_palette=true\nstandard_dialogs=xdgdesktopportal\nstyle=Fusion\n",
        palette.display()
    )
}

/// `settings` with its palette at `palette`, every other line kept: what the user set in
/// qt5ct or qt6ct stays. `None` when nothing changes.
pub fn with_palette(settings: &str, palette: &Path) -> Option<String> {
    let wanted = format!("{SCHEME_KEY}{}", palette.display());
    let mut found = false;
    let mut out = String::with_capacity(settings.len());
    for line in settings.lines() {
        if line.starts_with(SCHEME_KEY) && !found {
            found = true;
            out.push_str(&wanted);
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    if !found {
        // No key: it is added to the `[Appearance]` group, made if there is none; every other
        // line (the fonts, the icons, the style the user chose) stays.
        return Some(with_key(settings, &wanted));
    }
    (out != settings).then_some(out)
}

/// Whether `settings` names a palette: without one, `with_palette` adds the key instead of
/// changing it.
pub fn has_palette(settings: &str) -> bool {
    settings.lines().any(|line| line.starts_with(SCHEME_KEY))
}

/// `settings` with `line` first in its `[Appearance]` group, and `custom_palette=true` after it
/// when the group does not say otherwise; a group made at the end when there is none.
fn with_key(settings: &str, line: &str) -> String {
    let lines: Vec<&str> = settings.lines().collect();
    let header = lines.iter().position(|l| l.trim() == "[Appearance]");
    let mut out: Vec<String> = lines.iter().map(|l| (*l).to_owned()).collect();
    match header {
        Some(at) => {
            let end = lines[at + 1..]
                .iter()
                .position(|l| l.trim_start().starts_with('['))
                .map_or(lines.len(), |i| at + 1 + i);
            let custom = lines[at + 1..end]
                .iter()
                .any(|l| l.starts_with("custom_palette="));
            let mut added = vec![line.to_owned()];
            if !custom {
                added.push(String::from("custom_palette=true"));
            }
            out.splice(at + 1..at + 1, added);
        }
        None => {
            if out.last().is_some_and(|l| !l.trim().is_empty()) {
                out.push(String::new());
            }
            out.extend([
                String::from("[Appearance]"),
                line.to_owned(),
                String::from("custom_palette=true"),
            ]);
        }
    }
    out.join("\n") + "\n"
}

/// File name of a KDE color scheme.
pub fn kde_file_name(theme: Theme) -> &'static str {
    match theme {
        Theme::Dark => "SherlockOSDark.colors",
        Theme::Light => "SherlockOSLight.colors",
    }
}

/// A KDE color scheme. Colors are written `r,g,b`: KDE takes no opacity, so veils are laid
/// on the window first.
pub fn kde_colors(theme: Theme, accent: Option<Color>) -> String {
    let p = &crate::palette(theme, accent);
    let complementary = crate::palette(Theme::Dark, accent);
    let mut out = String::new();
    let sets = [
        ("Button", p.card, p.title_bar, p),
        (
            "Complementary",
            complementary.window,
            complementary.card,
            &complementary,
        ),
        ("Header", p.title_bar, p.sidebar, p),
        ("Header][Inactive", p.title_bar, p.sidebar, p),
        ("Selection", selection(p), selection(p), p),
        ("Tooltip", popover(p), popover(p), p),
        ("View", p.window, p.card, p),
        ("Window", p.sidebar, p.card, p),
    ];
    for (name, background, alternate, q) in sets {
        let _ = writeln!(out, "[Colors:{name}]");
        let entries = [
            ("BackgroundAlternate", alternate),
            ("BackgroundNormal", background),
            ("DecorationFocus", q.focus_ring),
            ("DecorationHover", q.blue_bright),
            ("ForegroundActive", q.accent_text),
            ("ForegroundInactive", q.text_tertiary),
            ("ForegroundLink", q.blue_light),
            ("ForegroundNegative", q.salmon_text),
            ("ForegroundNeutral", q.amber_text),
            ("ForegroundNormal", q.text_primary),
            ("ForegroundPositive", q.accent_text),
            ("ForegroundVisited", q.blue_light),
        ];
        for (key, color) in entries {
            let _ = writeln!(out, "{key}={},{},{}", color.r, color.g, color.b);
        }
        out.push('\n');
    }
    let name = crate::shown_name(theme);
    let name_en = crate::shown_name_en(theme);
    let scheme = kde_file_name(theme).trim_end_matches(".colors");
    let _ = writeln!(
        out,
        "[General]\nColorScheme={scheme}\nName={name}\nName[en]={name_en}\nshadeSortColumn=true\n"
    );
    out.push_str("[KDE]\ncontrast=4\n\n[WM]\n");
    let wm = [
        ("activeBackground", p.title_bar),
        ("activeBlend", p.title_bar),
        ("activeForeground", p.text_primary),
        ("inactiveBackground", p.title_bar),
        ("inactiveBlend", p.title_bar),
        ("inactiveForeground", p.text_tertiary),
    ];
    for (key, color) in wm {
        let _ = writeln!(out, "{key}={},{},{}", color.r, color.g, color.b);
    }
    out
}

/// The point sizes Qt's fonts take at a text size of 100 %, as GNOME's: the interface's and the
/// monospace one's (lot PZ-06).
pub const FONT_POINTS: (f32, f32) = (10.0, 10.0);

/// A font of qt5ct or qt6ct's `[Fonts]`, as `QFont::toString` writes it: the family, its
/// point size, and the defaults of the rest (normal weight, upright). Qt 6 writes the weight
/// on its own scale (400 for normal) and more fields; both read the first ten.
pub fn qt_font(family: &str, points: f32, qt6: bool) -> String {
    let points = (points * 10.0).round() / 10.0;
    if qt6 {
        format!("\"{family},{points},-1,5,400,0,0,0,0,0,0,0,0,0,0,1\"")
    } else {
        format!("\"{family},{points},-1,5,50,0,0,0,0,0\"")
    }
}

/// `settings` with its `[Fonts]` group giving `general` and `fixed`, or without these two keys
/// when they are `None` (the text as designed: Qt's own fonts); every other line stays.
/// `None` when nothing changes.
pub fn with_fonts(settings: &str, general: Option<&str>, fixed: Option<&str>) -> Option<String> {
    let mut lines: Vec<String> = settings.lines().map(str::to_owned).collect();
    let mut group = String::new();
    let mut at_end = None;
    let mut found = [false, false];
    let wanted = [("general=", general), ("fixed=", fixed)];
    let mut i = 0;
    while i < lines.len() {
        let trimmed = lines[i].trim().to_owned();
        if trimmed.starts_with('[') {
            group = trimmed;
            i += 1;
            continue;
        }
        if group == "[Fonts]" {
            at_end = Some(i);
            if let Some(k) = wanted.iter().position(|(key, _)| trimmed.starts_with(key)) {
                match wanted[k].1 {
                    Some(value) if !found[k] => {
                        lines[i] = format!("{}{value}", wanted[k].0);
                        found[k] = true;
                    }
                    _ => {
                        lines.remove(i);
                        at_end = i.checked_sub(1);
                        continue;
                    }
                }
            }
        }
        i += 1;
    }
    let missing: Vec<String> = wanted
        .iter()
        .zip(found)
        .filter_map(|((key, value), found)| {
            (!found).then_some(value.map(|v| format!("{key}{v}")))?
        })
        .collect();
    if !missing.is_empty() {
        let header = lines.iter().position(|l| l.trim() == "[Fonts]");
        match (at_end, header) {
            (Some(at), _) => {
                lines.splice(at + 1..at + 1, missing);
            }
            (None, Some(at)) => {
                lines.splice(at + 1..at + 1, missing);
            }
            (None, None) => {
                if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                    lines.push(String::new());
                }
                lines.push(String::from("[Fonts]"));
                lines.extend(missing);
            }
        }
    }
    let out = lines.join("\n") + "\n";
    (out != settings).then_some(out)
}

#[cfg(test)]
mod font_tests {
    use super::*;

    /// Lot PZ-06: the fonts of `[Fonts]` set beside the user's lines, then taken away.
    #[test]
    fn the_fonts_are_set_and_taken_away_beside_the_other_lines() {
        let settings = "[Appearance]\nstyle=Fusion\n\n[Fonts]\nother=1\n";
        let general = qt_font("Cantarell", 12.5, false);
        assert_eq!(general, "\"Cantarell,12.5,-1,5,50,0,0,0,0,0\"");
        let set = with_fonts(settings, Some(&general), None).expect("a change");
        assert_eq!(
            set,
            format!("[Appearance]\nstyle=Fusion\n\n[Fonts]\nother=1\ngeneral={general}\n")
        );
        assert_eq!(with_fonts(&set, Some(&general), None), None, "nothing new");
        let both = with_fonts(&set, Some("\"A,10\""), Some("\"B,10\"")).unwrap();
        assert!(both.contains("general=\"A,10\"\nfixed=\"B,10\""), "{both}");
        assert_eq!(with_fonts(&both, None, None).unwrap(), settings);
        // Without a group, one is made at the end.
        assert_eq!(
            with_fonts("[Appearance]\n", None, Some("\"B,10\"")).unwrap(),
            "[Appearance]\n\n[Fonts]\nfixed=\"B,10\"\n"
        );
        assert!(qt_font("Fira Code", 10.0, true).starts_with("\"Fira Code,10,-1,5,400,"));
    }
}
