//! The foot of a window's sidebar of glass, at the window's bottom-left corner (lot Q-290): the
//! owner saw a dark band with square ends across Control Room's sidebar, short of the window's
//! foot, inside its rounded corner and its border, which looked doubled. The fade at the foot of
//! the list (lot Q-193) was drawn inside the sidebar's padding, in the color of the opaque
//! sidebar, over translucent glass.
//!
//! The window is drawn over a color no theme has, then cut and bordered as the compositor does
//! (`desktop/compositor/src/render.rs`: the clip and the border of the same continuous corner,
//! `sherlock_ui::corner`). Around the bottom-left corner: only that color outside the window's
//! shape, the glass alone inside it down to the border, one border ring.

use iced::advanced::clipboard;
use iced::advanced::renderer::Headless;
use iced::widget::{Column, column, container, row, space};
use iced::{Element, Length, Size, mouse};
use iced_runtime::user_interface::{Cache, UserInterface};
use sherlock_ui::color::{self, Theme};
use sherlock_ui::component as ui;
use sherlock_ui::control_room as cr;
use sherlock_ui::corner::{CORNER_SMOOTHING, signed_distance};
use sherlock_ui::{metrics, theme, typography};

const SIZE: Size = Size::new(640.0, 400.0);
/// Control Room's sidebar, 240 points, and its padding.
const SIDEBAR: f32 = cr::SIDEBAR_WIDTH;
const SCALES: [f32; 4] = [1.0, 1.25, 1.5, 2.0];
/// What is behind the window: a color of no theme, which shows through the glass.
const BEHIND: iced::Color = iced::Color::from_rgb(0.85, 0.0, 0.85);
/// The list's entries: blocks of this color, `BLOCK_X` points from the list's left edge, as
/// many as overflow the sidebar. Left and right of them the glass is bare.
const BLOCK: iced::Color = iced::Color::from_rgb(0.1, 0.8, 0.2);
const BLOCK_X: f32 = 80.0;
const BLOCK_SIZE: (f32, f32) = (60.0, 30.0);
const BLOCK_GAP: f32 = 8.0;
const BLOCKS: usize = 30;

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

fn list<'a>() -> Element<'a, ()> {
    let mut list = Column::new().spacing(BLOCK_GAP);
    for _ in 0..BLOCKS {
        let block = container(space().width(BLOCK_SIZE.0).height(BLOCK_SIZE.1)).style(|_| {
            container::Style {
                background: Some(BLOCK.into()),
                ..container::Style::default()
            }
        });
        list = list.push(row![space().width(BLOCK_X), block]);
    }
    list.into()
}

fn page<'a>() -> Element<'a, ()> {
    container(ui::body("Page"))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(theme::window)
        .into()
}

fn window<'a>(sidebar: Element<'a, ()>) -> Element<'a, ()> {
    sherlock_ui::glass::sidebar_window(above(), Some((SIDEBAR, sidebar)), page(), None)
}

/// The sidebar through `sherlock_ui::glass::sidebar_list`, as Control Room lays it.
fn shared<'a>() -> Element<'a, ()> {
    let (vertical, side) = cr::SIDEBAR_PADDING;
    let sidebar = container(sherlock_ui::glass::sidebar_list(list(), [vertical, side]))
        .width(SIDEBAR)
        .height(Length::Fill)
        .style(theme::sidebar_glass);
    window(sidebar.into())
}

/// The sidebar as Control Room laid it before Q-290: the scroll inside the padding, fading into
/// the opaque sidebar's color.
fn before<'a>() -> Element<'a, ()> {
    let (vertical, side) = cr::SIDEBAR_PADDING;
    let scroll = sherlock_ui::scroll::scroll(list())
        .height(Length::Fill)
        .fade_end(color::palette().sidebar);
    let sidebar = container(scroll)
        .width(SIDEBAR)
        .height(Length::Fill)
        .padding([vertical, side])
        .style(theme::sidebar_glass);
    window(sidebar.into())
}

/// The window's pixels at `scale`, over `BEHIND`, as the program gives them: `width` per row.
struct Shot {
    pixels: Vec<[f32; 3]>,
    width: usize,
    height: usize,
    scale: f32,
}

