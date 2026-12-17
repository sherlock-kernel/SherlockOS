//! Base components, true to the Menus and « Réglages » design boards.
//!
//! Clickable components return a `Control`: an iced button, its style by state, and the
//! keyboard focus. Without a message, a component is disabled and leaves the keyboard order.

use iced::widget::{
    Button, Container, Svg, Text, TextInput, button, column, container, row, space, svg, text,
    text_input, tooltip,
};
use iced::{Alignment, Element, Length, Padding, Theme};

use crate::color::{self, Color, Palette};
pub use crate::ellipsis::{Ellipsis, ellipsis};
use crate::focus::Focusable;
use crate::icon::Icon;
use crate::logo::Logo;
use crate::{metrics, theme, typography};

type StyleFn<'a> = Box<dyn Fn(&Theme, button::Status) -> button::Style + 'a>;

/// A clickable component, ready to become an `Element`.
pub struct Control<'a, Message> {
    pub(crate) button: Button<'a, Message>,
    style: StyleFn<'a>,
    on_press: Option<Message>,
    radius: f32,
    forced: Option<button::Status>,
    ring: bool,
    pub(crate) label: Option<&'a str>,
    /// Whether what it opens is open: a veil and a mark that fade (`bar_button`).
    pub(crate) open: Option<bool>,
    /// Scale the control sinks to while pressed (`animated::press_scale_for`).
    pub(crate) press_scale: f32,
    /// A toggle, rebuilt when the gallery forces its state.
    toggle: Option<bool>,
    /// Drawn sunk, as under a press (`held`).
    sunk: bool,
}

impl<'a, Message: Clone + 'a> Control<'a, Message> {
    pub(crate) fn new(
        content: impl Into<Element<'a, Message>>,
        style: impl Fn(&Theme, button::Status) -> button::Style + 'a,
        on_press: Option<Message>,
        radius: f32,
    ) -> Self {
        Self {
            button: button(content).on_press_maybe(on_press.clone()),
            style: Box::new(style),
            on_press,
            radius,
            forced: None,
            ring: false,
            label: None,
            open: None,
            press_scale: metrics::PRESS_SCALE,
            toggle: None,
            sunk: false,
        }
    }

    /// Forces a state, instead of the one the mouse and the keyboard give. For the gallery.
    /// Without its tooltip: an application that shows it elsewhere (a popup of its own, on
    /// Wayland) keeps the label for itself.
    pub fn without_tooltip(mut self) -> Self {
        self.label = None;
        self
    }

    /// Words shown on hover, as an icon-only button's label: the key that does the same
    /// (lot L-38).
    pub fn tooltip(mut self, words: &'a str) -> Self {
        self.label = Some(words);
        self
    }

    pub fn status(mut self, status: button::Status) -> Self {
        self.forced = Some(status);
        if let Some(on) = self.toggle {
            let enabled = self.on_press.is_some();
            self.button = toggle_button(on, enabled, Some(status), self.on_press.clone());
        }
        self
    }

    /// Drawn as under a press: its press color, and sunk. For the gallery and a capture.
    /// `status(Pressed)` alone gives the color, which a program also uses for a button whose
    /// panel is open: that one does not stay sunk.
    pub fn held(mut self) -> Self {
        self.sunk = true;
        self.status(button::Status::Pressed)
    }

    /// Draws the focus ring without focus. For the gallery.
    ///
    /// Also used by programs that keep the focus in their own state, such as the bar.
    pub fn focus_ring(mut self) -> Self {
        self.ring = true;
        self
    }

    /// Width of the component, `Shrink` by default.
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.button = self.button.width(width);
        self
    }
}

impl<'a, Message: Clone + 'a> From<Control<'a, Message>> for Element<'a, Message> {
    fn from(control: Control<'a, Message>) -> Self {
        let Control {
            button,
            style,
            on_press,
            radius,
            forced,
            ring,
            label,
            open,
            press_scale,
            toggle: _,
            sunk,
        } = control;
        // A component without a background at rest (menu entry, icon button, secondary
        // button…) fades its hover and press veils in: the button no longer draws them,
        // `Hoverable` lays them underneath. A forced state (gallery) is still drawn as is.
        // A filled one (primary, chip) fades from its color to its hover and press colors
        // the same way (UI-01): `Hoverable` draws all three.
        // Every enabled control shows its press (lot UX-32): by its press color when its
        // style has one, and by sinking a little. A control `held` (the gallery, a capture)
        // is drawn sunk too; a forced state is drawn as it is, its color and no sink: a
        // button drawn pressed while its panel is open stays at its size.
        let live = forced.is_none() && on_press.is_some();
        let held = sunk && forced == Some(button::Status::Pressed);
        let hover = hover_fill(&style, forced.is_some(), on_press.is_some());
        let pressed = live
            .then(|| fill_of(&style, button::Status::Pressed))
            .flatten();
        let veils = hover.is_some() || pressed.is_some();
        let rest = veils
            .then(|| fill_of(&style, button::Status::Active))
            .flatten();
        let styled = button.style(move |theme, status| {
            let mut s = style(theme, forced.unwrap_or(status));
            if veils && status != button::Status::Disabled {
                s.background = None;
            }
            s
        });
        let content: Element<'a, Message> = match (live || held, open) {
            (false, None) => styled.into(),
            (_, open) => {
                let p = color::palette();
                let fill = hover.map_or(color::TRANSPARENT, Color::from);
                let mut veiled = crate::animated::hoverable(styled, fill, radius)
                    .press_scale(press_scale)
                    .held(held);
                if let Some(rest) = rest {
                    veiled = veiled.rest(rest.into());
                }
                if let Some(pressed) = pressed {
                    veiled = veiled.pressed(pressed.into());
                }
                if let Some(open) = open {
                    veiled = veiled.open(open, p.top_bar_button_open).mark(p.accent_text);
                }
                veiled.into()
            }
        };
        let focusable = Focusable::new(content, on_press, radius).ring(ring);
        match label {
            // iced 0.14 exposes nothing to screen readers: the label of an icon-only button
            // shows as a tooltip on hover, until AccessKit (see docs/sherlock-ui.md).
            Some(label) => tooltip(
                focusable,
                container(body(label))
                    .padding(metrics::MENU_PADDING)
                    .style(theme::tooltip),
                tooltip::Position::Bottom,
            )
            .into(),
            None => focusable.into(),
        }
    }
}

/// The background a control's style gives in `status`, as a plain color.
fn fill_of(style: &StyleFn<'_>, status: button::Status) -> Option<iced::Color> {
    match style(&theme::theme(), status).background {
        Some(iced::Background::Color(c)) => Some(c),
        _ => None,
    }
}

/// The color a control fades to on hover: only for an enabled control, and not when the
/// gallery forces its state.
fn hover_fill(style: &StyleFn<'_>, forced: bool, enabled: bool) -> Option<iced::Color> {
    if forced || !enabled {
        return None;
    }
    fill_of(style, button::Status::Hovered)
}

/// A button of a program's own, with its own style, that sinks when pressed as the kit's
/// controls do (lot UX-32): `metrics::PRESS_SCALE`, a quick click and a key shown whole, no
/// shrink under « Réduire les animations ». Its colors stay its style's. A disabled one is
/// left as it is.
pub fn pressable<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    enabled: bool,
) -> Element<'a, Message> {
    if !enabled {
        return content.into();
    }
    crate::animated::hoverable(content, color::TRANSPARENT, 0.0)
        .press_scale(metrics::PRESS_SCALE)
        .into()
}

