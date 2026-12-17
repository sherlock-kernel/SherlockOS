//! Switching the session to a theme: the palette of qt5ct and qt6ct, which their applications
//! read again at once, and the GTK theme, `color-scheme` and the cursor in the session's dconf
//! database; and the accent colour (lot PZ-02): the generated files written again with it,
//! GNOME's `accent-color`, read again by the applications that run; and the text (lot PZ-06):
//! its size and fonts in GNOME's interface keys and in the `[Fonts]` of qt5ct and qt6ct.

use std::ffi::OsStr;
use std::io;
use std::path::Path;
use std::process::Command;

use sherlock_ui::color::{Color, Theme};

use crate::install::{self, Error, Layout, Qt};

/// Points the installed settings of qt5ct and qt6ct at the palette of `theme`. A settings file
/// that `install` did not write is left alone. Returns the files changed.
pub fn qt(layout: &Layout, theme: Theme) -> Result<Vec<std::path::PathBuf>, Error> {
    let mut changed = Vec::new();
    for tool in Qt::ALL {
        let path = layout.qtct_settings(tool);
        if !install::is_installed(layout, &path) {
            continue;
        }
        let current = match mime_apps::read_bounded(&path, mime_apps::MAX_SETTINGS_SIZE) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(source) => return Err(Error::Io { path, source }),
        };
        if let Some(text) = crate::qt::with_palette(&current, &layout.qtct_palette(tool, theme)) {
            if !crate::qt::has_palette(&current) {
                // A file the user changed beyond the palette line: kept as it was beside it,
                // `<name>.bak`, before the key is added.
                let mut name = path.file_name().unwrap_or_default().to_owned();
                name.push(".bak");
                let backup = path.with_file_name(name);
                install::write_atomic(&backup, current.as_bytes(), false)?;
            }
            install::write_atomic(&path, text.as_bytes(), false)?;
            changed.push(path);
        }
    }
    Ok(changed)
}

/// Whether this process reads the session's dconf database: `DCONF_PROFILE` names the profile
/// that `install` wrote. Only then may `gsettings` write, so that a theme set by hand outside
/// the session never lands in the user's database, the one Plasma reads.
pub fn in_session(layout: &Layout, profile: Option<&OsStr>) -> bool {
    profile.is_some_and(|p| Path::new(p) == layout.dconf_profile())
}

/// Cursor size when `XCURSOR_SIZE` does not give one, as in the compositor.
pub const CURSOR_SIZE: u32 = 24;

/// The cursor size of the session: `XCURSOR_SIZE` when it is a whole number above 0.
pub fn cursor_size(xcursor_size: Option<&OsStr>) -> u32 {
    xcursor_size
        .and_then(OsStr::to_str)
        .and_then(|s| s.trim().parse().ok())
        .filter(|&n| n > 0)
        .unwrap_or(CURSOR_SIZE)
}

