//! The wheel and the touchpad over the grids (lot J-58): the content scrolls freely and the
//! focused cover, grown over its neighbours, goes with its line; the focus stays where it is
//! until a key or the stick moves it, and the view then comes back to it from where the wheel
//! left it. Rendered by iced's simulator on the software renderer, in the library and on the
//! home, at 1280 by 720 and 1920 by 1080.

use std::borrow::Cow;
use std::path::Path;
use std::time::Duration;

use games::source::{Install, LastPlayed, Listed};
use iced::advanced::mouse;
use iced::{Event, Pixels, Point, Rectangle, Settings, Size};
use iced_test::simulator::Simulator;
use image::{Rgba, RgbaImage};
use sherlock_ui::{theme, typography};

use crate::app::{App, Message, Picture, Screen, Tab, Target};
use crate::captures::{handle, id, library, plug, press, settle};
use crate::focus::Direction;
use crate::pad::Press;

const SCREENS: [(&str, (f32, f32)); 2] = [("720p", (1280.0, 720.0)), ("1080p", (1920.0, 1080.0))];

/// The focused game's picture, its neighbour's, every other one's: flat colours found again in
/// the capture, nowhere else.
const FOCUSED: [u8; 3] = [0xFF, 0x00, 0xFF];
const NEIGHBOUR: [u8; 3] = [0x00, 0xFF, 0xFF];
const OTHER: [u8; 3] = [0x40, 0x40, 0x40];

fn flat(color: [u8; 3], width: u32, height: u32) -> crate::picture::Pic {
    handle(RgbaImage::from_pixel(
        width,
        height,
        Rgba([color[0], color[1], color[2], 255]),
    ))
}

/// The captures' library and 26 more games, installed, enough for the grid to scroll on a
/// television and for the home's lines to be wider than the page; a controller plugged in.
fn big(screen: (f32, f32)) -> App {
    let mut app = library();
    let two_months = appearance_config::epoch_now() as u64 - 60 * 86_400;
    for n in 15..=40 {
        app.full.games.push(Listed {
            id: id(n),
            name: format!("Jeu {n}"),
            installed: true,
            size: None,
            // Played two months ago and before: « Récents » wider than the page.
            last_played: (n <= 22).then(|| LastPlayed::Seconds(two_months - u64::from(n))),
            playtime: None,
            install: Install::Native,
        });
    }
    // Every cover at full opacity, each game on one shelf of the home only.
    for game in &mut app.full.games {
        game.installed = true;
    }
    app.favorites = (20..=26).map(id).collect();
    app.screen_size = Size::new(screen.0, screen.1);
    plug(&mut app);
    app
}

/// « Bibliothèque », the focus on the first cover of its grid.
fn to_library(app: &mut App) {
    press(app, Press::Next);
    if !matches!(app.focused(), Some(Target::Open(_))) {
        press(app, Press::Move(Direction::Down));
    }
    assert_eq!(app.screen, Screen::Tab(Tab::Library));
    assert_eq!(app.focus.row, app.grid_start(), "{:?}", app.focused());
}

/// Every picture flat, `focused`'s and `neighbour`'s of their own colour; no background.
fn paint(app: &mut App, focused: &Target, neighbour: &Target) {
    app.pictures
        .retain(|(_, kind), _| matches!(kind, Picture::Hero | Picture::Logo));
    for game in app.full.games.clone() {
        let target = Target::Open(game.id.clone());
        let color = if &target == focused {
            FOCUSED
        } else if &target == neighbour {
            NEIGHBOUR
        } else {
            OTHER
        };
        app.pictures
            .insert((game.id.clone(), Picture::Cover), flat(color, 300, 450));
        app.pictures
            .insert((game.id.clone(), Picture::Header), flat(color, 460, 215));
    }
}

/// The focused game and the one right of it, the focus left on the first.
fn focused_and_neighbour(app: &mut App) -> (Target, Target) {
    let focused = app.focused().expect("a focus");
    press(app, Press::Move(Direction::Right));
    let neighbour = app.focused().expect("a focus");
    press(app, Press::Move(Direction::Left));
    settle(app);
    assert_eq!(app.focused().as_ref(), Some(&focused));
    assert_ne!(focused, neighbour);
    (focused, neighbour)
}