/// A clickable area that has no press color of its own (a `mouse_area` around a picture and
/// a title, a menu's header), lot UX-32c: it sinks as `pressable` does and takes the press
/// veil of the palette over its corners of `radius`, so that a click is seen under « Réduire
/// les animations » too. Nothing is drawn until a press.
pub fn pressable_area<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    radius: f32,
) -> Element<'a, Message> {
    let veil = color::palette().pressed;
    // No hover veil: the press fades in from its own color, clear.
    crate::animated::hoverable(content, Color { a: 0.0, ..veil }, radius)
        .pressed(veil)
        .press_scale(metrics::PRESS_SCALE)
        .into()
}

/// A line of text that acts when clicked (« 2 autres notifications », « Afficher moins »),
/// lot UX-32c: in the secondary grey, the primary text under the pointer, back to its grey
/// and sunk under a press (`pressable`), so that a click is seen under « Réduire les
/// animations » too. `label` takes its color from here: give it none of its own.
pub fn text_link<'a, Message: Clone + 'a>(
    label: Text<'a>,
    on_press: Message,
) -> Element<'a, Message> {
    let link = button(label)
        .padding(0)
        .on_press(on_press)
        .style(|theme, status| {
            let p = theme::palette(theme);
            button::Style {
                text_color: match status {
                    button::Status::Hovered => p.text_primary.into(),
                    _ => p.text_secondary.into(),
                },
                ..button::Style::default()
            }
        });
    pressable(link, true)
}

/// Body text of the interface.
pub fn body<'a>(content: impl text::IntoFragment<'a>) -> Text<'a> {
    text(content)
        .font(typography::ui())
        .size(typography::ui_size())
}

/// Secondary text: description, value.
pub fn description<'a>(content: impl text::IntoFragment<'a>) -> Text<'a> {
    text(content)
        .font(typography::ui())
        .size(typography::description_size())
        .color(color::palette().text_secondary)
}

/// Page title, in Space Grotesk.
pub fn title<'a>(content: impl text::IntoFragment<'a>) -> Text<'a> {
    text(content)
        .font(typography::title())
        .size(typography::title_size())
}

/// Section label: small grey capitals.
pub fn section_label<'a>(content: &str) -> Text<'a> {
    text(content.to_uppercase())
        .font(typography::ui_semibold())
        .size(typography::section_label_size())
        .line_height(text::LineHeight::Relative(typography::LINE_HEIGHT))
        .color(color::palette().text_tertiary)
}

/// The SVG document of an icon, built once and for all: a view that draws hundreds of them
/// rebuilds neither the string nor its hash. A picture icon has one per reduction (lot E-20b).
fn handle(glyph: Icon, size: f32) -> svg::Handle {
    static HANDLES: std::sync::OnceLock<Vec<svg::Handle>> = std::sync::OnceLock::new();
    static PICTURES: std::sync::OnceLock<Vec<(Icon, u32, svg::Handle)>> =
        std::sync::OnceLock::new();
    if glyph.pictures().is_some() {
        let side = Icon::picture_side(size);
        let all = PICTURES.get_or_init(|| {
            Icon::ALL
                .into_iter()
                .filter(|i| i.pictures().is_some())
                .flat_map(|i| {
                    crate::icon::PICTURE_SIDES.map(|s| {
                        let document = i.svg_at(s as f32 / 2.0).into_bytes();
                        (i, s, svg::Handle::from_memory(document))
                    })
                })
                .collect()
        });
        return all
            .iter()
            .find(|(i, s, _)| *i == glyph && *s == side)
            .map(|(_, _, h)| h.clone())
            .unwrap_or_else(|| svg::Handle::from_memory(glyph.svg_at(size).into_bytes()));
    }
    let all = HANDLES.get_or_init(|| {
        Icon::ALL
            .iter()
            .map(|i| svg::Handle::from_memory(i.svg().into_bytes()))
            .collect()
    });
    Icon::ALL
        .iter()
        .position(|i| *i == glyph)
        .and_then(|p| all.get(p))
        .cloned()
        .unwrap_or_else(|| svg::Handle::from_memory(glyph.svg().into_bytes()))
}

/// Line icon, in the given color. It fades with what is around it (`color::icon_opacity`).
/// A round dot of `color` (lot UX-24a), before what is live in the bar: a screen shared, files
/// with Apple devices. Drawn, not the « ● » of a font, whose size and place in its line change
/// from one font to the next.
pub fn dot<'a, Message: 'a>(color: Color) -> Element<'a, Message> {
    container(iced::widget::Space::new().width(DOT).height(DOT))
        .style(move |_| container::Style {
            background: Some(iced::Color::from(color).into()),
            border: iced::Border::default().rounded(DOT / 2.0),
            ..container::Style::default()
        })
        .into()
}

/// The side of `dot`.
pub const DOT: f32 = 8.0;

pub fn icon<'a>(icon: Icon, size: f32, tint: Color) -> Svg<'a> {
    svg(handle(icon, size))
        .width(size)
        .height(size)
        .opacity(color::icon_opacity(tint))
        .style(move |_, _| svg::Style {
            color: Some(tint.into()),
        })
}

fn label_button<'a, Message: Clone + 'a>(
    label: &'a str,
    font: iced::Font,
    style: fn(&Theme, button::Status) -> button::Style,
    on_press: Option<Message>,
) -> Control<'a, Message> {
    let content = container(body(label).font(font)).center_y(Length::Fill);
    let mut control = Control::new(content, style, on_press, metrics::BUTTON_RADIUS);
    control.button = control
        .button
        .height(metrics::BUTTON_HEIGHT)
        .padding([0.0, metrics::BUTTON_PADDING]);
    control
}

fn block_button<'a, Message: Clone + 'a>(
    label: &'a str,
    font: iced::Font,
    style: fn(&Theme, button::Status) -> button::Style,
    on_press: Option<Message>,
) -> Control<'a, Message> {
    let content = container(body(label).font(font)).center(Length::Fill);
    let mut control = Control::new(content, style, on_press, metrics::BUTTON_RADIUS);
    control.button = control
        .button
        .width(Length::Fill)
        .height(metrics::BUTTON_HEIGHT)
        .padding(0);
    control
}

/// Full-width primary button, centred label (preview panel).
pub fn primary_block<'a, Message: Clone + 'a>(
    label: &'a str,
    on_press: Option<Message>,
) -> Control<'a, Message> {
    block_button(label, typography::ui_semibold(), theme::primary, on_press)
}

/// Full-width secondary button, centred label.
pub fn secondary_block<'a, Message: Clone + 'a>(
    label: &'a str,
    on_press: Option<Message>,
) -> Control<'a, Message> {
    block_button(label, typography::ui(), theme::secondary, on_press)
}

/// Icon button of a toolbar (back, forward): veiled background when it acts, faded when it
/// can do nothing. `label` is mandatory.
pub fn toolbar_button<'a, Message: Clone + 'a>(
    glyph: Icon,
    label: &'a str,
    on_press: Option<Message>,
) -> Control<'a, Message> {
    toolbar_toggle(glyph, label, false, on_press)
}

/// `toolbar_button` that is on or off (a conversation pinned): its glyph in the accent while
/// it is on. `label` says what a click does.
pub fn toolbar_toggle<'a, Message: Clone + 'a>(
    glyph: Icon,
    label: &'a str,
    on: bool,
    on_press: Option<Message>,
) -> Control<'a, Message> {
    let tint = if on {
        color::palette().accent_text
    } else if on_press.is_some() {
        color::palette().text_primary
    } else {
        color::palette().text_tertiary
    };
    let content = container(icon(glyph, metrics::ICON_SIZE, tint)).center(Length::Fill);
    let mut control = Control::new(
        content,
        theme::toolbar_button,
        on_press,
        metrics::ICON_BUTTON_RADIUS,
    );
    control.button = control
        .button
        .width(metrics::ICON_BUTTON)
        .height(metrics::ICON_BUTTON)
        .padding(0);
    control.label = Some(label);
    control
}

