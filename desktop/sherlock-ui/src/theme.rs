//! iced theme built on the tokens, and the style of each component by its state.
//!
//! Every style reads its colors from the palette of the iced theme it is given (`palette`):
//! a program that returns `theme()` from its iced `theme` function follows the active theme
//! at its next redraw.

use std::sync::OnceLock;

use iced::overlay::menu as dropdown_list;
use iced::widget::{button, container, pick_list, text_input};
use iced::{Background, Border, Shadow, Theme, border, theme};

use crate::color::{self, Color, Palette};
use crate::metrics;

/// The iced theme of `palette`, with `background` as its background color.
fn custom(name: &'static str, p: &Palette, background: Color) -> Theme {
    Theme::custom(
        name,
        theme::Palette {
            background: background.exact(),
            text: p.text_primary.exact(),
            primary: p.accent.exact(),
            success: p.accent.exact(),
            warning: p.amber.exact(),
            danger: p.salmon.exact(),
        },
    )
}

/// The iced themes of each step of a fade between the palettes (`color::MIX_STEPS`), built
/// once: a view asks for them for every control. The desktop one, then the window one.
fn themes_at(step: u8) -> &'static (Theme, Theme) {
    static THEMES: OnceLock<Vec<(Theme, Theme)>> = OnceLock::new();
    let all = THEMES.get_or_init(|| {
        (0..=color::MIX_STEPS)
            .map(|s| {
                let p = Palette::at_step(s);
                let (desktop, window) = match s {
                    0 => ("Sherlock", "Sherlock, window"),
                    color::MIX_STEPS => ("Sherlock light", "Sherlock light, window"),
                    _ => ("Sherlock, fade", "Sherlock, window, fade"),
                };
                (custom(desktop, p, p.desktop), custom(window, p, p.window))
            })
            .collect()
    });
    &all[usize::from(step.min(color::MIX_STEPS))]
}

fn themes(which: color::Theme) -> &'static (Theme, Theme) {
    themes_at(match which {
        color::Theme::Dark => 0,
        color::Theme::Light => color::MIX_STEPS,
    })
}

/// The desktop theme of `which`.
pub fn theme_for(which: color::Theme) -> Theme {
    themes(which).0.clone()
}

/// The desktop theme, in the active theme or along its fade. iced widgets without a style of
/// their own take their colors from it.
pub fn theme() -> Theme {
    themes_at(color::mix_step()).0.clone()
}

/// The theme of an application window, in the active theme or along its fade: its background
/// is the opaque window body, cleared by the renderer itself instead of drawn as a quad. With
/// the software renderer, a quad as large as the window is filled again for every damaged
/// rectangle of every frame.
pub fn window_theme() -> Theme {
    themes_at(color::mix_step()).1.clone()
}

/// The palette an iced theme was built on, known by its text color, which is exact and
/// differs between the palettes of every step of a fade (a transparent background would say
/// nothing). A theme that is not ours gets the dark palette.
pub fn palette(theme: &Theme) -> &'static Palette {
    let text = theme.palette().text;
    let shown = color::palette();
    if text == shown.text_primary.exact() {
        return shown;
    }
    (0..=color::MIX_STEPS)
        .map(|step| {
            if shown.text_secondary == shown.text_primary {
                Palette::contrasted_at_step(step)
            } else if shown.top_bar_glass.a >= 1.0 {
                Palette::opaque_at_step(step)
            } else {
                Palette::at_step(step)
            }
        })
        .find(|p| text == p.text_primary.exact())
        .unwrap_or(&Palette::DARK)
}

fn background(c: Color) -> Option<Background> {
    Some(Background::Color(c.into()))
}

fn outline(width: f32, c: Color, radius: f32) -> Border {
    border::width(width).color(c).rounded(radius)
}

fn button_style(fill: Option<Color>, text: Color, edge: Border) -> button::Style {
    button::Style {
        background: fill.and_then(background),
        text_color: text.into(),
        border: edge,
        ..button::Style::default()
    }
}

/// Primary button: green, dark text. Disabled, it loses its green and keeps an outline.
pub fn primary(theme: &Theme, status: button::Status) -> button::Style {
    let p = palette(theme);
    let fill = match status {
        button::Status::Active => p.accent,
        button::Status::Hovered => p.accent_hover,
        button::Status::Pressed => p.accent_pressed,
        button::Status::Disabled => return secondary(theme, status),
    };
    button_style(
        Some(fill),
        p.text_on_accent,
        border::rounded(metrics::BUTTON_RADIUS),
    )
}

/// Secondary button: no background, light border.
pub fn secondary(theme: &Theme, status: button::Status) -> button::Style {
    let p = palette(theme);
    let (fill, text, edge) = match status {
        button::Status::Active => (None, p.text_primary, p.secondary_border),
        button::Status::Hovered => (Some(p.hover), p.text_primary, p.secondary_border),
        button::Status::Pressed => (Some(p.pressed), p.text_primary, p.secondary_border),
        button::Status::Disabled => (None, p.text_tertiary, p.divider),
    };
    let edge = outline(metrics::BORDER_WIDTH, edge, metrics::BUTTON_RADIUS);
    button_style(fill, text, edge)
}

/// Destructive button: a secondary button with salmon text. Pressed, it flushes with the
/// salmon and its edge takes the text's salmon (lot UX-32): the neutral press veil would drop
/// the text below a 4.5 contrast on the lightest disc of the desktop, and the hover veil kept
/// would not say the press.
pub fn danger(theme: &Theme, status: button::Status) -> button::Style {
    let p = palette(theme);
    match status {
        button::Status::Disabled => secondary(theme, status),
        button::Status::Pressed => button::Style {
            background: background(Color {
                a: DANGER_PRESSED,
                ..p.salmon
            }),
            border: outline(metrics::BORDER_WIDTH, p.salmon_text, metrics::BUTTON_RADIUS),
            ..danger(theme, button::Status::Hovered)
        },
        _ => button::Style {
            text_color: p.salmon_text.into(),
            ..secondary(theme, status)
        },
    }
}

/// How much of its salmon a destructive button takes when pressed.
const DANGER_PRESSED: f32 = 0.16;

/// A veil one step deeper: what is pressed on a control whose hover already takes the press
/// veil (a toolbar button), or whose hover is the selection (a menu entry).
fn deeper(veil: Color) -> Color {
    Color {
        a: (veil.a * DEEPER).min(1.0),
        ..veil
    }
}