/// The keys of `org.gnome.desktop.interface` that follow the theme: the GTK theme, read again
/// at once by GTK 3 and GTK 4, the preference libadwaita follows, and the cursor, which GTK
/// takes from here and not from `XCURSOR_THEME` under Wayland: the theme `named` in
/// `pointer.conf` (lot PZ-09), else the house one of `theme`.
pub fn gsettings_keys(
    theme: Theme,
    cursor_size: u32,
    named: Option<&str>,
) -> [(&'static str, String); 4] {
    let scheme = match theme {
        Theme::Dark => "prefer-dark",
        Theme::Light => "default",
    };
    let [cursor, size] = cursor_keys(theme, cursor_size, named);
    [
        ("gtk-theme", crate::gtk_theme_name(theme).to_owned()),
        ("color-scheme", scheme.to_owned()),
        cursor,
        size,
    ]
}

/// The keys of the cursor alone (lot PZ-09): its theme, `named` or the house one of `theme`,
/// and its size.
pub fn cursor_keys(
    theme: Theme,
    cursor_size: u32,
    named: Option<&str>,
) -> [(&'static str, String); 2] {
    let house = match theme {
        Theme::Dark => cursor_theme::THEME,
        Theme::Light => cursor_theme::LIGHT_THEME,
    };
    [
        ("cursor-theme", named.unwrap_or(house).to_owned()),
        ("cursor-size", cursor_size.to_string()),
    ]
}

/// The pointer's size and theme of the session (lot PZ-09): those of `pointer.conf`, else
/// `XCURSOR_SIZE` and the house theme (`None`).
pub fn pointer_now() -> (u32, Option<String>) {
    let file = desktop_config::pointer::config_file(|key| std::env::var_os(key));
    let config = file
        .and_then(|path| desktop_config::pointer::Config::read(&path).ok())
        .unwrap_or_default();
    let size = config
        .cursor_size
        .unwrap_or_else(|| cursor_size(std::env::var_os("XCURSOR_SIZE").as_deref()));
    (size, config.cursor_theme)
}

/// Sets the cursor's theme and size with `gsettings`, in the session's database only: what
/// `follow` does when `pointer.conf` changes (lot PZ-09). GTK 3 and GTK 4 read them again at
/// once.
pub fn pointer(layout: &Layout, theme: Theme) -> io::Result<()> {
    session_only(layout)?;
    let (size, named) = pointer_now();
    for (key, value) in cursor_keys(theme, size, named.as_deref()) {
        interface_key(key, Some(&value))?;
    }
    Ok(())
}

/// GTK's icon theme (`icon-theme` of `org.gnome.desktop.interface`, lot PZ-11): the one
/// `chosen` in Control Room, or GTK's default for SherlockOS's (`None`), which only the
/// session's own programs draw. In the session's database only; GTK 3 and GTK 4 follow at once.
pub fn icon_theme(layout: &Layout, chosen: Option<&str>) -> io::Result<()> {
    session_only(layout)?;
    interface_key("icon-theme", chosen)
}

/// Refuses outside the session's database (`in_session`).
fn session_only(layout: &Layout) -> io::Result<()> {
    if in_session(layout, std::env::var_os("DCONF_PROFILE").as_deref()) {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "DCONF_PROFILE is not {}: outside the SherlockOS session, the GTK settings are left alone",
            layout.dconf_profile().display()
        )))
    }
}

/// `gsettings set org.gnome.desktop.interface <key> <value>`, or `reset` without a value.
fn interface_key(key: &str, value: Option<&str>) -> io::Result<()> {
    let mut command = Command::new("gsettings");
    match value {
        Some(value) => command.args(["set", "org.gnome.desktop.interface", key, value]),
        None => command.args(["reset", "org.gnome.desktop.interface", key]),
    };
    let status = command.status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "gsettings {key} {}: {status}",
            value.unwrap_or("reset")
        )))
    }
}

/// Sets the keys with `gsettings`, in the session's database only (`in_session`).
pub fn gsettings(layout: &Layout, theme: Theme) -> io::Result<()> {
    session_only(layout)?;
    let (size, named) = pointer_now();
    for (key, value) in gsettings_keys(theme, size, named.as_deref()) {
        interface_key(key, Some(&value))?;
    }
    Ok(())
}

/// The accents of GNOME 47 (`accent-color` of `org.gnome.desktop.interface`, which libadwaita
/// 1.6 follows) with the hue of each, slate aside: the one nearest the desktop's is taken.
const GNOME_ACCENTS: [(&str, f32); 8] = [
    ("blue", 213.0),
    ("teal", 189.0),
    ("green", 131.0),
    ("yellow", 41.0),
    ("orange", 23.0),
    ("red", 353.0),
    ("pink", 331.0),
    ("purple", 285.0),
];

/// Below this saturation (HSL), a colour is a grey for GNOME: slate. Graphite's is 0.15, the
/// other presets' and the wallpaper's (made as vivid as them) are above 0.5.
const SLATE_BELOW: f32 = 0.3;