/// Search field: the magnifier on the left, inside the field. `id` lets the caller focus it.
pub fn search_field<'a, Message: Clone + 'a>(
    placeholder: &str,
    value: &str,
    on_input: Option<fn(String) -> Message>,
    id: impl Into<iced::widget::Id>,
    width: f32,
) -> Element<'a, Message> {
    search_field_submit(placeholder, value, on_input, None, id, width)
}

/// `search_field`, with `on_submit` sent by Enter.
pub fn search_field_submit<'a, Message: Clone + 'a>(
    placeholder: &str,
    value: &str,
    on_input: Option<fn(String) -> Message>,
    on_submit: Option<Message>,
    id: impl Into<iced::widget::Id>,
    width: f32,
) -> Element<'a, Message> {
    let inset = metrics::FIELD_PADDING + metrics::ICON_SIZE_SMALL + metrics::SEARCH_ICON_GAP;
    let line = typography::ui_size() * typography::LINE_HEIGHT;
    let vertical = (metrics::FIELD_HEIGHT - line) / 2.0;
    let field = text_field(placeholder, value, on_input)
        .id(id)
        .width(width)
        .on_submit_maybe(on_submit)
        .padding(Padding {
            top: vertical,
            bottom: vertical,
            left: inset,
            right: metrics::FIELD_PADDING,
        });
    let glass = container(icon(
        Icon::Search,
        metrics::ICON_SIZE_SMALL,
        color::palette().text_tertiary,
    ))
    .padding(Padding {
        left: metrics::FIELD_PADDING,
        ..Padding::ZERO
    })
    .height(metrics::FIELD_HEIGHT)
    .center_y(metrics::FIELD_HEIGHT);
    iced::widget::stack![field, glass].into()
}

/// Primary button, green.
pub fn primary_button<'a, Message: Clone + 'a>(
    label: &'a str,
    on_press: Option<Message>,
) -> Control<'a, Message> {
    label_button(label, typography::ui_semibold(), theme::primary, on_press)
}

/// Secondary button, outlined.
pub fn secondary_button<'a, Message: Clone + 'a>(
    label: &'a str,
    on_press: Option<Message>,
) -> Control<'a, Message> {
    label_button(label, typography::ui(), theme::secondary, on_press)
}

/// Destructive button: secondary, salmon text. To empty, delete, discard.
pub fn danger_button<'a, Message: Clone + 'a>(
    label: &'a str,
    on_press: Option<Message>,
) -> Control<'a, Message> {
    label_button(label, typography::ui(), theme::danger, on_press)
}

/// Icon-only button. `label` is mandatory: it is its name for whoever cannot see the icon.
pub fn icon_button<'a, Message: Clone + 'a>(
    glyph: Icon,
    label: &'a str,
    on_press: Option<Message>,
) -> Control<'a, Message> {
    let tint = if on_press.is_some() {
        color::palette().text_secondary
    } else {
        color::palette().text_tertiary
    };
    let content = container(icon(glyph, metrics::ICON_SIZE, tint)).center(Length::Fill);
    let mut control = Control::new(
        content,
        theme::icon_button,
        on_press,
        metrics::ICON_BUTTON_RADIUS,
    );
    control.button = control
        .button
        .width(metrics::ICON_BUTTON)
        .height(metrics::ICON_BUTTON)
        .padding(0);
    control.label = Some(label);
    control
}

/// Toggle of 44 by 26. `on_toggle` receives the new value. Switched, its knob slides on a
/// spring and its track fades (`animated::Switch`).
pub fn toggle<'a, Message: Clone + 'a>(
    on: bool,
    on_toggle: Option<fn(bool) -> Message>,
) -> Control<'a, Message> {
    toggle_to(on, on_toggle.map(|f| f(!on)))
}

/// The same toggle, for one switch among others of a list: `on_press` is the message of the
/// value it switches to, `None` disabled.
pub fn toggle_to<'a, Message: Clone + 'a>(
    on: bool,
    on_press: Option<Message>,
) -> Control<'a, Message> {
    let mut control = Control::new(
        space(),
        theme::toggle_press,
        on_press.clone(),
        metrics::TOGGLE_HEIGHT / 2.0,
    );
    control.button = toggle_button(on, on_press.is_some(), None, on_press);
    control.toggle = Some(on);
    control
}

/// The button around a switch: it takes the clicks, the switch draws everything.
fn toggle_button<'a, Message: Clone + 'a>(
    on: bool,
    enabled: bool,
    forced: Option<button::Status>,
    on_press: Option<Message>,
) -> Button<'a, Message> {
    let switch = crate::animated::switch(on, enabled).forced(forced);
    button(switch)
        .on_press_maybe(on_press)
        .width(metrics::TOGGLE_WIDTH)
        .height(metrics::TOGGLE_HEIGHT)
        .padding(0)
}

/// What follows the label of a menu entry, on the right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trailing<'a> {
    None,
    /// Keyboard shortcut, such as « Super+M ».
    Shortcut(&'a str),
    /// Opens a submenu, on the right.
    Submenu,
    /// Active choice.
    Checked,
    /// A green badge, such as the number of updates waiting.
    Badge(&'a str),
}

/// Menu entry 30 high, across the full width of the menu.
pub fn menu_item<'a, Message: Clone + 'a>(
    label: &'a str,
    trailing: Trailing<'a>,
    on_press: Option<Message>,
) -> Control<'a, Message> {
    menu_item_with(None, label, trailing, on_press)
}

/// Menu entry with a leading picture, such as an application's icon (`metrics::ICON_SIZE`).
pub fn menu_item_with<'a, Message: Clone + 'a>(
    leading: Option<Element<'a, Message>>,
    label: &'a str,
    trailing: Trailing<'a>,
    on_press: Option<Message>,
) -> Control<'a, Message> {
    let end: Element<'a, Message> = match trailing {
        Trailing::None => space().into(),
        Trailing::Shortcut(keys) => text(keys)
            .font(typography::ui())
            .size(typography::small_size())
            .color(color::palette().text_tertiary)
            .into(),
        Trailing::Submenu => icon(
            Icon::Chevron,
            metrics::ICON_SIZE_SMALL,
            color::palette().text_secondary,
        )
        .into(),
        Trailing::Checked => icon(
            Icon::Check,
            metrics::ICON_SIZE_SMALL,
            color::palette().accent_text,
        )
        .into(),
        Trailing::Badge(count) => badge(count, theme::Tone::Success, false),
    };
    // A label too long for the menu ends with « … », before what follows it.
    let label = ellipsis(label).width(Length::Fill);
    let start: Element<'a, Message> = match leading {
        Some(leading) => row![leading, label]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .into(),
        None => label.into(),
    };
    let line = row![start, end]
        .spacing(metrics::GAP_INLINE)
        .align_y(Alignment::Center)
        .height(Length::Fill);
    let mut control = Control::new(line, theme::menu_item, on_press, metrics::MENU_ITEM_RADIUS);
    control.button = control
        .button
        .width(Length::Fill)
        .height(metrics::MENU_ITEM_HEIGHT)
        .padding([0.0, metrics::MENU_ITEM_PADDING]);
    control
}

/// What stands before the label of a menu entry that can be checked (lot D-36).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// Nothing, but the room: the labels of a menu stay aligned.
    Blank,
    /// A check mark.
    Check,
    /// The dot of the chosen one among several.
    Radio,
}

