//! A window's sidebar of glass beside its page (lots E-22, Q-289): the owner saw the desktop
//! through a column between Control Room's sidebar and its page, as in Evidence before. The
//! window is drawn over black, then over white: a pixel that changes lets the desktop through.

use iced::advanced::clipboard;
use iced::advanced::renderer::Headless;
use iced::widget::{column, container, row, space};
use iced::{Element, Length, Size, mouse};
use iced_runtime::user_interface::{Cache, UserInterface};
use sherlock_ui::color::{self, Theme};
use sherlock_ui::component as ui;
use sherlock_ui::{metrics, theme, typography};

const SIZE: Size = Size::new(640.0, 400.0);
/// Evidence's sidebar: 210 points, at 262.5 pixels at 125 %.
const SIDEBAR: f32 = metrics::SIDEBAR_WIDTH;
const SCALES: [f32; 4] = [1.0, 1.25, 1.5, 2.0];

/// A title bar across the window, as the programs draw it: on the window's body.
fn above<'a>() -> Element<'a, ()> {
    container(column![
        container(ui::body("Titre"))
            .width(Length::Fill)
            .height(metrics::TITLE_BAR_HEIGHT),
        ui::divider(),
    ])
    .width(Length::Fill)
    .style(theme::window)
    .into()
}

fn sidebar<'a>() -> Element<'a, ()> {
    container(ui::body("Favoris"))
        .width(SIDEBAR)
        .height(Length::Fill)
        .style(theme::sidebar_glass)
        .into()
}

fn page<'a>() -> Element<'a, ()> {
    container(ui::body("Page"))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(theme::window)
        .into()
}

/// The window through `sherlock_ui::glass::sidebar_window`.
fn shared<'a>() -> Element<'a, ()> {
    sherlock_ui::glass::sidebar_window(above(), Some((SIDEBAR, sidebar())), page(), None)
}

/// The window as Control Room laid it before Q-289: the line on the transparent surface.
fn before<'a>() -> Element<'a, ()> {
    let line = container(space())
        .width(metrics::BORDER_WIDTH)
        .height(Length::Fill)
        .style(theme::divider);
    column![
        above(),
        row![sherlock_ui::glass::glass(sidebar(), 0.0), line, page()]
    ]
    .into()
}

fn render(view: fn() -> Element<'static, ()>, scale: f32, under: iced::Color) -> Vec<u8> {
    let Some(mut renderer) = iced::futures::executor::block_on(iced::Renderer::new(
        typography::ui(),
        iced::Pixels(typography::ui_size()),
        Some("tiny-skia"),
    )) else {
        panic!("tiny-skia starts without a screen");
    };
    let mut ui = UserInterface::build(view(), SIZE, Cache::default(), &mut renderer);
    let mut messages = Vec::new();
    let _ = ui.update(
        &[],
        mouse::Cursor::Unavailable,
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    let theme = theme::window_theme();
    ui.draw(
        &mut renderer,
        &theme,
        &iced::advanced::renderer::Style {
            text_color: iced::Color::WHITE,
        },
        mouse::Cursor::Unavailable,
    );
    let size = Size::new(
        (SIZE.width * scale).round() as u32,
        (SIZE.height * scale).round() as u32,
    );
    renderer.screenshot(size, scale, under)
}

/// The pixels right of the glass through which the desktop shows.
fn through(view: fn() -> Element<'static, ()>, scale: f32) -> Vec<(u32, u32)> {
    let black = render(view, scale, iced::Color::BLACK);
    let white = render(view, scale, iced::Color::WHITE);
    let width = (SIZE.width * scale).round() as u32;
    let edge = (SIDEBAR * scale).ceil() as u32;
    black
        .chunks(4)
        .zip(white.chunks(4))
        .enumerate()
        .map(|(i, pixels)| (i as u32 % width, i as u32 / width, pixels))
        .filter(|(x, _, (b, w))| *x >= edge && (0..3).any(|c| b[c].abs_diff(w[c]) > 2))
        .map(|(x, y, _)| (x, y))
        .collect()
}

#[test]
fn no_desktop_shows_right_of_the_glass_sidebar() {
    for which in [Theme::Light, Theme::Dark] {
        color::set_active(which);
        for scale in SCALES {
            let seam = through(shared, scale);
            assert!(
                seam.is_empty(),
                "{which:?} at {scale}: {} pixels, first {:?}",
                seam.len(),
                &seam[..seam.len().min(8)]
            );
            // The test sees the fault it guards against: the line on the surface.
            let edge = (SIDEBAR * scale).ceil() as u32;
            assert!(
                through(before, scale).iter().any(|(x, _)| *x <= edge + 1),
                "{which:?} at {scale}: the former line no longer shows the desktop"
            );
        }
    }
}