/// GNOME's accent nearest `accent`; `None` for the green, the default, which leaves the key to
/// its own default (libadwaita's blue, as before lot PZ-02).
pub fn gnome_accent(accent: Option<Color>) -> Option<&'static str> {
    let fill = accent?;
    let [r, g, b] = [fill.r, fill.g, fill.b].map(|v| f32::from(v) / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let lightness = (max + min) / 2.0;
    let saturation = (max - min) / (1.0 - (2.0 * lightness - 1.0).abs()).max(f32::EPSILON);
    let Some(hue) = sherlock_ui::color::hue(fill).filter(|_| saturation >= SLATE_BELOW) else {
        return Some("slate");
    };
    let distance = |h: f32| {
        let d = (hue - h).abs() % 360.0;
        d.min(360.0 - d)
    };
    GNOME_ACCENTS
        .iter()
        .min_by(|a, b| distance(a.1).total_cmp(&distance(b.1)))
        .map(|(name, _)| *name)
}

/// Writes the generated files again with `accent` where `install` put them and the user left
/// them as they were, then has the applications that run read them again, in `theme`: GTK
/// reads its theme again when `gtk-theme` changes, so the key goes through Adwaita and back;
/// qt6ct and qt5ct read their palette again when their settings folder changes, so their
/// settings file is written again as it is. GNOME's `accent-color` follows. Returns the files
/// written.
pub fn recolor(layout: &Layout, theme: Theme, accent: Option<Color>) -> Vec<std::path::PathBuf> {
    let written = match install::refresh(layout, &install::files(layout, accent)) {
        Ok(written) => written,
        Err(error) => {
            tracing::warn!(%error, "cannot write the toolkit themes with the accent");
            Vec::new()
        }
    };
    let gtk = written
        .iter()
        .any(|p| p.starts_with(layout.data.join("themes")));
    let qt = written.iter().any(|p| {
        p.starts_with(layout.themes().join("qt5ct")) || p.starts_with(layout.themes().join("qt6ct"))
    });
    if qt {
        for tool in Qt::ALL {
            let path = layout.qtct_settings(tool);
            if !install::is_installed(layout, &path) {
                continue;
            }
            let result = mime_apps::read_bounded(&path, mime_apps::MAX_SETTINGS_SIZE)
                .map_err(|source| Error::Io {
                    path: path.clone(),
                    source,
                })
                .and_then(|text| install::write_atomic(&path, text.as_bytes(), false));
            if let Err(error) = result {
                tracing::warn!(%error, "cannot have Qt read its palette again");
            }
        }
    }
    let session = session_only(layout);
    if let Err(error) = &session {
        tracing::warn!(%error, "GTK themes and GNOME's accent left alone");
    } else {
        if gtk {
            let name = crate::gtk_theme_name(theme);
            if let Err(error) = interface_key("gtk-theme", Some("Adwaita"))
                .and_then(|()| interface_key("gtk-theme", Some(name)))
            {
                tracing::warn!(%error, "cannot have GTK read its theme again");
            }
        }
        // GNOME 46 and older have no such key: the rest is done all the same.
        if let Err(error) = interface_key("accent-color", gnome_accent(accent)) {
            tracing::warn!(%error, "cannot set GNOME's accent colour");
        }
    }
    written
}

/// Both, each logging what goes wrong without stopping the other.
pub fn apply(layout: &Layout, theme: Theme) {
    match qt(layout, theme) {
        Ok(changed) => {
            for path in changed {
                tracing::info!(path = %path.display(), ?theme, "Qt palette switched");
            }
        }
        Err(error) => tracing::warn!(%error, "cannot switch the Qt palette"),
    }
    match gsettings(layout, theme) {
        Ok(()) => tracing::info!(?theme, "GTK theme, color scheme and cursor set"),
        Err(error) => tracing::warn!(%error, "cannot set the GTK theme"),
    }
}