/// The mark of a menu entry, in a column of `metrics::MENU_MARK_COLUMN`, in the color of the
/// text: faded with a disabled entry.
pub fn menu_mark<'a, Message: 'a>(mark: Mark, enabled: bool) -> Element<'a, Message> {
    let p = color::palette();
    let tint = if enabled {
        p.text_primary
    } else {
        p.text_tertiary
    };
    let content: Element<'a, Message> = match mark {
        Mark::Blank => space().into(),
        Mark::Check => icon(Icon::Check, metrics::ICON_SIZE_SMALL, tint).into(),
        Mark::Radio => container(space())
            .width(metrics::MENU_RADIO_DOT)
            .height(metrics::MENU_RADIO_DOT)
            .style(move |_| container::Style {
                background: Some(iced::Background::Color(tint.into())),
                border: iced::border::rounded(metrics::MENU_RADIO_DOT / 2.0),
                ..container::Style::default()
            })
            .into(),
    };
    container(content)
        .width(metrics::MENU_MARK_COLUMN)
        .center_x(metrics::MENU_MARK_COLUMN)
        .center_y(Length::Fill)
        .into()
}

/// Marks a menu entry as open: its submenu is shown.
pub fn open<'a, Message: Clone + 'a>(mut item: Control<'a, Message>) -> Control<'a, Message> {
    item.style = Box::new(theme::menu_item_open);
    item
}

/// Line between two groups of menu entries.
pub fn menu_separator<'a, Message: 'a>() -> Element<'a, Message> {
    let (top, side) = metrics::MENU_SEPARATOR_MARGIN;
    let line = container(space())
        .width(Length::Fill)
        .height(metrics::BORDER_WIDTH)
        .style(theme::separator);
    container(line).padding(Padding::from([top, side])).into()
}

/// Menu or submenu: menu glass, entries in a column.
pub fn menu<'a, Message: 'a>(
    entries: impl IntoIterator<Item = Element<'a, Message>>,
    width: f32,
) -> Container<'a, Message> {
    container(iced::widget::Column::with_children(entries))
        .width(width)
        .padding(metrics::MENU_PADDING)
        .style(theme::menu)
}

/// A menu floating over a window, over its shadow (`surface::Shadowed`): context menus.
/// A menu that fills its own surface (the bar's) uses `menu`, and lays its shadow itself.
pub fn floating_menu<'a, Message: 'a>(
    entries: impl IntoIterator<Item = Element<'a, Message>>,
    width: f32,
) -> Element<'a, Message> {
    crate::surface::shadowed(
        menu(entries, width),
        metrics::MENU_RADIUS,
        crate::surface::Elevation::Menu,
    )
    .into()
}

/// Text field 32 high. Without `on_input`, it is disabled.
pub fn text_field<'a, Message: Clone + 'a>(
    placeholder: &str,
    value: &str,
    on_input: Option<fn(String) -> Message>,
) -> TextInput<'a, Message> {
    let line = typography::ui_size() * typography::LINE_HEIGHT;
    let vertical = (metrics::FIELD_HEIGHT - line) / 2.0;
    text_input(placeholder, value)
        .on_input_maybe(on_input)
        .font(typography::ui())
        .size(typography::ui_size())
        .line_height(text::LineHeight::Relative(typography::LINE_HEIGHT))
        .padding([vertical, metrics::FIELD_PADDING])
        .style(theme::text_field)
}

/// Line between two rows of a card.
pub fn divider<'a, Message: 'a>() -> Element<'a, Message> {
    container(space())
        .width(Length::Fill)
        .height(metrics::BORDER_WIDTH)
        .style(theme::divider)
        .into()
}

/// Setting row of the « Réglages » design board: label, help below, control on the right.
pub fn setting_row<'a, Message: Clone + 'a>(
    label: &'a str,
    help: &'a str,
    control: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    let help = text(help)
        .font(typography::ui())
        .size(typography::small_size())
        .color(color::palette().text_secondary);
    row![
        column![body(label).font(typography::ui_medium()), help],
        space::horizontal(),
        control.into(),
    ]
    .align_y(Alignment::Center)
    .spacing(metrics::GAP_ROW)
    .height(metrics::SETTING_ROW_HEIGHT)
    .into()
}

/// Card laid in a window.
pub fn card<'a, Message: 'a>(content: impl Into<Element<'a, Message>>) -> Container<'a, Message> {
    let (vertical, horizontal) = metrics::CARD_PADDING;
    container(content)
        .padding([vertical, horizontal])
        .style(theme::card)
}

/// `card` on the width of its place, over its soft shadow (`Elevation::Card`): the pages of
/// Control Room, where cards lie on the page and must stand out from it.
pub fn raised_card<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    crate::surface::shadowed(
        card(content).width(Length::Fill),
        metrics::CARD_RADIUS,
        crate::surface::Elevation::Card,
    )
    .into()
}

/// Floating glass panel.
pub fn glass_panel<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
) -> Container<'a, Message> {
    container(content)
        .padding(metrics::PANEL_PADDING)
        .style(theme::glass)
}

/// A glass panel of the given width over its shadow: dialogs.
pub fn floating_panel<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    width: f32,
) -> Element<'a, Message> {
    crate::surface::shadowed(
        glass_panel(content).width(width),
        metrics::PANEL_RADIUS,
        crate::surface::Elevation::Panel,
    )
    .into()
}

/// Marks a menu entry as destructive: salmon text (Evidence mock-up).
pub fn danger<'a, Message: Clone + 'a>(mut item: Control<'a, Message>) -> Control<'a, Message> {
    item.style = Box::new(theme::menu_item_danger);
    item
}

/// Entry of a side navigation: icon, label, optional counter on the right.
pub fn nav_item<'a, Message: Clone + 'a>(
    glyph: Icon,
    label: impl text::IntoFragment<'a>,
    count: Option<String>,
    active: bool,
    on_press: Option<Message>,
) -> Control<'a, Message> {
    let tint = if active {
        color::palette().text_primary
    } else {
        color::palette().text_secondary
    };
    nav_item_with(
        icon(glyph, metrics::ICON_SIZE, tint),
        label,
        count,
        active,
        on_press,
    )
}

/// A `nav_item` with a picture of its own in place of the glyph, `metrics::ICON_SIZE` square:
/// a filled folder (lot E-16).
pub fn nav_item_with<'a, Message: Clone + 'a>(
    picture: impl Into<Element<'a, Message>>,
    label: impl text::IntoFragment<'a>,
    count: Option<String>,
    active: bool,
    on_press: Option<Message>,
) -> Control<'a, Message> {
    let font = if active {
        typography::ui_semibold()
    } else {
        typography::ui()
    };
    // One line: a larger text (lot PZ-06) never wraps over the next entry.
    let label = body(label).font(font).wrapping(text::Wrapping::None);
    let mut line = row![picture.into(), label]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center)
        .height(Length::Fill);
    if let Some(count) = count {
        line = line
            .push(space::horizontal())
            .push(body(count).color(color::palette().text_tertiary));
    }
    let mut control = Control::new(
        line,
        theme::nav_item(active),
        on_press,
        metrics::NAV_ITEM_RADIUS,
    );
    control.button = control
        .button
        .width(Length::Fill)
        .height(metrics::NAV_ITEM_HEIGHT)
        .padding([0.0, metrics::NAV_ITEM_PADDING]);
    control
}