/// How much deeper than its veil `deeper` is.
const DEEPER: f32 = 1.5;

fn ghost(
    p: &Palette,
    status: button::Status,
    rest: Color,
    radius: f32,
    hover: Color,
) -> button::Style {
    let (fill, text) = match status {
        button::Status::Active => (None, rest),
        button::Status::Hovered => (Some(hover), p.text_primary),
        button::Status::Pressed => (Some(p.pressed), p.text_primary),
        button::Status::Disabled => (None, p.text_tertiary),
    };
    button_style(fill, text, border::rounded(radius))
}

/// Dropdown menu (D-26a): drawn as a secondary button, its value in primary text and its arrow
/// in tertiary; hovered or open, the veils of a secondary button.
pub fn dropdown(theme: &Theme, status: pick_list::Status) -> pick_list::Style {
    let p = palette(theme);
    let fill = match status {
        pick_list::Status::Active => color::TRANSPARENT,
        pick_list::Status::Hovered => p.hover,
        pick_list::Status::Opened { .. } => p.pressed,
    };
    pick_list::Style {
        text_color: p.text_primary.into(),
        placeholder_color: p.text_secondary.into(),
        handle_color: p.text_tertiary.into(),
        background: Background::Color(fill.into()),
        border: outline(
            metrics::BORDER_WIDTH,
            p.secondary_border,
            metrics::BUTTON_RADIUS,
        ),
    }
}

/// The closed field of a dropdown whose list is a popup (lot CR-01b), as `dropdown` at rest:
/// the hover comes from `animated::hoverable`.
pub fn list_field(theme: &Theme) -> container::Style {
    let p = palette(theme);
    container::Style {
        text_color: Some(p.text_primary.into()),
        border: outline(
            metrics::BORDER_WIDTH,
            p.secondary_border,
            metrics::BUTTON_RADIUS,
        ),
        ..container::Style::default()
    }
}

/// The choices of an open dropdown menu: a menu's glass, the choice under the pointer on the
/// selection's blue.
pub fn dropdown_menu(theme: &Theme) -> dropdown_list::Style {
    let p = palette(theme);
    dropdown_list::Style {
        background: Background::Color(p.menu_glass.into()),
        border: outline(metrics::BORDER_WIDTH, p.menu_border, metrics::MENU_RADIUS),
        text_color: p.text_primary.into(),
        selected_text_color: p.text_primary.into(),
        selected_background: Background::Color(p.selected_row.into()),
        shadow: Shadow::default(),
    }
}

/// The ring around a picture to choose from (D-26a): green around the chosen one, nothing
/// around the others, so that choosing does not move anything.
pub fn picture_ring(chosen: bool, radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |theme| {
        let edge = if chosen {
            palette(theme).accent
        } else {
            color::TRANSPARENT
        };
        container::Style {
            border: outline(crate::control_room::WALLPAPER_RING, edge, radius),
            ..container::Style::default()
        }
    }
}

/// Icon-only button, without background at rest.
pub fn icon_button(theme: &Theme, status: button::Status) -> button::Style {
    let p = palette(theme);
    let radius = metrics::ICON_BUTTON_RADIUS;
    ghost(p, status, p.text_secondary, radius, p.hover)
}

/// Toolbar button: veiled background at rest, lighter on hover, faded when disabled.
pub fn toolbar_button(theme: &Theme, status: button::Status) -> button::Style {
    let p = palette(theme);
    let (fill, text) = match status {
        button::Status::Active => (Some(p.field), p.text_primary),
        button::Status::Hovered => (Some(p.pressed), p.text_primary),
        button::Status::Pressed => (Some(deeper(p.pressed)), p.text_primary),
        button::Status::Disabled => (None, p.text_tertiary),
    };
    button_style(fill, text, border::rounded(metrics::ICON_BUTTON_RADIUS))
}

/// Menu entry: the hovered row takes the selection blue, the pressed one `menu_pressed`.
pub fn menu_item(theme: &Theme, status: button::Status) -> button::Style {
    let p = palette(theme);
    let radius = metrics::MENU_ITEM_RADIUS;
    match status {
        button::Status::Pressed => button_style(
            Some(menu_pressed(p)),
            p.text_primary,
            border::rounded(radius),
        ),
        _ => ghost(p, status, p.text_primary, radius, p.selected_row),
    }
}

/// What a pressed menu entry lies on. On a light menu, a deeper selection blue: the press veil
/// is as light as the selection there and would not say the press. On a dark menu, the press
/// veil: a deeper blue would drop the shortcut's grey below a 4.5 contrast.
///
/// Also what a selected row of a list lies on under a press (the launcher, the applications'
/// grid), lot UX-32c: the selection's color would not say it.
pub fn menu_pressed(p: &Palette) -> Color {
    match p.window.luminance() > 0.5 {
        true => deeper(p.selected_row),
        false => p.pressed,
    }
}

/// Menu entry whose submenu is open.
pub fn menu_item_open(theme: &Theme, status: button::Status) -> button::Style {
    let p = palette(theme);
    match status {
        // Opened by the pointer that is over it (the bar's menus), it still says a press
        // (lot UX-32c).
        button::Status::Disabled | button::Status::Pressed => menu_item(theme, status),
        _ => button_style(
            Some(p.selected_row),
            p.text_primary,
            border::rounded(metrics::MENU_ITEM_RADIUS),
        ),
    }
}

/// The button around a toggle: transparent, the switch draws its track and knob
/// (`animated::Switch`), from the palette of the theme.
pub fn toggle_press(theme: &Theme, _status: button::Status) -> button::Style {
    button_style(
        None,
        palette(theme).text_primary,
        border::rounded(metrics::TOGGLE_HEIGHT / 2.0),
    )
}

/// The row of a check box or a radio button: veiled on hover, like a ghost button.
pub fn choice(theme: &Theme, status: button::Status) -> button::Style {
    let p = palette(theme);
    ghost(p, status, p.text_primary, metrics::CHOICE_RADIUS, p.hover)
}