/// The window drawn after `events`, the pointer at `at`, in logical pixels.
fn render(app: &App, at: Point, events: &[Event], name: &str) -> RgbaImage {
    let settings = Settings {
        fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
        default_font: typography::ui(),
        default_text_size: Pixels(typography::ui_size()),
        ..Settings::default()
    };
    let size = app.logical();
    let mut ui = Simulator::with_size(settings, (size.width, size.height), app.view());
    ui.point_at(at);
    let _ = ui.simulate(events.to_vec());
    let snapshot = ui.snapshot(&theme::window_theme()).expect("capture");
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp");
    std::fs::create_dir_all(&dir).expect("folder");
    let written = dir.join(format!("{name}-tiny-skia.png"));
    let _ = std::fs::remove_file(&written);
    assert!(
        snapshot
            .matches_image(dir.join(format!("{name}.png")))
            .expect("writing")
    );
    image::open(&written).expect("capture read").to_rgba8()
}

/// Where `color` is drawn, in logical pixels of a window `width` wide: along the lines through
/// its middle, the rounded corners left out.
fn found(image: &RgbaImage, color: [u8; 3], width: f32) -> Option<Rectangle> {
    let scale = image.width() as f32 / width;
    let near = |x: u32, y: u32| {
        image.get_pixel(x, y).0[..3]
            .iter()
            .zip(color)
            .all(|(&a, b)| a.abs_diff(b) <= 2)
    };
    let span = |hits: &mut dyn Iterator<Item = u32>| {
        let hits: Vec<u32> = hits.collect();
        Some((*hits.first()?, *hits.last()?))
    };
    let (mut left, mut right) = (u32::MAX, 0);
    for (x, y, _) in image.enumerate_pixels() {
        if near(x, y) {
            left = left.min(x);
            right = right.max(x);
        }
    }
    let middle = (left + right) / 2;
    let (top, bottom) = span(&mut (0..image.height()).filter(|&y| near(middle, y)))?;
    let row = (top + bottom) / 2;
    let (left, right) = span(&mut (0..image.width()).filter(|&x| near(x, row)))?;
    Some(Rectangle::new(
        Point::new(left as f32 / scale, top as f32 / scale),
        Size::new(
            (right + 1 - left) as f32 / scale,
            (bottom + 1 - top) as f32 / scale,
        ),
    ))
}

/// The focus ring around the focused cover drawn at `picture`, along the lines through its
/// middle. Its edges, drawn as lines, are where the tile is: the software renderer draws a
/// grown picture that the view cuts a little longer than it is.
fn ring(image: &RgbaImage, picture: Rectangle, width: f32) -> Option<Rectangle> {
    let scale = image.width() as f32 / width;
    let accent = iced::Color::from(sherlock_ui::color::palette().accent).into_rgba8();
    let near = |x: u32, y: u32| {
        x < image.width()
            && y < image.height()
            && image.get_pixel(x, y).0[..3]
                .iter()
                .zip(accent)
                .all(|(&a, b)| a.abs_diff(b) <= 2)
    };
    let px = |v: f32| (v * scale).max(0.0) as u32;
    let margin = 12.0;
    let (column, row) = (px(picture.center_x()), px(picture.center_y()));
    let down: Vec<u32> = (px(picture.y - margin)..px(picture.y + picture.height + margin))
        .filter(|&y| near(column, y))
        .collect();
    let across: Vec<u32> = (px(picture.x - margin)..px(picture.x + picture.width + margin))
        .filter(|&x| near(x, row))
        .collect();
    let (top, bottom) = (*down.first()?, *down.last()?);
    let (left, right) = (*across.first()?, *across.last()?);
    Some(Rectangle::new(
        Point::new(left as f32 / scale, top as f32 / scale),
        Size::new(
            (right + 1 - left) as f32 / scale,
            (bottom + 1 - top) as f32 / scale,
        ),
    ))
}

fn wheel(delta: mouse::ScrollDelta) -> Event {
    Event::Mouse(mouse::Event::WheelScrolled { delta })
}