/// Same as `nav_item`, with a label computed by the caller (a volume name cut to fit).
pub fn nav_item_owned<'a, Message: Clone + 'a>(
    glyph: Icon,
    label: String,
    count: Option<String>,
    active: bool,
    on_press: Option<Message>,
) -> Control<'a, Message> {
    nav_item(glyph, label, count, active, on_press)
}

/// Section label of a side navigation, with its padding.
pub fn nav_section<'a, Message: 'a>(label: &str) -> Element<'a, Message> {
    let (top, side, bottom) = metrics::NAV_SECTION_PADDING;
    container(section_label(label))
        .padding(Padding {
            top,
            right: side,
            bottom,
            left: side,
        })
        .into()
}

/// Status badge, like the git status of a file. `selected`: placed on a selected row.
pub fn badge<'a, Message: 'a>(
    label: &'a str,
    tone: theme::Tone,
    selected: bool,
) -> Element<'a, Message> {
    let (vertical, horizontal) = metrics::BADGE_PADDING;
    container(
        text(label)
            .font(typography::ui())
            .size(typography::badge_size()),
    )
    .padding([vertical, horizontal])
    .style(theme::badge(tone, selected))
    .into()
}

/// Green badge in the code font, like the git branch.
pub fn branch_chip<'a, Message: 'a>(label: String) -> Element<'a, Message> {
    let (vertical, horizontal) = metrics::BRANCH_CHIP_PADDING;
    container(
        text(label)
            .font(typography::code())
            .size(typography::code_small_size()),
    )
    .padding([vertical, horizontal])
    .style(theme::branch_chip)
    .into()
}

/// The three window buttons in their pill: minimize, maximize, close.
pub fn window_controls<'a, Message: Clone + 'a>(
    labels: [&'a str; 3],
    on_press: [Message; 3],
) -> Element<'a, Message> {
    let glyphs = [Icon::Minimize, Icon::Maximize, Icon::Close];
    let (width, height) = metrics::WINDOW_BUTTON;
    let buttons = glyphs
        .into_iter()
        .zip(labels)
        .zip(on_press)
        .map(|((glyph, label), message)| {
            let content = container(icon(
                glyph,
                metrics::ICON_SIZE_SMALL,
                color::palette().text_secondary,
            ))
            .center(Length::Fill);
            let mut control = Control::new(
                content,
                theme::window_button,
                Some(message),
                metrics::WINDOW_BUTTON_RADIUS,
            );
            control.button = control.button.width(width).height(height).padding(0);
            control.label = Some(label);
            control.into()
        });
    container(iced::widget::Row::with_children(buttons).spacing(metrics::GAP_TIGHT))
        .padding(metrics::WINDOW_CONTROLS_PADDING)
        .style(theme::window_controls)
        .into()
}

/// Clickable breadcrumb segment. The current folder is semibold.
pub fn crumb<'a, Message: Clone + 'a>(
    label: String,
    current: bool,
    on_press: Option<Message>,
) -> Control<'a, Message> {
    let font = if current {
        typography::ui_semibold()
    } else {
        typography::ui()
    };
    let mut control = Control::new(
        body(label).font(font),
        theme::crumb(current),
        on_press,
        metrics::CRUMB_RADIUS,
    );
    let (vertical, horizontal) = metrics::CRUMB_PADDING;
    control.button = control.button.padding([vertical, horizontal]);
    control
}

/// Column header of a list, clickable to sort. `sorted` gives the sort direction when the
/// list is sorted on this column: true for ascending.
pub fn column_header<'a, Message: Clone + 'a>(
    label: &str,
    sorted: Option<bool>,
    on_press: Option<Message>,
) -> Control<'a, Message> {
    let label = text(label.to_uppercase())
        .font(typography::ui_semibold())
        .size(typography::column_header_size());
    let mut line = row![label]
        .spacing(metrics::GAP_TIGHT)
        .align_y(Alignment::Center);
    if let Some(ascending) = sorted {
        let glyph = if ascending {
            Icon::SortUp
        } else {
            Icon::SortDown
        };
        line = line.push(icon(
            glyph,
            metrics::ICON_SIZE_TINY,
            color::palette().text_tertiary,
        ));
    }
    let mut control = Control::new(line, theme::column_header, on_press, 0.0);
    control.button = control.button.padding(0);
    control
}

/// Role of a piece of code: its colour in a snippet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeRole {
    Plain,
    /// Keyword, in light blue as in the mock-ups.
    Keyword,
    /// Comment, in the grey of line numbers.
    Comment,
}

impl CodeRole {
    /// Its colour in the active theme.
    pub fn color(self) -> Color {
        match self {
            Self::Plain => color::palette().text_code,
            Self::Keyword => color::palette().blue_light,
            Self::Comment => color::palette().text_line_number,
        }
    }
}

/// Code snippet or start of a text file, in JetBrains Mono: one line per entry, each made of
/// pieces coloured by their role.
pub fn code_block<'a, Message: 'a>(lines: &'a [Vec<(String, CodeRole)>]) -> Container<'a, Message> {
    let lines = lines.iter().map(|line| {
        let spans: Vec<iced::widget::text::Span<'a, (), iced::Font>> = line
            .iter()
            .map(|(piece, role)| iced::widget::span(piece.as_str()).color(role.color()))
            .collect();
        iced::widget::rich_text(spans)
            .font(typography::code())
            .size(typography::code_small_size())
            .line_height(text::LineHeight::Absolute(
                typography::code_line_height().into(),
            ))
            .wrapping(text::Wrapping::None)
            .into()
    });
    let (vertical, horizontal) = metrics::CODE_BLOCK_PADDING;
    // No clip: the caller cuts the lines to the width (`metrics::PREVIEW_COLUMNS`), since a
    // clip costs the software renderer a full mask on every frame.
    container(iced::widget::Column::with_children(lines))
        .padding([vertical, horizontal])
        .width(Length::Fill)
        .style(theme::code_block)
}

/// Workspace chip in the top bar, green when the workspace is active.
pub fn chip<'a, Message: Clone + 'a>(
    label: impl text::IntoFragment<'a>,
    active: bool,
    on_press: Option<Message>,
) -> Control<'a, Message> {
    workspace_chip(label, active, true, on_press)
}

/// Workspace chip in the top bar, green when the workspace is active, bare when it holds no
/// window (`theme::workspace_chip`).
pub fn workspace_chip<'a, Message: Clone + 'a>(
    label: impl text::IntoFragment<'a>,
    active: bool,
    occupied: bool,
    on_press: Option<Message>,
) -> Control<'a, Message> {
    let font = if active {
        typography::ui_semibold()
    } else {
        typography::ui()
    };
    let content = container(body(label).font(font)).center_y(Length::Fill);
    let style = theme::workspace_chip(active, occupied);
    let mut control = Control::new(content, style, on_press, metrics::CHIP_RADIUS);
    control.button = control
        .button
        .height(metrics::CHIP_HEIGHT)
        .padding([0.0, metrics::CHIP_PADDING]);
    control
}

/// Logo symbol, without its square, at the given size. The bare symbol has no optical
/// version: it fills its frame and reads at 16 px.
pub fn logo<'a>(version: Logo, size: f32) -> Svg<'a> {
    svg(svg::Handle::from_memory(version.bare().as_bytes()))
        .width(size)
        .height(size)
        .opacity(color::opacity())
}

/// Logo in its square, at the given size: the optical version at 32 px and below.
pub fn logo_square<'a>(version: Logo, size: f32) -> Svg<'a> {
    svg(svg::Handle::from_memory(version.square(size).as_bytes()))
        .width(size)
        .height(size)
        .opacity(color::opacity())
}