/// The slider of the Panels board: a green rail up to the value, a veiled one after it.
pub fn slider(theme: &Theme, status: iced::widget::slider::Status) -> iced::widget::slider::Style {
    use iced::widget::slider::{Handle, HandleShape, Rail};
    let p = palette(theme);
    let handle = slider_handle(p, status);
    let rail = crate::panels::RAIL;
    iced::widget::slider::Style {
        rail: Rail {
            backgrounds: (
                Background::Color(p.accent_control.into()),
                Background::Color(p.toggle_off.into()),
            ),
            width: rail,
            border: border::rounded(rail / 2.0),
        },
        handle: Handle {
            shape: HandleShape::Circle {
                radius: crate::panels::HANDLE,
            },
            background: Background::Color(handle.into()),
            border_width: 0.0,
            border_color: iced::Color::TRANSPARENT,
        },
    }
}

/// The rail of a slider that can do nothing.
pub fn rail_off(theme: &Theme) -> container::Style {
    container::Style {
        background: background(palette(theme).disabled),
        border: border::rounded(crate::panels::RAIL / 2.0),
        ..container::Style::default()
    }
}

/// A segment of a segmented control: the chosen one in its text on cream (its thumb is
/// `controls::thumb`), the others veiled on hover.
pub fn segment(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let p = palette(theme);
        let (back, ink) = match (active, status) {
            (_, button::Status::Disabled) => (None, p.text_tertiary),
            (true, _) => (None, p.text_on_cream),
            (false, button::Status::Hovered) => (Some(p.hover), p.text_primary),
            (false, button::Status::Pressed) => (Some(p.pressed), p.text_primary),
            (false, button::Status::Active) => (None, p.text_secondary),
        };
        button_style(back, ink, border::rounded(crate::panels::SEGMENT_RADIUS))
    }
}

/// The track of a segmented control.
pub fn segmented_track(theme: &Theme) -> container::Style {
    let p = palette(theme);
    container::Style {
        background: background(crate::panels::Colors::of(p).control),
        border: border::rounded(crate::panels::SEGMENTED_RADIUS),
        ..container::Style::default()
    }
}

/// Text field: veiled background, focus ring when it has the keyboard. At rest, the edge the
/// palette gives it (`control_edge_rest`, lot UX-10): none in the dark theme, where the veil
/// is the board's field; one in the light theme, where the veil reads at 1.1 to 1 on white.
pub fn text_field(theme: &Theme, status: text_input::Status) -> text_input::Style {
    let p = palette(theme);
    let edge = field_edge(p, status);
    // The tertiary grey drops to 4.25 on the field laid over the lightest disc of the
    // desktop: the placeholder and the disabled value take the secondary grey.
    let value = match status {
        text_input::Status::Disabled => p.text_secondary,
        _ => p.text_primary,
    };
    text_input::Style {
        background: Background::Color(p.field.into()),
        border: edge,
        icon: p.text_tertiary.into(),
        placeholder: p.text_secondary.into(),
        value: value.into(),
        selection: p.selected_row.into(),
    }
}

/// The edge of a text field of `p`.
fn field_edge(p: &Palette, status: text_input::Status) -> Border {
    let radius = metrics::FIELD_RADIUS;
    match status {
        text_input::Status::Focused { .. } => {
            outline(metrics::FOCUS_RING_WIDTH, p.focus_ring, radius)
        }
        text_input::Status::Hovered => outline(metrics::BORDER_WIDTH, p.control_edge, radius),
        text_input::Status::Active if p.control_edge_rest.a > 0.0 => {
            outline(metrics::BORDER_WIDTH, p.control_edge_rest, radius)
        }
        // A field that takes nothing has no edge, as a toggle that takes nothing.
        _ => border::rounded(radius),
    }
}

/// The handle of a slider of `p`.
fn slider_handle(p: &Palette, status: iced::widget::slider::Status) -> Color {
    use iced::widget::slider::Status;
    match status {
        Status::Active => p.accent_control,
        Status::Hovered => p.accent_control_hover,
        Status::Dragged => p.accent_control_pressed,
    }
}

fn surface(theme: &Theme, fill: Color, edge: Color, radius: f32) -> container::Style {
    container::Style {
        text_color: Some(palette(theme).text_primary.into()),
        background: background(fill),
        border: outline(metrics::BORDER_WIDTH, edge, radius),
        shadow: Shadow::default(),
        ..container::Style::default()
    }
}

/// Card laid in a window.
pub fn card(theme: &Theme) -> container::Style {
    let p = palette(theme);
    surface(theme, p.card, p.card_border, metrics::CARD_RADIUS)
}

/// Floating glass panel. The blur behind it is the compositor's job.
/// Its shadow is drawn by `surface::Shadowed` (see `component::floating_panel`): blurred on the
/// GPU, crisp in software, whose renderer paints iced shadows outside the redrawn area.
pub fn glass(theme: &Theme) -> container::Style {
    let p = palette(theme);
    surface(theme, p.glass, p.border, metrics::PANEL_RADIUS)
}

/// Menu and submenu.
/// Its shadow is drawn by `surface::Shadowed` (see `component::floating_menu`): blurred on the
/// GPU, crisp in software, whose renderer paints iced shadows outside the redrawn area.
pub fn menu(theme: &Theme) -> container::Style {
    let p = palette(theme);
    surface(theme, p.menu_glass, p.menu_border, metrics::MENU_RADIUS)
}

/// Label bubble of an icon-only button: a smaller menu.
pub fn tooltip(theme: &Theme) -> container::Style {
    let edge = palette(theme).menu_border;
    container::Style {
        border: outline(metrics::BORDER_WIDTH, edge, metrics::MENU_ITEM_RADIUS),
        ..menu(theme)
    }
}

/// Separator between two groups of entries of a menu.
pub fn separator(theme: &Theme) -> container::Style {
    veil(palette(theme).border)
}

/// Line between two rows of a card (« Réglages » design board).
pub fn divider(theme: &Theme) -> container::Style {
    veil(palette(theme).divider)
}

/// Top bar: glass of the Main design board, radius 12.
pub fn top_bar(theme: &Theme) -> container::Style {
    top_bar_shaped(0.0, metrics::TOP_BAR_RADIUS)(theme)
}

/// Top bar on its way between its two forms (D-18b): `solid` is 0 for the floating glass, 1 for
/// the band attached to the top edge, whose fill is the same glass made opaque and whose border
/// is gone, the screen edges and the window below taking its place.
pub fn top_bar_shaped(solid: f32, radius: f32) -> impl Fn(&Theme) -> container::Style {
    top_bar_look(solid, radius, BarLook::Translucent)
}

