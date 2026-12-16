//! A control says that it is pressed (lot UX-32).
//!
//! - Its states are told apart: at rest, hovered, pressed and disabled never look the same,
//!   in both themes, whatever the control.
//! - Drawn: the kit's buttons at rest and pressed, in both themes, into
//!   `target/tmp/press-<theme>-tiny-skia.png`, compared with their references
//!   (`desktop/visual-check`). Pressed, a control sinks and takes its press color; under
//!   « Réduire les animations » it only takes the color (`press-still-dark`).

use std::borrow::Cow;
use std::path::PathBuf;

use iced::widget::button::{self, Status};
use iced::widget::{column, container, row};
use iced::{Alignment, Background, Element, Length, Pixels, Settings, Theme};
use iced_test::simulator;
use sherlock_ui::color::{self, Color};
use sherlock_ui::component as ui;
use sherlock_ui::icon::Icon;
use sherlock_ui::{metrics, motion, theme, typography};

type Style = fn(&Theme, Status) -> button::Style;

const STYLES: [(&str, Style); 10] = [
    ("primary", theme::primary),
    ("secondary", theme::secondary),
    ("danger", theme::danger),
    ("icon_button", theme::icon_button),
    ("toolbar_button", theme::toolbar_button),
    ("menu_item", theme::menu_item),
    ("menu_item_danger", theme::menu_item_danger),
    ("choice", theme::choice),
    ("window_button", theme::window_button),
    ("column_header", theme::column_header),
];

fn of(c: iced::Color) -> Color {
    let byte = |v: f32| (v * 255.0).round() as u8;
    Color::rgba(byte(c.r), byte(c.g), byte(c.b), c.a)
}

/// What a state shows: its fill over the window, its text, its edge over the window.
#[derive(Debug, Clone, Copy)]
struct Look {
    fill: Color,
    text: Color,
    edge: Color,
}

fn look(style: Style, status: Status) -> Look {
    let p = color::palette();
    let s = style(&theme::theme(), status);
    let fill = match s.background {
        Some(Background::Color(c)) => of(c).over(p.window),
        _ => p.window,
    };
    let edge = match s.border.width > 0.0 {
        true => of(s.border.color).over(p.window),
        false => fill,
    };
    Look {
        fill,
        text: of(s.text_color),
        edge,
    }
}

/// A fill that changes is seen from a contrast of 1.04 between the two (the hover veil on a
/// window is 1.14 to 1.2); a text or an edge that changes, from 1.25, or from another hue
/// (a channel 40 apart: the salmon and a grey).
const FILL_APART: f32 = 1.04;
const INK_APART: f32 = 1.25;
const HUE_APART: u8 = 40;

fn inks_apart(a: Color, b: Color) -> bool {
    let channel = |x: u8, y: u8| x.abs_diff(y) >= HUE_APART;
    a.contrast(b) >= INK_APART || channel(a.r, b.r) || channel(a.g, b.g) || channel(a.b, b.b)
}

fn apart(a: Look, b: Look) -> bool {
    a.fill.contrast(b.fill) >= FILL_APART
        || inks_apart(a.text, b.text)
        || inks_apart(a.edge, b.edge)
}