/// Sherlock button of the top bar: the color logo symbol, its ring and dot in the colors of
/// the palette shown.
pub fn sherlock_button<'a, Message: Clone + 'a>(
    open: bool,
    on_press: Option<Message>,
) -> Control<'a, Message> {
    let (width, height) = metrics::SHERLOCK_BUTTON;
    // One logo per step of a fade, built once.
    static LOGOS: std::sync::OnceLock<Vec<svg::Handle>> = std::sync::OnceLock::new();
    let logos = LOGOS.get_or_init(|| {
        (0..=color::MIX_STEPS)
            .map(|s| svg::Handle::from_memory(Logo::bare_in(Palette::at_step(s)).into_bytes()))
            .collect()
    });
    let step = usize::from(color::mix_step().min(color::MIX_STEPS));
    let glyph = svg(logos[step].clone())
        .width(metrics::SHERLOCK_GLYPH)
        .height(metrics::SHERLOCK_GLYPH)
        .opacity(color::opacity());
    let content = container(glyph).center(Length::Fill);
    let mut control = Control::new(
        content,
        theme::sherlock_button(false),
        on_press,
        metrics::SHERLOCK_BUTTON_RADIUS,
    );
    control.button = control.button.width(width).height(height).padding(0);
    // Its menu open: a veil and the green mark, faded in and out like the panels' buttons.
    control.open = Some(open);
    control.press_scale = crate::panels::BAR_PRESS_SCALE;
    control
}

/// Top bar indicator: an icon, followed by its value if there is one.
pub fn status<'a, Message: 'a>(
    glyph: Icon,
    value: Option<String>,
    tint: Color,
) -> Element<'a, Message> {
    let mut line = row![icon(glyph, metrics::STATUS_ICON, tint)]
        .spacing(metrics::STATUS_ICON_GAP)
        .align_y(Alignment::Center);
    if let Some(value) = value {
        line = line.push(body(value).color(tint));
    }
    line.into()
}

/// A warning (lot E-20b): the author's triangle, then the line, both in the salmon of a text,
/// darker on the light theme, as the warnings of the installer and of the settings.
pub fn warning<'a, Message: 'a>(line: impl text::IntoFragment<'a>) -> Element<'a, Message> {
    let tint = color::palette().salmon_text;
    row![
        icon(Icon::Warning, metrics::ICON_SIZE, tint),
        body(line).color(tint)
    ]
    .spacing(metrics::GAP_ICON)
    .align_y(Alignment::Center)
    .into()
}

/// A failure said in our words (lot UX-08): the sentence, in the salmon of a text, then
/// « Détails », a quiet toggle that unfolds the line of the program that failed, when there
/// is one. That line is the tool's own, in English and written for who made the tool: it is
/// never the sentence, and never thrown away either, since it is what a bug report needs.
///
/// `open` is the caller's state, `toggle` the message of the toggle.
pub fn failure<'a, Message: Clone + 'a>(
    sentence: impl text::IntoFragment<'a>,
    raw: Option<&'a str>,
    open: bool,
    toggle: Message,
) -> Element<'a, Message> {
    let p = color::palette();
    let mut all = column![body(sentence).color(p.salmon_text)].spacing(metrics::GAP_TIGHT * 2.0);
    let Some(raw) = raw.map(str::trim).filter(|raw| !raw.is_empty()) else {
        return all.into();
    };
    let (chevron, label) = if open {
        (Icon::ChevronDown, FAILURE_DETAILS_HIDE)
    } else {
        (Icon::Chevron, FAILURE_DETAILS)
    };
    let details = button(
        row![
            icon(chevron, metrics::ICON_SIZE_SMALL, p.text_secondary),
            body(label.get()).color(p.text_secondary),
        ]
        .spacing(metrics::GAP_TIGHT * 2.0)
        .align_y(Alignment::Center),
    )
    .on_press(toggle.clone())
    .padding([metrics::GAP_TIGHT, metrics::GAP_TIGHT * 2.0])
    .style(theme::icon_button);
    all = all.push(Focusable::new(
        pressable(details, true),
        Some(toggle),
        metrics::ICON_BUTTON_RADIUS,
    ));
    if open {
        all = all.push(
            container(
                text(raw)
                    .font(typography::code())
                    .size(typography::code_small_size())
                    .color(p.text_secondary),
            )
            .padding(metrics::GAP_INLINE)
            .width(Length::Fill)
            .style(theme::inset),
        );
    }
    all.into()
}

/// The toggle of `failure`, folded and unfolded.
pub const FAILURE_DETAILS: crate::i18n::Tr = crate::i18n::Tr("common-details");
pub const FAILURE_DETAILS_HIDE: crate::i18n::Tr = crate::i18n::Tr("common-details-hide");

/// A live icon of the bar (`icon::wifi_svg`, `sound_svg`, `bluetooth_svg`): it fades from one
/// level or state to the next; several documents are shown in turn (a Wi-Fi connecting).
pub fn live_icon<'a, Message: 'a>(frames: Vec<String>, tint: Color) -> Element<'a, Message> {
    crate::animated::glyph_fade(frames, metrics::STATUS_ICON, tint).into()
}

/// A live icon of the bar at `size`: `metrics::STATUS_ICON_WIDE` for the wide and low drawings
/// (Wi-Fi, battery), so that they look as large as the others.
pub fn live_icon_sized<'a, Message: 'a>(
    frames: Vec<String>,
    size: f32,
    tint: Color,
) -> Element<'a, Message> {
    crate::animated::glyph_fade(frames, size, tint).into()
}

/// The battery of the bar, filled to `percent` with its mark (`icon::battery_svg`), and its
/// value, in `tint`. A new level fades in over the last one.
pub fn battery<'a, Message: 'a>(
    percent: u8,
    mark: crate::icon::BatteryMark,
    value: Option<String>,
    tint: Color,
) -> Element<'a, Message> {
    let gauge = live_icon_sized(
        vec![crate::icon::battery_svg(percent, mark)],
        metrics::STATUS_ICON_WIDE,
        tint,
    );
    let mut line = row![gauge]
        .spacing(metrics::STATUS_ICON_GAP)
        .align_y(Alignment::Center);
    if let Some(value) = value {
        line = line.push(body(value).color(tint));
    }
    line.into()
}

/// Menu header: Sherlock's head in its tile, title and subtitle.
pub fn menu_header<'a, Message: 'a>(
    title: impl text::IntoFragment<'a>,
    subtitle: &'a str,
) -> Element<'a, Message> {
    let avatar = svg(svg::Handle::from_memory(
        crate::app_icon::AppIcon::Sherlock.svg().as_bytes(),
    ))
    .width(metrics::MENU_AVATAR)
    .height(metrics::MENU_AVATAR)
    .opacity(color::opacity());
    let subtitle = text(subtitle)
        .font(typography::ui())
        .size(typography::small_size())
        .color(color::palette().text_secondary);
    let (top, side, bottom) = metrics::MENU_HEADER_PADDING;
    row![
        avatar,
        column![body(title).font(typography::ui_semibold()), subtitle]
    ]
    .spacing(metrics::GAP_ICON)
    .align_y(Alignment::Center)
    .padding(Padding {
        top,
        right: side,
        bottom,
        left: side,
    })
    .into()
}

/// A check box and its label, the whole row clickable (UI-01). Checked, its box fills green
/// and its check appears over a fade. `on_toggle` receives the new value.
pub fn checkbox<'a, Message: Clone + 'a>(
    label: &'a str,
    checked: bool,
    on_toggle: Option<fn(bool) -> Message>,
) -> Control<'a, Message> {
    let enabled = on_toggle.is_some();
    choice(
        crate::controls::check(checked, enabled).into(),
        label,
        on_toggle.map(|f| f(!checked)),
    )
}