impl Shot {
    fn at(&self, x: usize, y: usize) -> [f32; 3] {
        self.pixels[y * self.width + x]
    }
}

fn render(view: fn() -> Element<'static, ()>, scale: f32) -> Shot {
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
    let (width, height) = (
        (SIZE.width * scale).round() as usize,
        (SIZE.height * scale).round() as usize,
    );
    let bytes = renderer.screenshot(Size::new(width as u32, height as u32), scale, BEHIND);
    let pixels = bytes
        .chunks(4)
        .map(|p| [f32::from(p[0]), f32::from(p[1]), f32::from(p[2])])
        .collect();
    Shot {
        pixels,
        width,
        height,
        scale,
    }
}

/// The window as the compositor shows it: cut to its continuous corner of
/// `metrics::WINDOW_RADIUS` over `BEHIND`, its border inside the edge over it, as `clip.frag`
/// and `shape.frag` draw them (coverage smoothed over a pixel, from the pixel's center).
fn framed(shot: &Shot) -> Shot {
    let s = shot.scale;
    let (w, h) = (shot.width as f32, shot.height as f32);
    let half = (w / 2.0, h / 2.0);
    let radius = metrics::WINDOW_RADIUS * s;
    let border_width = metrics::BORDER_WIDTH * s;
    let border = color::palette().border;
    let border_rgb = [border.r, border.g, border.b].map(f32::from);
    let behind = rgb(BEHIND);
    let mut pixels = shot.pixels.clone();
    for (i, pixel) in pixels.iter_mut().enumerate() {
        let (x, y) = ((i % shot.width) as f32 + 0.5, (i / shot.width) as f32 + 0.5);
        let d = signed_distance((x - half.0, y - half.1), half, radius, CORNER_SMOOTHING);
        let outer = (0.5 - d).clamp(0.0, 1.0);
        let inner = (0.5 - d - border_width).clamp(0.0, 1.0);
        let ring = (outer - inner) * border.a;
        for c in 0..3 {
            let clipped = pixel[c] * outer + behind[c] * (1.0 - outer);
            pixel[c] = border_rgb[c] * ring + clipped * (1.0 - ring);
        }
    }
    Shot { pixels, ..*shot }
}

fn rgb(c: iced::Color) -> [f32; 3] {
    [c.r, c.g, c.b].map(|v| (v * 255.0).round())
}

fn near(a: [f32; 3], b: [f32; 3], tolerance: f32) -> bool {
    (0..3).all(|c| (a[c] - b[c]).abs() <= tolerance)
}

/// The glass of the sidebar, bare, well above its foot.
fn glass(shot: &Shot) -> [f32; 3] {
    let s = shot.scale;
    shot.at((20.0 * s) as usize, ((SIZE.height - 200.0) * s) as usize)
}

/// The pixels of bare glass at the sidebar's foot, left and right of the list's blocks, that
/// are not the glass: a band. Down to the window's edge, but the corner, which the compositor
/// cuts (`framed`).
fn band(shot: &Shot) -> Vec<(usize, usize)> {
    let s = shot.scale;
    let glass = glass(shot);
    let side = cr::SIDEBAR_PADDING.1;
    let blocks = ((side + BLOCK_X) * s).floor() as usize
        ..((side + BLOCK_X + BLOCK_SIZE.0) * s).ceil() as usize;
    let right = ((SIDEBAR - 1.0) * s).floor() as usize;
    let corner = ((metrics::WINDOW_RADIUS * 2.0) * s).ceil() as usize;
    let top = ((SIZE.height - 80.0) * s) as usize;
    let mut found = Vec::new();
    for y in top..shot.height {
        for x in 0..right {
            let in_corner = x < corner && y >= shot.height - corner;
            if blocks.contains(&x) || in_corner {
                continue;
            }
            if !near(shot.at(x, y), glass, 2.0) {
                found.push((x, y));
            }
        }
    }
    found
}