/// The glass of the top bar, as `bar.conf`'s `Glass` asks (lot PZ-07).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BarLook {
    /// The glass of the palette, as always.
    #[default]
    Translucent,
    /// The same glass, `BAR_TINT` of its colour the accent's, frosted.
    Tinted,
    /// The glass's colour, opaque; its edge kept while the bar floats.
    Opaque,
}

/// The share of the accent in the colour of a tinted top bar (lot PZ-07): enough to be seen,
/// little enough for its texts and icons to read at 4.5 to 1 as on the untinted glass.
pub const BAR_TINT: f32 = 0.2;

/// The same share on a light glass, whose amber of a low battery has little contrast to give.
pub const BAR_TINT_LIGHT: f32 = 0.12;

/// The fill of the top bar's glass, in `p`, in `look`, `solid` of the way to the attached band.
pub fn top_bar_fill(p: &Palette, solid: f32, look: BarLook) -> Color {
    let glass = p.top_bar_glass;
    let glass = match look {
        // Half way to opaque, as the frosted glass: the colour reads, and the texts over it
        // keep their contrast over the brightest and the darkest desktops.
        BarLook::Tinted => {
            let share = match glass.luminance() > 0.5 {
                true => BAR_TINT_LIGHT,
                false => BAR_TINT,
            };
            Color {
                a: glass.a + (1.0 - glass.a) / 2.0,
                ..glass.mix(p.accent, share)
            }
        }
        BarLook::Translucent | BarLook::Opaque => glass,
    };
    let solid = match look {
        BarLook::Opaque => 1.0,
        _ => solid.clamp(0.0, 1.0),
    };
    Color {
        a: glass.a + (1.0 - glass.a) * solid,
        ..glass
    }
}

/// `top_bar_shaped` with the glass of `look` (lot PZ-07).
pub fn top_bar_look(solid: f32, radius: f32, look: BarLook) -> impl Fn(&Theme) -> container::Style {
    move |theme| {
        let p = palette(theme);
        let fill = top_bar_fill(p, solid, look);
        let edge = Color {
            a: p.top_bar_border.a * (1.0 - solid.clamp(0.0, 1.0)),
            ..p.top_bar_border
        };
        surface(theme, fill, edge, radius)
    }
}

/// Workspace chip: green when the workspace is active, veiled otherwise.
pub fn chip(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    workspace_chip(active, true)
}

/// Workspace chip of the top bar (D-18b): green when the workspace is active, veiled when it
/// holds windows, bare with the tertiary text when it holds none, veiled again on hover.
pub fn workspace_chip(
    active: bool,
    occupied: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let p = palette(theme);
        let (fill, text) = match (active, status) {
            (_, button::Status::Disabled) => (Some(p.disabled), p.text_tertiary),
            (true, _) => (Some(p.accent), p.text_on_accent),
            (false, button::Status::Active) if occupied => (Some(p.chip), p.text_secondary),
            (false, button::Status::Active) => (None, p.text_tertiary),
            (false, _) => (Some(p.chip_hover), p.text_primary),
        };
        button_style(fill, text, border::rounded(metrics::CHIP_RADIUS))
    }
}

/// Sherlock button: the color logo straight on the bar glass, without a pill, so that its
/// dot stays visible. Veiled on hover and press, and while its menu is open, like an open
/// menu button of the Menus board.
pub fn sherlock_button(open: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let p = palette(theme);
        let fill = match (open, status) {
            (true, _) => Some(p.top_bar_button_open),
            (false, button::Status::Hovered) => Some(p.hover),
            (false, button::Status::Pressed) => Some(p.pressed),
            (false, _) => None,
        };
        button_style(
            fill,
            p.text_primary,
            border::rounded(metrics::SHERLOCK_BUTTON_RADIUS),
        )
    }
}

/// Desktop wallpaper.
pub fn desktop(theme: &Theme) -> container::Style {
    plain(theme, palette(theme).desktop, 0.0)
}

/// Menu entry that destroys or discards: salmon text.
pub fn menu_item_danger(theme: &Theme, status: button::Status) -> button::Style {
    match status {
        button::Status::Disabled => menu_item(theme, status),
        _ => button::Style {
            text_color: palette(theme).salmon_text.into(),
            ..menu_item(theme, status)
        },
    }
}

/// Navigation entry: green when active, otherwise veiled on hover.
pub fn nav_item(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let p = palette(theme);
        let radius = metrics::NAV_ITEM_RADIUS;
        match (active, status) {
            (true, button::Status::Disabled) | (false, _) => {
                ghost(p, status, p.text_secondary, radius, p.hover)
            }
            (true, _) => button_style(
                Some(p.active_entry),
                p.text_primary,
                border::rounded(radius),
            ),
        }
    }
}

/// Window button (minimize, maximize, close), inside its pill.
pub fn window_button(theme: &Theme, status: button::Status) -> button::Style {
    let p = palette(theme);
    let radius = metrics::WINDOW_BUTTON_RADIUS;
    ghost(p, status, p.text_secondary, radius, p.hover)
}

/// Breadcrumb segment. The current folder uses the primary text colour.
pub fn crumb(current: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let p = palette(theme);
        let rest = if current {
            p.text_primary
        } else {
            p.text_secondary
        };
        ghost(p, status, rest, metrics::CRUMB_RADIUS, p.hover)
    }
}

/// Clickable column header: tertiary grey, lighter on hover, on the hover veil when pressed.
pub fn column_header(theme: &Theme, status: button::Status) -> button::Style {
    let p = palette(theme);
    let (fill, text) = match status {
        button::Status::Active | button::Status::Disabled => (None, p.text_tertiary),
        button::Status::Hovered => (None, p.text_primary),
        button::Status::Pressed => (Some(p.hover), p.text_primary),
    };
    button_style(fill, text, border::rounded(0.0))
}

/// Tone of a status badge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// Amber: worth watching, like a modified file.
    Warning,
    /// Green: new, successful.
    Success,
    /// Grey: of no consequence, like an ignored file.
    Neutral,
}

impl Tone {
    /// Text and background of the badge. On a selected row, the tone's veil would drop below
    /// a 4.5 contrast: the badge then sits on the darkest background.
    pub fn colors(self, p: &Palette, selected: bool) -> (Color, Color) {
        let (text, soft) = match self {
            Self::Warning => (p.amber_text, p.amber_soft),
            Self::Success => (p.accent_text, p.accent_soft),
            Self::Neutral => (p.text_tertiary, p.neutral_soft),
        };
        let fill = if selected { soft.over(p.deepest) } else { soft };
        (text, fill)
    }
}