/// A check box whose click sends `on_press`, already made for the new value: for a list of
/// them, where a `fn(bool)` cannot say which one (the file picker's choices, lot D-75).
pub fn checkbox_sending<'a, Message: Clone + 'a>(
    label: &'a str,
    checked: bool,
    on_press: Option<Message>,
) -> Control<'a, Message> {
    let enabled = on_press.is_some();
    choice(
        crate::controls::check(checked, enabled).into(),
        label,
        on_press,
    )
}

/// A radio button and its label (UI-01): chosen, its ring fills green and its dot grows.
pub fn radio<'a, Message: Clone + 'a>(
    label: &'a str,
    selected: bool,
    on_select: Option<Message>,
) -> Control<'a, Message> {
    let enabled = on_select.is_some();
    choice(
        crate::controls::radio(selected, enabled).into(),
        label,
        on_select,
    )
}

fn choice<'a, Message: Clone + 'a>(
    mark: Element<'a, Message>,
    label: &'a str,
    on_press: Option<Message>,
) -> Control<'a, Message> {
    // A long name (a sound output's) is cut with « … » on its one line.
    let line = row![mark, ellipsis(label)]
        .spacing(metrics::CHOICE_GAP)
        .align_y(Alignment::Center)
        .height(Length::Fill);
    let mut control = Control::new(line, theme::choice, on_press, metrics::CHOICE_RADIUS);
    control.button = control
        .button
        .height(metrics::CHOICE_HEIGHT)
        .padding([0.0, metrics::CHOICE_PADDING]);
    control
}

/// What an arrow key moves a slider by, out of 100.
pub const SLIDER_STEP: u8 = 5;

/// Where `arrow` takes a slider at `value`: right and up raise it, left and down lower it,
/// by `SLIDER_STEP`, between 0 and 100.
pub fn slider_step(value: u8, arrow: crate::focus::Arrow) -> u8 {
    use crate::focus::Arrow;
    match arrow {
        Arrow::Right | Arrow::Up => value.saturating_add(SLIDER_STEP).min(100),
        Arrow::Left | Arrow::Down => value.saturating_sub(SLIDER_STEP),
    }
}

/// Where `arrow` takes a choice at `index` among `count`: down and right to the next, up and
/// left to the one before, nothing at the ends. For a dropdown that has the focus (lot
/// UX-09): its choice changes in place, as a closed list does on most desktops.
pub fn choice_step(
    index: Option<usize>,
    count: usize,
    arrow: crate::focus::Arrow,
) -> Option<usize> {
    use crate::focus::Arrow;
    match (arrow, index) {
        (Arrow::Down | Arrow::Right, None) if count > 0 => Some(0),
        (Arrow::Down | Arrow::Right, Some(i)) if i + 1 < count => Some(i + 1),
        (Arrow::Up | Arrow::Left, Some(i)) if i > 0 => Some(i - 1),
        _ => None,
    }
}

/// A slider from 0 to 100, green up to its value (the Panels board's). Without `on_change`, a
/// faded rail that does nothing, the forbidden sign over it.
pub fn slider<'a, Message: Clone + 'a>(
    value: u8,
    on_change: Option<fn(u8) -> Message>,
) -> Element<'a, Message> {
    held_slider(value, on_change, None)
}

/// The same slider, telling `on_release` when the pointer lets it go: what an owner needs to
/// keep it from jumping under a change made elsewhere while it is held (lot D-35d).
pub fn held_slider<'a, Message: Clone + 'a>(
    value: u8,
    on_change: Option<fn(u8) -> Message>,
    on_release: Option<Message>,
) -> Element<'a, Message> {
    match on_change {
        Some(on_change) => {
            let slider = iced::widget::slider(0..=100u8, value, on_change)
                .style(theme::slider)
                .width(Length::Fill);
            let slider: Element<'a, Message> = match on_release.clone() {
                Some(message) => slider.on_release(message).into(),
                None => slider.into(),
            };
            // A stop of Tab (lot UX-09): the arrows move it by `SLIDER_STEP`, and tell the
            // owner it is let go after each step, as the pointer does.
            Focusable::stop(slider, metrics::BUTTON_RADIUS)
                .on_arrow(move |arrow| {
                    let to = slider_step(value, arrow);
                    (to != value).then(|| on_change(to))
                })
                .after_arrow(on_release)
                .into()
        }
        None => {
            let rail = container(space())
                .width(Length::Fill)
                .height(crate::panels::RAIL)
                .style(theme::rail_off);
            // The forbidden sign over the height of a control, not the 4 of the rail.
            crate::pointer::disabled(container(rail).center_y(crate::panels::ROW_BUTTON)).into()
        }
    }
}

/// A segmented control: each choice with its label, whether it is the one chosen, and what
/// choosing it does (nothing when it cannot be chosen). The cream thumb slides from one choice
/// to the other on a spring (UI-01).
pub fn segmented<'a, Message: Clone + 'a, Label: Into<&'a str>>(
    choices: Vec<(Label, bool, Option<Message>)>,
) -> Element<'a, Message> {
    use crate::panels::{SEGMENT_GAP, SEGMENT_HEIGHT, SEGMENT_RADIUS, SEGMENTED_PADDING};
    let count = choices.len();
    let chosen = choices.iter().position(|(_, active, _)| *active);
    let segments = choices.into_iter().map(|(label, active, on_press)| {
        let font = if active {
            typography::ui_semibold()
        } else {
            typography::ui()
        };
        let label = ellipsis(label.into()).font(font);
        let content = container(label).center(Length::Fill);
        let mut control = Control::new(content, theme::segment(active), on_press, SEGMENT_RADIUS);
        control.button = control
            .button
            .width(Length::Fill)
            .height(SEGMENT_HEIGHT)
            .padding(0);
        control.into()
    });
    let row = iced::widget::Row::with_children(segments).spacing(SEGMENT_GAP);
    let layers = iced::widget::stack![crate::controls::thumb(chosen, count), row];
    container(layers)
        .padding(SEGMENTED_PADDING)
        .width(Length::Fill)
        .style(theme::segmented_track)
        .into()
}

/// A segmented control of icons, as wide as `icon_segmented_width`: each choice with its
/// icon, its label (a tooltip), whether it is the one chosen, and what choosing it does. The
/// views of Evidence's toolbar (lot E-13). The thumb slides as in `segmented`.
pub fn icon_segmented<'a, Message: Clone + 'a>(
    choices: Vec<(Icon, &'a str, bool, Option<Message>)>,
) -> Element<'a, Message> {
    use crate::panels::{SEGMENT_GAP, SEGMENT_RADIUS, SEGMENTED_PADDING};
    let count = choices.len();
    let chosen = choices.iter().position(|(_, _, active, _)| *active);
    let side = metrics::ICON_BUTTON - 2.0 * SEGMENTED_PADDING;
    let segments = choices.into_iter().map(|(glyph, label, active, on_press)| {
        // As the labels of `theme::segment`: dark on the cream thumb.
        let p = color::palette();
        let tint = match (active, on_press.is_some()) {
            (true, _) => p.text_on_cream,
            (false, true) => p.text_secondary,
            (false, false) => p.text_tertiary,
        };
        let content = container(icon(glyph, metrics::ICON_SIZE, tint)).center(Length::Fill);
        let mut control = Control::new(content, theme::segment(active), on_press, SEGMENT_RADIUS);
        control.button = control.button.width(side).height(side).padding(0);
        control.label = Some(label);
        control.into()
    });
    let row = iced::widget::Row::with_children(segments).spacing(SEGMENT_GAP);
    let layers = iced::widget::stack![crate::controls::thumb(chosen, count), row];
    container(layers)
        .padding(SEGMENTED_PADDING)
        .width(icon_segmented_width(count))
        .style(theme::segmented_track)
        .into()
}