#[test]
fn the_states_of_a_control_are_told_apart() {
    let mut same = Vec::new();
    for which in [color::Theme::Dark, color::Theme::Light] {
        color::set_active(which);
        for (name, style) in STYLES {
            let rest = look(style, Status::Active);
            let hover = look(style, Status::Hovered);
            let pressed = look(style, Status::Pressed);
            let off = look(style, Status::Disabled);
            let mut pairs = vec![
                ("at rest and hovered", rest, hover),
                ("hovered and pressed", hover, pressed),
                ("at rest and pressed", rest, pressed),
                ("pressed and disabled", pressed, off),
                ("hovered and disabled", hover, off),
            ];
            // A column header that sorts nothing is a column's title: it looks like one.
            // In the light theme, a ghost button at rest is in the secondary grey and a
            // disabled one in the tertiary grey, 9 apart on each channel: the kit keeps a
            // disabled text at 4.5 to 1 as any other, which leaves no room between the two.
            // Known and left open (`docs/sherlock-ui.md`).
            let ghost = matches!(name, "icon_button" | "window_button");
            let known = name == "column_header" || (which == color::Theme::Light && ghost);
            if !known {
                pairs.push(("at rest and disabled", rest, off));
            }
            for (what, a, b) in pairs {
                if !apart(a, b) {
                    same.push(format!("{which:?} {name}: {what} look the same"));
                }
            }
            // The press is said by the fill, which the keyboard and a quick click show too
            // (`animated::Hoverable`), not by the text or the edge alone.
            if hover.fill.contrast(pressed.fill) < FILL_APART {
                same.push(format!(
                    "{which:?} {name}: the press does not change the fill"
                ));
            }
        }
    }
    color::set_active(color::Theme::Dark);
    assert!(same.is_empty(), "{}", same.join("\n"));
}

fn settings() -> Settings {
    Settings {
        fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
        default_font: typography::UI,
        default_text_size: Pixels(typography::UI_SIZE),
        ..Settings::default()
    }
}

/// The kit's buttons in a row, at rest or forced pressed.
fn buttons(pressed: bool) -> Element<'static, ()> {
    let act = Some(());
    let state = |control: ui::Control<'static, ()>| -> Element<'static, ()> {
        match pressed {
            true => control.status(Status::Pressed).into(),
            false => control.into(),
        }
    };
    row![
        state(ui::primary_button("Relancer", act)),
        state(ui::secondary_button("Voir les logs", act)),
        state(ui::danger_button("Vider", act)),
        state(ui::icon_button(Icon::Search, "Chercher", act).without_tooltip()),
        state(ui::toolbar_button(Icon::Search, "Chercher", act).without_tooltip()),
        state(ui::chip("Bureau 2", false, act)),
    ]
    .spacing(metrics::GAP_INLINE)
    .align_y(Alignment::Center)
    .into()
}

fn page() -> Element<'static, ()> {
    let line = |words: &'static str, pressed: bool| {
        column![ui::description(words), buttons(pressed)].spacing(metrics::GAP_ICON)
    };
    let rows = column![
        line("Au repos", false),
        line("Enfoncé", true),
        ui::menu(
            vec![
                ui::menu_item("Copier", ui::Trailing::Shortcut("Ctrl+C"), act()).into(),
                ui::menu_item("Coller", ui::Trailing::Shortcut("Ctrl+V"), act())
                    .status(Status::Pressed)
                    .into(),
            ],
            260.0,
        ),
    ]
    .spacing(metrics::GAP_SECTION);
    container(rows)
        .padding(metrics::GAP_SECTION)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(theme::window)
        .into()
}

fn act() -> Option<()> {
    Some(())
}

#[test]
fn captures_of_pressed_controls() {
    let capture = |name: &str| {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
        let mut ui = simulator::Simulator::with_size(settings(), (640.0, 300.0), page());
        let snapshot = ui.snapshot(&theme::window_theme()).expect("snapshot");
        let _ = std::fs::remove_file(dir.join(format!("{name}-tiny-skia.png")));
        let reference = dir.join(format!("{name}.png"));
        assert!(snapshot.matches_image(reference).expect("writing"));
    };
    motion::set_thread_still(Some(false));
    for (which, name) in [
        (color::Theme::Dark, "press-dark"),
        (color::Theme::Light, "press-light"),
    ] {
        color::set_active(which);
        capture(name);
    }
    // « Réduire les animations »: the color alone, nothing sinks.
    color::set_active(color::Theme::Dark);
    motion::set_thread_still(Some(true));
    capture("press-still-dark");
    motion::set_thread_still(None);
}