/// Status badge, like the git status of a file, on a selected row or not.
pub fn badge(tone: Tone, selected: bool) -> impl Fn(&Theme) -> container::Style {
    move |theme| {
        let (text, fill) = tone.colors(palette(theme), selected);
        container::Style {
            text_color: Some(text.into()),
            background: background(fill),
            border: border::rounded(metrics::BADGE_RADIUS),
            ..container::Style::default()
        }
    }
}

/// A person without a picture, round (Control Room's « Utilisateurs », lot D-26r): the soft
/// neutral fill of the badges, the icon over it in the secondary text color.
pub fn avatar(side: f32) -> impl Fn(&Theme) -> container::Style {
    move |theme| plain(theme, palette(theme).neutral_soft, side / 2.0)
}

/// Green badge without background, like the git branch.
pub fn branch_chip(theme: &Theme) -> container::Style {
    let p = palette(theme);
    container::Style {
        text_color: Some(p.accent_text.into()),
        border: outline(
            metrics::BORDER_WIDTH,
            p.accent_border,
            metrics::BRANCH_CHIP_RADIUS,
        ),
        ..container::Style::default()
    }
}

/// Row of a list, blue when selected.
pub fn list_row(selected: bool) -> impl Fn(&Theme) -> container::Style {
    move |theme| {
        let p = palette(theme);
        container::Style {
            text_color: Some(p.text_primary.into()),
            background: selected.then_some(p.selected_row).and_then(background),
            border: border::rounded(metrics::LIST_ROW_RADIUS),
            ..container::Style::default()
        }
    }
}

fn plain(theme: &Theme, fill: Color, radius: f32) -> container::Style {
    container::Style {
        text_color: Some(palette(theme).text_primary.into()),
        background: background(fill),
        border: border::rounded(radius),
        ..container::Style::default()
    }
}

/// Body of an opaque window.
pub fn window(theme: &Theme) -> container::Style {
    plain(theme, palette(theme).window, 0.0)
}

/// Title bar of a window.
pub fn title_bar(theme: &Theme) -> container::Style {
    plain(theme, palette(theme).title_bar, 0.0)
}

/// Side panel: navigation on the left, preview on the right.
pub fn sidebar(theme: &Theme) -> container::Style {
    plain(theme, palette(theme).sidebar, 0.0)
}

/// Sidebar of glass, the desktop blurred behind it, as the Finder's (lot UI-12). Opaque with
/// « Réduire la transparence » or without alpha, as every glass of the palette.
pub fn sidebar_glass(theme: &Theme) -> container::Style {
    plain(theme, palette(theme).glass, 0.0)
}

/// Application badge, in its title bar.
pub fn app_badge(theme: &Theme) -> container::Style {
    plain(theme, palette(theme).blue_dark, metrics::APP_BADGE_RADIUS)
}

/// Pill behind the window buttons.
pub fn window_controls(theme: &Theme) -> container::Style {
    let fill = palette(theme).controls;
    plain(theme, fill, metrics::WINDOW_CONTROLS_RADIUS)
}

/// Inset area of a toolbar, like the breadcrumb.
pub fn inset(theme: &Theme) -> container::Style {
    plain(theme, palette(theme).inset, metrics::BREADCRUMB_RADIUS)
}

/// Stroke of the icon on the preview tile: the dark stroke of the boards, `#0B1220`, in both
/// themes (FichiersClair keeps it), since the tile keeps its bright blue.
pub const PREVIEW_TILE_ICON: Color = Palette::DARK.deepest;

/// File tile in the preview: bright blue, dark icon (`PREVIEW_TILE_ICON`).
pub fn preview_tile(theme: &Theme) -> container::Style {
    let fill = palette(theme).blue_bright;
    plain(theme, fill, metrics::PREVIEW_TILE_RADIUS)
}

/// Code snippet: darkest background.
pub fn code_block(theme: &Theme) -> container::Style {
    let p = palette(theme);
    container::Style {
        text_color: Some(p.text_code.into()),
        ..plain(theme, p.deepest, metrics::CODE_BLOCK_RADIUS)
    }
}

/// Veil of any colour, for a fade made of a flat fill that fades away.
pub fn veil(fill: Color) -> container::Style {
    container::Style {
        background: background(fill),
        ..container::Style::default()
    }
}