/// The deltas of a wheel's notch and of a touchpad, towards the end of the page.
fn downwards() -> [(&'static str, mouse::ScrollDelta); 2] {
    [
        ("lines", mouse::ScrollDelta::Lines { x: 0.0, y: -1.0 }),
        ("pixels", mouse::ScrollDelta::Pixels { x: 0.0, y: -45.0 }),
    ]
}

/// The focused cover and its neighbour before and after `events`, the pointer at `at`.
fn before_after(
    app: &App,
    at: Point,
    events: &[Event],
    name: &str,
) -> ((Rectangle, Rectangle), (Rectangle, Rectangle)) {
    let width = app.logical().width;
    let both = |image: &RgbaImage, when: &str| {
        let picture = found(image, FOCUSED, width)
            .unwrap_or_else(|| panic!("{name}, {when}: the focused cover is not drawn"));
        let focused = ring(image, picture, width)
            .unwrap_or_else(|| panic!("{name}, {when}: the focus ring is not drawn"));
        let neighbour = found(image, NEIGHBOUR, width)
            .unwrap_or_else(|| panic!("{name}, {when}: its neighbour is not drawn"));
        (focused, neighbour)
    };
    let before = both(&render(app, at, &[], &format!("{name}-before")), "before");
    let after = both(&render(app, at, events, &format!("{name}-after")), "after");
    (before, after)
}

/// The focused cover moved as its neighbour did, along the bottom edge (the top one goes
/// past the view's edge as the wheel scrolls down) and the right one (the focused cover,
/// grown, hides the left edge of its neighbour).
fn moved_together(name: &str, before: (Rectangle, Rectangle), after: (Rectangle, Rectangle)) {
    let bottom = |r: Rectangle| r.y + r.height;
    let right = |r: Rectangle| r.x + r.width;
    let neighbour = (
        right(after.1) - right(before.1),
        bottom(after.1) - bottom(before.1),
    );
    let focused = (
        right(after.0) - right(before.0),
        bottom(after.0) - bottom(before.0),
    );
    assert!(
        (focused.0 - neighbour.0).abs() <= 1.0 && (focused.1 - neighbour.1).abs() <= 1.0,
        "{name}: the focused cover moved by {focused:?}, its line by {neighbour:?}: \
         {before:?} then {after:?}"
    );
}

#[test]
fn the_focused_cover_goes_with_the_library_the_wheel_scrolls() {
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    for (screen_name, screen) in SCREENS {
        for (delta_name, delta) in downwards() {
            let name = format!("wheel-library-{screen_name}-{delta_name}");
            let mut app = big(screen);
            to_library(&mut app);
            let (focused, neighbour) = focused_and_neighbour(&mut app);
            paint(&mut app, &focused, &neighbour);
            let size = app.logical();
            let at = Point::new(size.width / 2.0, size.height * 0.6);
            let (before, after) = before_after(&app, at, &[wheel(delta)], &name);
            assert!(
                after.1.y + after.1.height < before.1.y + before.1.height - 10.0,
                "{name}: the grid did not scroll: {before:?} then {after:?}"
            );
            moved_together(&name, before, after);
            // Three more turns: the focused cover goes on, cut by the edge, never pinned.
            let events = vec![wheel(delta); 4];
            let (before, after) = before_after(&app, at, &events, &name);
            moved_together(&format!("{name}, further"), before, after);
        }
    }
}

#[test]
fn the_focused_tile_goes_with_the_home_the_wheel_scrolls() {
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    for (screen_name, screen) in SCREENS {
        for (delta_name, delta) in downwards() {
            let name = format!("wheel-home-{screen_name}-{delta_name}");
            let mut app = big(screen);
            press(&mut app, Press::Move(Direction::Down));
            assert_eq!(app.screen, Screen::Tab(Tab::Home));
            assert!(matches!(app.focused(), Some(Target::Open(_))));
            let (focused, neighbour) = focused_and_neighbour(&mut app);
            paint(&mut app, &focused, &neighbour);
            let size = app.logical();
            let (before, _) = before_after(&app, Point::ORIGIN, &[], &name);
            // The pointer over the focused tile's line.
            let at = Point::new(size.width / 2.0, before.1.center_y());
            let (before, after) = before_after(&app, at, &[wheel(delta)], &name);
            assert!(
                after.1.y < before.1.y - 10.0,
                "{name}: the page did not scroll: {before:?} then {after:?}"
            );
            moved_together(&name, before, after);
        }
    }
}

#[test]
fn a_sideways_swipe_leaves_the_home_s_lines_where_the_focus_put_them() {
    sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
    for (screen_name, screen) in SCREENS {
        let name = format!("wheel-home-sideways-{screen_name}");
        let mut app = big(screen);
        // « Récents », a line of tiles wider than the page.
        press(&mut app, Press::Move(Direction::Down));
        let (focused, neighbour) = focused_and_neighbour(&mut app);
        paint(&mut app, &focused, &neighbour);
        let (before, _) = before_after(&app, Point::ORIGIN, &[], &name);
        let at = Point::new(app.logical().width / 2.0, before.1.center_y());
        let sideways = wheel(mouse::ScrollDelta::Pixels { x: -80.0, y: 0.0 });
        let (before, after) = before_after(&app, at, &[sideways], &name);
        let right = |r: Rectangle| r.x + r.width;
        assert_eq!(
            (right(after.0), right(after.1)),
            (right(before.0), right(before.1)),
            "{name}: the line slid under the swipe"
        );
        // A swipe a little slanted: its height scrolls the page, its width nothing.
        let slanted = wheel(mouse::ScrollDelta::Pixels { x: -60.0, y: -40.0 });
        let (before, after) = before_after(&app, at, &[slanted], &name);
        assert!(
            after.1.y < before.1.y - 10.0,
            "{name}: the page did not scroll"
        );
        assert_eq!(
            (right(after.0), right(after.1)),
            (right(before.0), right(before.1))
        );
        moved_together(&name, before, after);
    }
}

#[test]
fn the_wheel_moves_neither_the_focus_nor_the_view_back_until_the_focus_moves() {
    for (_, screen) in SCREENS {
        let mut app = big(screen);
        to_library(&mut app);
        settle(&mut app);
        let start = app.grid_start();
        let focused = app.focused();
        let line = app.line_height();
        let framed = app.motion.slide(start);
        // The wheel takes the grid three lines down; the grid says where it is.
        let _ = app.update(Message::GridScrolled(3.0 * line));
        let _ = app.update(Message::Wheel);
        assert_eq!(app.focused(), focused, "the wheel moved the focus");
        assert!(!app.motion.sliding(start));
        let _ = app.update(Message::Frame(app.motion.now + Duration::from_millis(16)));
        assert!(!app.motion.sliding(start), "the frames take the grid back");
        assert_eq!(app.motion.slide(start), framed);

        // The stick moves the focus: the view comes back to it from where the wheel left it,
        // smoothly.
        press(&mut app, Press::Move(Direction::Right));
        assert!(app.motion.sliding(start));
        assert!(
            (app.motion.slide(start) - 3.0 * line).abs() < 0.5,
            "the view jumped: {}",
            app.motion.slide(start)
        );
        settle(&mut app);
        assert_eq!(
            app.motion.slide(start),
            framed,
            "the focused line is back in view"
        );
    }
}

#[test]
fn the_wheel_stops_a_slide_under_way() {
    let mut app = big((1280.0, 720.0));
    to_library(&mut app);
    settle(&mut app);
    let start = app.grid_start();
    for _ in 0..3 {
        press(&mut app, Press::Move(Direction::Down));
    }
    assert!(app.motion.sliding(start));
    app.motion.now += Duration::from_millis(60);
    let halfway = app.motion.slide(start);
    let _ = app.update(Message::GridScrolled(halfway));
    let _ = app.update(Message::Wheel);
    assert!(
        !app.motion.sliding(start),
        "the slide goes on under the wheel"
    );
    settle(&mut app);
    assert_eq!(app.motion.slide(start), halfway);
}

#[test]
fn a_tile_grown_at_the_edge_is_moved_in_by_its_growth_at_most() {
    use crate::view::moved_in;
    let viewport = Rectangle::new(Point::new(0.0, 100.0), Size::new(1000.0, 500.0));
    let size = Size::new(200.0, 300.0);
    let scale = 1.08;
    let growth = 300.0 * 0.04;
    // Inside: nothing moves.
    let middle = Rectangle::new(Point::new(400.0, 200.0), size);
    assert_eq!(moved_in(middle, viewport, scale).y, 0.0);
    // Its edge on the view's: moved in by its growth, whole.
    let edge = Rectangle::new(Point::new(400.0, 100.0), size);
    assert!((moved_in(edge, viewport, scale).y - growth).abs() < 1e-3);
    let bottom = Rectangle::new(Point::new(400.0, 300.0), size);
    assert!((moved_in(bottom, viewport, scale).y + growth).abs() < 1e-3);
    // Near the edge inside: by what would be cut.
    let near = Rectangle::new(Point::new(400.0, 105.0), size);
    assert!((moved_in(near, viewport, scale).y - (growth - 5.0)).abs() < 1e-3);
    // Scrolled past the edge: less and less, then it goes on with its line.
    for (past, moved) in [
        (1.0, growth - 1.0),
        (6.0, growth - 6.0),
        (growth, 0.0),
        (40.0, 0.0),
        (600.0, 0.0),
    ] {
        let above = Rectangle::new(Point::new(400.0, 100.0 - past), size);
        assert!(
            (moved_in(above, viewport, scale).y - moved).abs() < 1e-3,
            "{past}"
        );
        let below = Rectangle::new(Point::new(400.0, 300.0 + past), size);
        assert!(
            (moved_in(below, viewport, scale).y + moved).abs() < 1e-3,
            "{past}"
        );
    }
    let left = Rectangle::new(Point::new(-40.0, 200.0), size);
    assert_eq!(moved_in(left, viewport, scale).x, 0.0);
}