/// GTK's text (lot PZ-06): `text-scaling-factor`, `font-name` and `monospace-font-name` of
/// `org.gnome.desktop.interface`, each reset to the toolkit's own at the text as designed.
pub fn gtk_text_keys(text: &appearance_config::Text) -> [(&'static str, Option<String>); 3] {
    let factor = text.size.factor();
    [
        (
            "text-scaling-factor",
            (text.size.percent() != 100).then(|| format!("{factor}")),
        ),
        (
            "font-name",
            text.interface_font.as_ref().map(|f| format!("{f} 11")),
        ),
        (
            "monospace-font-name",
            text.monospace_font.as_ref().map(|f| format!("{f} 10")),
        ),
    ]
}

/// The fonts of qt5ct and qt6ct for `text`: `None` each at the text as designed, so that Qt
/// keeps its own. The size scales the point sizes; a house family is Qt's default one.
pub fn qt_fonts(text: &appearance_config::Text, qt6: bool) -> (Option<String>, Option<String>) {
    let factor = text.size.factor();
    let scaled = text.size.percent() != 100;
    let (general, fixed) = crate::qt::FONT_POINTS;
    let font = |family: Option<&String>, house: &str, points: f32| {
        (scaled || family.is_some())
            .then(|| crate::qt::qt_font(family.map_or(house, String::as_str), points * factor, qt6))
    };
    (
        font(text.interface_font.as_ref(), "Sans Serif", general),
        font(text.monospace_font.as_ref(), "Monospace", fixed),
    )
}

/// Gives GTK and Qt the text's size and fonts (lot PZ-06): GNOME's interface keys in the
/// session's database, which GTK 3 and 4 read again at once, and the `[Fonts]` of the qt5ct and
/// qt6ct settings that `install` wrote, which their applications read again.
pub fn text(layout: &Layout, text: &appearance_config::Text) {
    for tool in Qt::ALL {
        let path = layout.qtct_settings(tool);
        if !install::is_installed(layout, &path) {
            continue;
        }
        let current = match mime_apps::read_bounded(&path, mime_apps::MAX_SETTINGS_SIZE) {
            Ok(current) => current,
            Err(error) => {
                if error.kind() != io::ErrorKind::NotFound {
                    tracing::warn!(%error, path = %path.display(), "cannot read the Qt settings");
                }
                continue;
            }
        };
        let (general, fixed) = qt_fonts(text, tool == Qt::V6);
        if let Some(changed) = crate::qt::with_fonts(&current, general.as_deref(), fixed.as_deref())
            && let Err(error) = install::write_atomic(&path, changed.as_bytes(), false)
        {
            tracing::warn!(%error, "cannot give Qt the text's fonts");
        }
    }
    if let Err(error) = session_only(layout) {
        tracing::warn!(%error, "GTK's text left alone");
        return;
    }
    for (key, value) in gtk_text_keys(text) {
        if let Err(error) = interface_key(key, value.as_deref()) {
            tracing::warn!(%error, "cannot set GTK's text");
        }
    }
}

#[cfg(test)]
mod text_tests {
    use super::*;
    use appearance_config::{Text, TextSize};

    /// Lot PZ-06: the text as designed leaves GTK's and Qt's own; a size or a family is given.
    #[test]
    fn the_text_is_given_to_gtk_and_qt_only_when_chosen() {
        let designed = Text::default();
        assert!(gtk_text_keys(&designed).iter().all(|(_, v)| v.is_none()));
        assert_eq!(qt_fonts(&designed, false), (None, None));
        let text = Text {
            size: TextSize::new(125).unwrap(),
            interface_font: Some("Cantarell".into()),
            monospace_font: None,
        };
        let keys = gtk_text_keys(&text);
        assert_eq!(keys[0].1.as_deref(), Some("1.25"));
        assert_eq!(keys[1].1.as_deref(), Some("Cantarell 11"));
        assert_eq!(keys[2].1, None);
        let (general, fixed) = qt_fonts(&text, false);
        assert_eq!(
            general.as_deref(),
            Some("\"Cantarell,12.5,-1,5,50,0,0,0,0,0\"")
        );
        assert_eq!(
            fixed.as_deref(),
            Some("\"Monospace,12.5,-1,5,50,0,0,0,0,0\"")
        );
    }
}