/// Veil behind a question awaiting an answer.
pub fn scrim(theme: &Theme) -> container::Style {
    plain(theme, palette(theme).scrim, 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lot PZ-07: the bar's glass tinted with each accent, or opaque, keeps its texts and
    /// indicators legible over every desktop, in both themes; translucent, it is the glass of
    /// always.
    #[test]
    fn the_bar_tinted_or_opaque_stays_legible() {
        use crate::color::{Accent, Theme as Which};
        for which in [Which::Dark, Which::Light] {
            for accent in Accent::ALL {
                let p = which.palette().accented(accent.fill(), which);
                let same = top_bar_fill(&p, 0.0, BarLook::Translucent);
                assert_eq!(same, p.top_bar_glass);
                assert_eq!(top_bar_fill(&p, 1.0, BarLook::Opaque).a, 1.0);
                assert_eq!(top_bar_fill(&p, 0.0, BarLook::Opaque).a, 1.0);
                let tinted = top_bar_fill(&p, 0.0, BarLook::Tinted);
                assert!(tinted.a > p.top_bar_glass.a && tinted.a < 1.0);
                assert_ne!(tinted, p.top_bar_glass, "{accent:?} {which:?}");
                let desktops = std::iter::once(p.desktop).chain(p.desktop_discs);
                for d in desktops {
                    for look in [BarLook::Tinted, BarLook::Opaque] {
                        let below = top_bar_fill(&p, 0.0, look).over(d);
                        for text in [p.text_primary, p.text_secondary, p.amber_text] {
                            let ratio = text.contrast(below);
                            assert!(
                                ratio >= 4.5,
                                "{accent:?} {which:?} {look:?}: {ratio} {text:?} on {below:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    /// The backgrounds a component can sit on: the desktop and its discs, then the glasses
    /// laid over each of them, and the opaque backgrounds of windows.
    fn surfaces(p: &Palette) -> Vec<(String, Color)> {
        surfaces_where(p, |_| true)
    }

    /// Menus only: a menu entry only sits in a menu.
    fn menus(p: &Palette) -> Vec<(String, Color)> {
        surfaces_where(p, |name| name.starts_with("menu"))
    }

    fn surfaces_where(p: &Palette, keep: fn(&str) -> bool) -> Vec<(String, Color)> {
        let desktops = std::iter::once(p.desktop).chain(p.desktop_discs);
        let mut all: Vec<(String, Color)> = Vec::new();
        for (i, d) in desktops.enumerate() {
            all.push((format!("desktop {i}"), d));
            all.push((format!("glass on desktop {i}"), p.glass.over(d)));
            all.push((format!("menu on desktop {i}"), p.menu_glass.over(d)));
        }
        for (name, c) in [
            ("window", p.window),
            ("title bar", p.title_bar),
            ("sidebar", p.sidebar),
            ("card", p.card),
            ("system screen", p.system_screen),
            ("code area", p.deepest),
            ("terminal block", p.terminal_block),
        ] {
            all.push((name.to_owned(), c));
        }
        all.retain(|(name, _)| keep(name));
        all
    }

    const STATUSES: [button::Status; 4] = [
        button::Status::Active,
        button::Status::Hovered,
        button::Status::Pressed,
        button::Status::Disabled,
    ];

    /// A text below its threshold: where, its color, its contrast.
    type Failure = (String, Color, f32);

    fn check(
        failures: &mut Vec<Failure>,
        what: &str,
        text: Color,
        fill: Option<Color>,
        on: &(String, Color),
    ) {
        let below = fill.map_or(on.1, |f| f.over(on.1));
        let ratio = text.contrast(below);
        if ratio < 4.5 {
            failures.push((format!("{what} on {}", on.0), text, ratio));
        }
    }

    fn fill(style: &button::Style) -> Option<Color> {
        match style.background {
            Some(Background::Color(c)) => Some(c.into()),
            _ => None,
        }
    }

    /// What a control sits on: every surface but the bare desktop, where there is none.
    fn grounds(p: &Palette) -> Vec<(String, Color)> {
        surfaces_where(p, |name| !name.starts_with("desktop"))
    }

    /// The four edges the dark boards draw below 3 to 1, or not at all: an empty check box
    /// (1.7), a field at rest (its veil, 1.2) and under the pointer (1.7), the track of a
    /// toggle that is off (1.7; its knob carries the state). Lot UX-10 was the light theme's;
    /// « Augmenter le contraste » gives the dark one these edges too.
    const DARK_BOARD: [&str; 4] = [
        "empty check box",
        "field at rest",
        "field under the pointer",
        "toggle off, its track",
    ];

    /// Lot UX-10, WCAG 1.4.11: what is needed to see a control and its state reads at 3 to 1
    /// at least against what is next to it. In the light theme, and with « Augmenter le
    /// contraste » in both; the dark theme as its boards draw it, less `DARK_BOARD`.
    ///
    /// Before this lot the light theme read: a toggle that is off 1.27, one that is on 2.02
    /// (its knob 1.89 on it), a field 1.14, an empty check box 1.38, a slider's handle 2.02,
    /// and « Augmenter le contraste » changed none of them.
    #[test]
    fn every_control_is_seen_at_3_to_1() {
        use crate::animated::switch_colors;
        use iced::widget::slider;
        let mut failures = Vec::new();
        let mut exempted = Vec::new();
        for which in color::Theme::ALL {
            let plain = *which.palette();
            for (firm, p) in [(false, plain), (true, plain.contrasted())] {
                let board = which == color::Theme::Dark && !firm;
                for (ground, on) in grounds(&p) {
                    let mut seen = |what: &str, mark: Color, next: Color| {
                        let ratio = mark.contrast(next);
                        let exempt = board && DARK_BOARD.contains(&what);
                        if exempt {
                            exempted.push((what.to_owned(), ratio));
                        } else if ratio < 3.0 {
                            let more = if firm { ", more contrast" } else { "" };
                            failures
                                .push(format!("{which:?}{more}: {what} on {ground}: {ratio:.2}"));
                        }
                    };
                    seen("empty check box", p.control_edge.over(on), on);
                    let field = p.field.over(on);
                    for (what, status) in [
                        ("field at rest", text_input::Status::Active),
                        ("field under the pointer", text_input::Status::Hovered),
                    ] {
                        let edge = field_edge(&p, status);
                        let drawn = if edge.width > 0.0 {
                            Color::from(edge.color).over(field)
                        } else {
                            field
                        };
                        seen(what, drawn, on);
                    }
                    for hover in [0.0, 1.0] {
                        let off = switch_colors(&p, true, 0.0, hover, 0.0);
                        let track = off.track.over(on);
                        seen("toggle off, its track", off.edge.over(track), on);
                        seen("toggle off, its knob", off.knob, track);
                        for press in [0.0, 1.0] {
                            let lit = switch_colors(&p, true, 1.0, hover, press);
                            assert_eq!(lit.edge.a, 0.0, "no edge around the green");
                            seen("toggle on, its track", lit.track.over(on), on);
                            seen("toggle on, its knob", lit.knob, lit.track.over(on));
                        }
                    }
                    for status in [
                        slider::Status::Active,
                        slider::Status::Hovered,
                        slider::Status::Dragged,
                    ] {
                        seen("slider handle", slider_handle(&p, status), on);
                    }
                    seen("progress bar", p.accent_control, p.pressed.over(on));
                }
            }
        }
        assert!(
            failures.is_empty(),
            "controls hard to see:\n{}",
            failures.join("\n")
        );
        // An exemption that is no longer needed must go.
        for what in DARK_BOARD {
            let lowest = exempted
                .iter()
                .filter(|(name, _)| name == what)
                .map(|(_, ratio)| *ratio)
                .fold(f32::MAX, f32::min);
            assert!(
                lowest < 3.0,
                "{what} reads at {lowest:.2}: no longer an exception"
            );
        }
    }

    #[test]
    fn every_text_contrasts_at_least_4_5_on_its_background() {
        let mut failures = Vec::new();
        for which in color::Theme::ALL {
            for (what, _, ratio) in contrasts(which) {
                failures.push(format!("{which:?}: {what}: {ratio:.2}"));
            }
        }
        assert!(
            failures.is_empty(),
            "insufficient contrast:\n{}",
            failures.join("\n")
        );
    }

    /// Every text of `which` below 4.5 to 1 on a background it can sit on, and every
    /// non-text element below 3 to 1.
    fn contrasts(which: color::Theme) -> Vec<Failure> {
        let theme = theme_for(which);
        let p = which.palette();
        let mut failures = Vec::new();
        type Style = fn(&Theme, button::Status) -> button::Style;
        let buttons: [(&str, Style); 4] = [
            ("primary button", primary),
            ("secondary button", secondary),
            ("destructive button", danger),
            ("icon button", icon_button),
        ];
        let entries: [(&str, Style); 3] = [
            ("menu entry", menu_item),
            ("open menu entry", menu_item_open),
            ("destructive menu entry", menu_item_danger),
        ];
        // The choices of a dropdown menu, open over a window or a card.
        let list = dropdown_menu(&theme);
        let (Background::Color(glass), Background::Color(chosen)) =
            (list.background, list.selected_background)
        else {
            panic!("dropdown menu without background colors");
        };
        for under in [p.window, p.card] {
            let on = ("dropdown menu".to_owned(), Color::from(glass).over(under));
            check(
                &mut failures,
                "dropdown choice",
                list.text_color.into(),
                None,
                &on,
            );
            let what = "dropdown choice under the pointer";
            let text = list.selected_text_color.into();
            check(&mut failures, what, text, Some(chosen.into()), &on);
        }
        for on in menus(p) {
            for (name, style) in entries {
                for status in STATUSES {
                    let s = style(&theme, status);
                    let what = format!("{name} ({status:?})");
                    check(&mut failures, &what, s.text_color.into(), fill(&s), &on);
                    // Shortcut, in tertiary text on the same row.
                    let what = format!("shortcut of {what}");
                    check(&mut failures, &what, p.text_tertiary, fill(&s), &on);
                }
            }
        }
        for on in surfaces(p) {
            for (name, style) in buttons {
                for status in STATUSES {
                    let s = style(&theme, status);
                    let what = format!("{name} ({status:?})");
                    check(&mut failures, &what, s.text_color.into(), fill(&s), &on);
                }
            }
            for status in [
                text_input::Status::Active,
                text_input::Status::Hovered,
                text_input::Status::Focused { is_hovered: false },
                text_input::Status::Disabled,
            ] {
                let s = text_field(&theme, status);
                let Background::Color(field) = s.background else {
                    panic!("field without a background color");
                };
                for (part, text) in [("value", s.value), ("placeholder", s.placeholder)] {
                    let what = format!("field {part} ({status:?})");
                    check(&mut failures, &what, text.into(), Some(field.into()), &on);
                }
            }
            for status in [
                pick_list::Status::Active,
                pick_list::Status::Hovered,
                pick_list::Status::Opened { is_hovered: false },
            ] {
                let s = dropdown(&theme, status);
                let Background::Color(fill) = s.background else {
                    panic!("dropdown without a background color");
                };
                let what = format!("dropdown ({status:?})");
                check(
                    &mut failures,
                    &what,
                    s.text_color.into(),
                    Some(fill.into()),
                    &on,
                );
            }
            // Texts laid straight on the surface: content, description, label.
            for (name, text) in [
                ("primary text", p.text_primary),
                ("secondary text", p.text_secondary),
                ("section label", p.text_tertiary),
            ] {
                check(&mut failures, name, text, None, &on);
            }
        }
        // Code: line numbers, keywords and messages, on the code backgrounds and the editor.
        for on in surfaces_where(p, |n| {
            ["code area", "terminal block", "window"].contains(&n)
        }) {
            for (name, text) in [
                ("line number", p.text_line_number),
                ("keyword", p.blue_light),
                ("type", p.text_code_type),
                ("success", p.accent_text),
                ("warning", p.amber_text),
                ("error", p.salmon_text),
            ] {
                check(&mut failures, name, text, None, &on);
            }
        }
        // Lists: selected row in a window, a sidebar or a card, and active entry of a
        // navigation on the sidebar.
        for on in surfaces_where(p, |n| ["window", "sidebar", "card"].contains(&n)) {
            for (name, text) in [
                ("primary text", p.text_primary),
                ("secondary text", p.text_secondary),
                ("tertiary text", p.text_tertiary),
            ] {
                let what = format!("{name} on selected row");
                check(&mut failures, &what, text, Some(p.selected_row), &on);
            }
        }
        for on in surfaces_where(p, |n| n == "sidebar") {
            for (name, text) in [
                ("primary text", p.text_primary),
                ("secondary text", p.text_secondary),
            ] {
                let what = format!("{name} on active entry");
                check(&mut failures, &what, text, Some(p.active_entry), &on);
            }
        }
        // Evidence mock-up: navigation, window buttons, breadcrumb, headers, status badges on
        // a selected row or not, code snippet.
        for on in surfaces_where(p, |n| ["window", "title bar", "sidebar"].contains(&n)) {
            type Boxed = Box<dyn Fn(&Theme, button::Status) -> button::Style>;
            let styles: [(&str, Boxed); 7] = [
                ("navigation entry", Box::new(nav_item(false))),
                ("active navigation entry", Box::new(nav_item(true))),
                ("window button", Box::new(window_button)),
                ("breadcrumb segment", Box::new(crumb(false))),
                ("current folder of the breadcrumb", Box::new(crumb(true))),
                ("column header", Box::new(column_header)),
                ("toolbar button", Box::new(toolbar_button)),
            ];
            let inset = (format!("inset on {}", on.0), p.inset.over(on.1));
            let pill = (format!("pill on {}", on.0), p.controls.over(on.1));
            for (name, style) in &styles {
                for status in STATUSES {
                    let s = style(&theme, status);
                    let what = format!("{name} ({status:?})");
                    for below in [&on, &inset, &pill] {
                        check(&mut failures, &what, s.text_color.into(), fill(&s), below);
                    }
                }
            }
            let row = (
                format!("selected row on {}", on.0),
                p.selected_row.over(on.1),
            );
            for tone in [Tone::Warning, Tone::Success, Tone::Neutral] {
                for (selected, below) in [(false, &on), (true, &row)] {
                    let (text, fill) = tone.colors(p, selected);
                    let what = format!("badge {tone:?}");
                    check(&mut failures, &what, text, Some(fill), below);
                }
            }
            check(&mut failures, "git branch", p.accent_text, None, &inset);
        }
        // The keyboard focus ring, a non-text element, around a component on any background.
        for on in surfaces(p) {
            let ratio = p.focus_ring.contrast(on.1);
            if ratio < 3.0 {
                failures.push((format!("focus ring on {}", on.0), p.focus_ring, ratio));
            }
        }
        let code = (String::from("code snippet"), p.deepest);
        check(&mut failures, "code text", p.text_code, None, &code);
        let tile = (String::from("tile"), p.blue_bright);
        let tile_icon = PREVIEW_TILE_ICON.contrast(tile.1);
        if tile_icon < 3.0 {
            failures.push((String::from("tile icon"), PREVIEW_TILE_ICON, tile_icon));
        }
        // Top bar over the desktop and its discs, and attached to the top edge (opaque):
        // texts and workspace chips.
        let desktops = std::iter::once(p.desktop).chain(p.desktop_discs);
        let solid = Color {
            a: 1.0,
            ..p.top_bar_glass
        };
        for (i, d) in desktops.enumerate() {
            let glass = (format!("top bar on desktop {i}"), p.top_bar_glass.over(d));
            for on in [glass, (String::from("attached top bar"), solid)] {
                for (name, text) in [
                    ("top bar text", p.text_primary),
                    ("top bar indicator", p.text_secondary),
                    ("low battery", p.amber_text),
                ] {
                    check(&mut failures, name, text, None, &on);
                }
                // The ring and dot of the logo, non-text elements: 3 to 1 at least (WCAG 1.4.11),
                // under every state of the Sherlock button.
                for open in [true, false] {
                    for status in STATUSES {
                        let s = sherlock_button(open)(&theme, status);
                        let below = fill(&s).map_or(on.1, |f| f.over(on.1));
                        for (part, mark) in [("ring", p.logo_ring), ("dot", p.logo_dot)] {
                            let ratio = mark.contrast(below);
                            if ratio < 3.0 {
                                let what = format!("logo {part} ({open}, {status:?}) on {}", on.0);
                                failures.push((what, mark, ratio));
                            }
                        }
                    }
                }
                for (active, occupied) in [(true, true), (false, true), (false, false)] {
                    for status in STATUSES {
                        let s = workspace_chip(active, occupied)(&theme, status);
                        let what = format!("workspace chip ({active}, {occupied}, {status:?})");
                        check(&mut failures, &what, s.text_color.into(), fill(&s), &on);
                    }
                }
            }
        }
        // Texts on the opaque backgrounds reserved for them.
        let cream = (String::from("cream"), p.cream);
        check(
            &mut failures,
            "text on cream",
            p.text_on_cream,
            None,
            &cream,
        );
        let menu = (String::from("menu"), p.menu_glass.over(p.desktop));
        check(&mut failures, "icon tooltip", p.text_primary, None, &menu);
        failures
    }

    #[test]
    fn each_iced_theme_gives_back_its_palette() {
        for which in color::Theme::ALL {
            assert_eq!(palette(&theme_for(which)), which.palette());
            assert_eq!(palette(&themes(which).1), which.palette());
        }
        // Every step of a fade, too.
        for step in 0..=color::MIX_STEPS {
            let (desktop, window) = themes_at(step);
            assert_eq!(palette(desktop), Palette::at_step(step));
            assert_eq!(palette(window), Palette::at_step(step));
        }
        // A theme that is not ours, even a light one.
        assert_eq!(palette(&Theme::Light), &Palette::DARK);
    }

    #[test]
    fn green_and_amber_texts_stay_off_a_light_selected_row() {
        // No component lays a colored text on a selected row: badges move to the darkest
        // background there (`Tone::colors`). In the light theme, the green and the amber would
        // drop below 4.5 to 1 (4.06 and 3.90 on a card): a component that needs them there must
        // do the same, or the author must choose darker values.
        for which in color::Theme::ALL {
            let p = which.palette();
            let rows: Vec<Color> = surfaces(p)
                .into_iter()
                .filter(|(n, _)| {
                    ["window", "sidebar", "card"].contains(&n.as_str()) || n.contains(" on desktop")
                })
                .map(|(_, c)| p.selected_row.over(c))
                .collect();
            let lowest = |text: Color| {
                rows.iter()
                    .map(|row| text.contrast(*row))
                    .fold(f32::MAX, f32::min)
            };
            for (name, text) in [("salmon", p.salmon_text), ("keyword", p.blue_light)] {
                assert!(lowest(text) >= 4.5, "{which:?} {name}: {:.2}", lowest(text));
            }
            for (name, text) in [("green", p.accent_text), ("amber", p.amber_text)] {
                let ratio = lowest(text);
                match which {
                    color::Theme::Dark => assert!(ratio >= 4.5, "{name}: {ratio:.2}"),
                    // Close to 4.5 all the same; once it passes, require 4.5 in both themes and
                    // drop the sentence of docs/sherlock-ui.md about it.
                    color::Theme::Light => assert!(
                        (3.8..4.5).contains(&ratio),
                        "{name}: {ratio:.2}, out of 3.8 to 4.5: see the comment"
                    ),
                }
            }
        }
    }

    #[test]
    fn the_design_board_selection_would_fail_the_shortcuts() {
        // The Menus board lays an open entry at 0.30 opacity. With a shortcut, the tertiary
        // text would drop below 4.5: the token keeps the 0.26 of `docs/identity.md`.
        let row =
            Color::rgba(91, 163, 208, 0.30).over(color::MENU_GLASS.over(color::DESKTOP_DISCS[2]));
        assert!(color::TEXT_TERTIARY.contrast(row) < 4.5);
        let row = color::SELECTED_ROW.over(color::MENU_GLASS.over(color::DESKTOP_DISCS[2]));
        assert!(color::TEXT_TERTIARY.contrast(row) >= 4.5);
    }

    #[test]
    fn floating_surfaces_carry_no_iced_shadow() {
        // iced's software renderer draws a quad shadow outside the clip of the redrawn area:
        // with several damaged rectangles in a frame, a menu turned into a black block. Their
        // shadow is drawn by `surface::Shadowed` instead.
        let theme = theme();
        for (name, style) in [
            ("menu", menu(&theme)),
            ("glass", glass(&theme)),
            ("tooltip", tooltip(&theme)),
            ("card", card(&theme)),
        ] {
            assert_eq!(style.shadow.color.a, 0.0, "{name}");
        }
    }
}