/// Width of an `icon_segmented` of `count` choices.
pub fn icon_segmented_width(count: usize) -> f32 {
    use crate::panels::{SEGMENT_GAP, SEGMENTED_PADDING};
    let side = metrics::ICON_BUTTON - 2.0 * SEGMENTED_PADDING;
    count as f32 * side + count.saturating_sub(1) as f32 * SEGMENT_GAP + 2.0 * SEGMENTED_PADDING
}

/// A picture among others to choose from (D-26a: a wallpaper): `content` veiled on hover like
/// a menu entry, with the focus ring and the pointing hand.
pub fn picture_choice<'a, Message: Clone + 'a>(
    content: impl Into<Element<'a, Message>>,
    radius: f32,
    on_press: Option<Message>,
) -> Control<'a, Message> {
    let mut control = Control::new(content, theme::menu_item, on_press, radius);
    control.button = control.button.padding(metrics::GAP_TIGHT);
    control
}

/// A dropdown menu (D-26a): the choice made and an arrow, drawn as a secondary button; the
/// choices open below it in a menu's glass. `width` includes the arrow.
pub fn dropdown<'a, T, Message>(
    choices: Vec<T>,
    chosen: Option<T>,
    on_choose: impl Fn(T) -> Message + 'a,
    width: f32,
) -> Element<'a, Message>
where
    T: ToString + PartialEq + Clone + 'a,
    Message: Clone + 'a,
{
    let line = typography::ui_size() * typography::LINE_HEIGHT;
    let vertical = (metrics::BUTTON_HEIGHT - line) / 2.0;
    let on_choose = std::rc::Rc::new(on_choose);
    let index = chosen
        .as_ref()
        .and_then(|c| choices.iter().position(|choice| choice == c));
    let all = choices.clone();
    let choose = on_choose.clone();
    let list = iced::widget::pick_list(choices, chosen, move |choice| on_choose(choice))
        .font(typography::ui())
        .text_size(typography::ui_size())
        .text_line_height(text::LineHeight::Relative(typography::LINE_HEIGHT))
        .padding([vertical, metrics::BUTTON_PADDING])
        .width(width)
        .style(theme::dropdown)
        .menu_style(theme::dropdown_menu);
    // A stop of Tab (lot UX-09): the arrows change the choice in place. iced's list opens
    // with the pointer only, and its menu reads no key.
    Focusable::stop(list, metrics::BUTTON_RADIUS)
        .on_arrow(move |arrow| {
            let to = choice_step(index, all.len(), arrow)?;
            all.get(to).cloned().map(|choice| choose(choice))
        })
        .into()
}

/// A progress bar, `value` from 0 to 1: its green fill follows the value on a spring.
pub fn progress_bar<'a, Message: 'a>(value: f32) -> Element<'a, Message> {
    crate::controls::progress(value).into()
}

/// A loading indicator: a green arc that turns, once every `motion::SPIN`.
pub fn spinner<'a, Message: 'a>(size: f32) -> Element<'a, Message> {
    crate::controls::spinner(size).into()
}

/// Something read or done that is not there yet: the turning arc and what is under way, on one
/// line (lot UX-13). A page never shows « Chargement… » as a bare text: the arc says that the
/// program works, the words say at what.
pub fn busy_line<'a, Message: 'a>(what: impl text::IntoFragment<'a>) -> Element<'a, Message> {
    row![spinner(metrics::SPINNER), description(what)]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center)
        .into()
}

/// An entry of a list (UI-01): its icon, its title (cut with « … »), a second line, and what
/// follows on the right. Clickable, it is veiled on hover like a menu entry.
pub fn list_item<'a, Message: Clone + 'a>(
    glyph: Icon,
    title: &'a str,
    detail: Option<&'a str>,
    trailing: Option<Element<'a, Message>>,
    on_press: Option<Message>,
) -> Control<'a, Message> {
    let mut texts = column![
        ellipsis(title)
            .font(typography::ui_medium())
            .width(Length::Fill)
    ];
    if let Some(detail) = detail {
        texts = texts.push(
            ellipsis(detail)
                .size(typography::small_size())
                .color(color::palette().text_secondary)
                .width(Length::Fill),
        );
    }
    let mut line = row![
        icon(glyph, metrics::LIST_ICON, color::palette().text_secondary),
        texts
    ]
    .spacing(metrics::GAP_ICON)
    .align_y(Alignment::Center)
    .height(Length::Fill);
    if let Some(trailing) = trailing {
        line = line.push(trailing);
    }
    let mut control = Control::new(line, theme::menu_item, on_press, metrics::LIST_ROW_RADIUS);
    control.button = control
        .button
        .width(Length::Fill)
        .height(metrics::LIST_ITEM_HEIGHT)
        .padding([0.0, metrics::LIST_ROW_PADDING]);
    control
}

/// The tags of an item (lot E-18): one dot per colour, overlapping a little, each with a ring
/// of `ring` that parts it from the one under it.
pub fn tag_dots<'a, Message: 'a>(colors: &[Color], size: f32, ring: Color) -> Element<'a, Message> {
    let dots = colors.iter().map(|color| {
        let color = *color;
        container(space())
            .width(size)
            .height(size)
            .style(move |_| container::Style {
                background: Some(iced::Background::Color(color.into())),
                border: iced::Border {
                    color: ring.into(),
                    width: crate::evidence::TAG_RING,
                    radius: (size / 2.0).into(),
                },
                ..container::Style::default()
            })
            .into()
    });
    iced::widget::Row::with_children(dots)
        .spacing(-crate::evidence::TAG_OVERLAP)
        .align_y(Alignment::Center)
        .into()
}

/// A colour to choose (lot H-10: the keyboard light): a dot of that colour, ringed when it is
/// the one chosen, veiled on hover with the focus ring, as a picture to choose.
pub fn colour_swatch<'a, Message: Clone + 'a>(
    rgb: [u8; 3],
    chosen: bool,
    on_press: Option<Message>,
) -> Element<'a, Message> {
    use crate::control_room::{SWATCH_RING, SWATCH_SIZE};
    let fill = iced::Color::from_rgb8(rgb[0], rgb[1], rgb[2]);
    let ring: iced::Color = match chosen {
        true => color::palette().text_primary.into(),
        false => color::TRANSPARENT.into(),
    };
    let dot = container(space())
        .width(SWATCH_SIZE)
        .height(SWATCH_SIZE)
        .style(move |_| container::Style {
            background: Some(iced::Background::Color(fill)),
            border: iced::Border {
                color: ring,
                width: SWATCH_RING,
                radius: (SWATCH_SIZE / 2.0).into(),
            },
            ..container::Style::default()
        });
    picture_choice(dot, SWATCH_SIZE, on_press).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_enabled_controls_fade_their_hover() {
        let ghost: StyleFn<'_> = Box::new(theme::menu_item);
        let filled: StyleFn<'_> = Box::new(theme::primary);
        assert!(hover_fill(&ghost, false, true).is_some());
        assert!(hover_fill(&ghost, false, false).is_none(), "disabled");
        assert!(
            hover_fill(&ghost, true, true).is_none(),
            "forced by the gallery"
        );
        // A filled one fades too, from its own color (UI-01).
        assert!(hover_fill(&filled, false, true).is_some());
        assert!(fill_of(&filled, button::Status::Active).is_some());
    }
}