/// What a framed window shows along `path`, from outside its shape inward: the runs of pixels
/// that are neither `BEHIND` nor the glass, the border's (or a band's).
fn edges(shot: &Shot, path: impl Iterator<Item = (usize, usize)>) -> Vec<usize> {
    let glass = glass(shot);
    let behind = rgb(BEHIND);
    let mut runs = Vec::new();
    let mut run = 0;
    for (x, y) in path {
        let pixel = shot.at(x, y);
        if near(pixel, glass, 2.0) || near(pixel, behind, 0.5) {
            if run > 0 {
                runs.push(run);
            }
            run = 0;
        } else {
            run += 1;
        }
    }
    if run > 0 {
        runs.push(run);
    }
    runs
}

/// Checks the bottom-left corner of `view` framed at `scale`: `BEHIND` alone outside the
/// shape, and one border ring across the corner, the left edge and the bottom edge, glass
/// after it. The faults, if any.
fn corner_faults(shot: &Shot) -> Vec<String> {
    let s = shot.scale;
    let framed = framed(shot);
    let (w, h) = (shot.width as f32, shot.height as f32);
    let half = (w / 2.0, h / 2.0);
    let radius = metrics::WINDOW_RADIUS * s;
    let behind = rgb(BEHIND);
    let mut faults = Vec::new();
    let corner = (radius * 3.0).ceil() as usize;
    for y in shot.height - corner..shot.height {
        for x in 0..corner {
            let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
            let d = signed_distance((cx - half.0, cy - half.1), half, radius, CORNER_SMOOTHING);
            if d >= 0.5 && framed.at(x, y) != behind {
                faults.push(format!(
                    "({x}, {y}) outside the shape: {:?}",
                    framed.at(x, y)
                ));
            }
        }
    }
    let reach = (60.0 * s) as usize;
    let ring = (metrics::BORDER_WIDTH * s).ceil() as usize + 1;
    let diagonal = (0..reach).map(|k| (k, shot.height - 1 - k));
    let left = (0..reach).map(|x| (x, (h - 120.0 * s) as usize));
    let bottom = (0..reach).map(|k| ((40.0 * s) as usize, shot.height - 1 - k));
    for (name, runs) in [
        ("diagonal", edges(&framed, diagonal)),
        ("left edge", edges(&framed, left)),
        ("bottom edge", edges(&framed, bottom)),
    ] {
        if runs.len() != 1 || runs[0] > ring {
            faults.push(format!(
                "{name}: runs {runs:?}, one of at most {ring} expected"
            ));
        }
    }
    faults
}

#[test]
fn the_foot_of_a_glass_sidebar_is_the_glass_to_the_window_corner() {
    for which in [Theme::Dark, Theme::Light] {
        color::set_active(which);
        for opaque in [false, true] {
            color::set_opaque_glass(opaque);
            for scale in SCALES {
                let at = format!("{which:?}, opaque {opaque}, at {scale}");
                let shot = render(shared, scale);
                let found = band(&shot);
                assert!(
                    found.is_empty(),
                    "{at}: a band at the foot, {} pixels, first {:?}",
                    found.len(),
                    &found[..found.len().min(8)]
                );
                let faults = corner_faults(&shot);
                assert!(faults.is_empty(), "{at}: {faults:#?}");
                // While more lies below, the foot of the list fades into opaque glass, and
                // goes to the edge on translucent glass. The last block shown is at 358 to
                // 388 points: 25 points into the 40 of the fade.
                let s = scale;
                let x = ((cr::SIDEBAR_PADDING.1 + BLOCK_X + BLOCK_SIZE.0 / 2.0) * s) as usize;
                let y = ((SIZE.height - 15.0) * s) as usize;
                let block = shot.at(x, y);
                match opaque {
                    true => assert!(
                        !near(block, rgb(BLOCK), 20.0) && !near(block, glass(&shot), 2.0),
                        "{at}: the foot does not fade, {block:?}"
                    ),
                    false => assert!(
                        near(block, rgb(BLOCK), 1.0),
                        "{at}: a veil over translucent glass, {block:?}"
                    ),
                }
                // The test sees the fault it guards against: the band over translucent glass,
                // inside the padding, its square end inside the corner.
                if !opaque {
                    let old = render(before, scale);
                    assert!(
                        !band(&old).is_empty(),
                        "{at}: the former band no longer shows"
                    );
                    assert!(
                        !corner_faults(&old).is_empty(),
                        "{at}: the former corner looks right"
                    );
                }
            }
        }
    }
    color::set_opaque_glass(false);
}
