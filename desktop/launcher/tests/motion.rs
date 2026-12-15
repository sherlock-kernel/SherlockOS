//! The launcher's list in motion (lot A-56): every transition stepped frame by frame, from the
//! model and from the pixels. No item travels across another nor leaves its slot, the
//! selection veil is under its row or on its way from the last one, and what a row draws (its
//! tile, its words, its keys) fades as one.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::widget::container;
use iced::window::Id;
use iced::{Element, Length};
use iced_test::simulator::Simulator;
use launcher::app::{self, Drawn, Key, Launcher, Message};
use launcher::apps::Apps;
use launcher::source::Command;
use mime_apps::Dirs;
use sherlock_ui::launcher as look;
use sherlock_ui::motion::{self, Appear};
use sherlock_ui::theme;

fn fixtures() -> Dirs {
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/data");
    Dirs {
        config_home: data.join("config"),
        config_dirs: Vec::new(),
        data_home: data,
        data_dirs: Vec::new(),
    }
}

/// A launcher on the fixtures and the calculator, whose starts go nowhere, its surface open.
fn launcher() -> Launcher {
    let apps = Apps::load(&fixtures(), &["fr_FR".into(), "fr".into()], None);
    let spawn: app::Spawn = Arc::new(|_: &Command, _: Option<&str>| Ok(1));
    // Never the dock's own file: the actions read it.
    let dock =
        std::env::temp_dir().join(format!("launcher-motion-{}/dock.conf", std::process::id()));
    let mut launcher = Launcher::new(
        vec![Box::new(launcher::calc::Calculator), Box::new(apps)],
        spawn,
    )
    .with_dock_file(dock);
    let _ = launcher.update(Message::Surface(Id::unique()));
    launcher
}

/// The clock of a test: frames from one origin, always later than the real time, which the
/// launcher's clock never goes back from.
struct Clock {
    base: Instant,
    at: Duration,
}

impl Clock {
    fn new() -> Self {
        Self {
            base: Instant::now(),
            at: Duration::ZERO,
        }
    }

    /// A frame `ms` after the last step.
    fn frame(&self, launcher: &mut Launcher, ms: u64) {
        let _ = launcher.update(Message::Frame(
            self.base + self.at + Duration::from_millis(ms),
        ));
    }

    /// A while later, everything at rest: the start of the next step.
    fn rest(&mut self, launcher: &mut Launcher) {
        // After the last frame, which the launcher's clock already reached, and after now.
        self.at = self.at.max(self.base.elapsed()) + Duration::from_secs(2);
        self.frame(launcher, 0);
        assert!(
            !launcher.animating(),
            "at rest: {} {} {} {:?} {:?}",
            launcher.presence(),
            launcher.drawn_height(),
            launcher.height(),
            launcher.drawn(),
            launcher.veil()
        );
    }
}

/// Each step of the audit, after the opening: typing, sections that appear, the selection
/// moving, the actions of a result (Ctrl + K) and back, nothing found, the empty search.
fn steps() -> Vec<(&'static str, Message)> {
    let query = |q: &str| Message::Query(q.into());
    vec![
        ("e", query("e")),
        ("ed", query("ed")),
        ("down", Message::Key(Key::Down)),
        ("k", query("k")),
        ("down", Message::Key(Key::Down)),
        ("down", Message::Key(Key::Down)),
        ("up", Message::Key(Key::Up)),
        ("2+3, a section above", query("2+3")),
        ("k again", query("k")),
        ("actions", Message::Key(Key::Actions)),
        ("down in the actions", Message::Key(Key::Down)),
        ("back from the actions", Message::Key(Key::Escape)),
        ("nothing", query("zzz")),
        ("kit", query("kit")),
        ("empty", query("")),
    ]
}

/// The instants of a transition looked at, from its start: 60 frames a second, then later.
const FRAMES: [u64; 16] = [
    0, 8, 16, 24, 33, 50, 66, 83, 100, 133, 166, 200, 250, 300, 400, 600,
];

/// What one frame must hold, `name` telling the step and `ms` the frame.
fn check_frame(launcher: &Launcher, name: &str, ms: u64) {
    let drawn = launcher.drawn();
    // The slots follow each other: none overlaps another.
    for pair in drawn.windows(2) {
        assert!(
            pair[0].top + pair[0].height <= pair[1].top + 0.01,
            "{name} +{ms} ms: {} over {}",
            pair[0].key,
            pair[1].key
        );
    }
    for item in &drawn {
        let pose = item.pose;
        // Never further than a row's rise from its slot: what it draws stays in it (its tile
        // and its words are inside the slot's margin), and the pointer's hover, which iced
        // finds by the slot, is on what is drawn there.
        assert!(
            (0.0..=Appear::ROW.rise).contains(&pose.offset),
            "{name} +{ms} ms: {} drawn {} px off",
            item.key,
            pose.offset
        );
        assert!((0.0..=1.0).contains(&pose.opacity));
        assert_eq!(pose.scale, 1.0);
        if item.hit.is_some() {
            let margin = (look::ROW_HEIGHT - look::TILE) / 2.0;
            assert!(pose.offset <= margin, "{name}: the tile leaves its slot");
        }
    }
}

/// Where the veil may be while the selection moves from `from` to `to`: on the way, a pixel or
/// two past at most (its spring, `BRISK`, overshoots by 2 %).
fn between(top: f32, from: f32, to: f32) -> bool {
    let slack = 0.03 * (to - from).abs() + 0.5;
    top >= from.min(to) - slack && top <= from.max(to) + slack
}

fn selected(drawn: &[Drawn], launcher: &Launcher) -> Drawn {
    let index = launcher.selected;
    drawn
        .iter()
        .find(|d| d.hit == Some(index))
        .cloned()
        .unwrap_or_else(|| panic!("no row for the selection {index}"))
}

#[test]
fn every_transition_keeps_rows_in_their_slots_and_the_veil_under_its_row() {
    let mut launcher = launcher();
    let mut clock = Clock::new();
    clock.rest(&mut launcher);
    for (name, message) in steps() {
        let before = launcher
            .veil()
            .map(|(top, _)| top)
            .filter(|_| launcher.hits().next().is_some());
        let keys: Vec<(String, f32)> = launcher
            .drawn()
            .into_iter()
            .map(|d| (d.key, d.top))
            .collect();
        let selection_only = matches!(message, Message::Key(Key::Up | Key::Down));
        let _ = launcher.update(message);
        for ms in FRAMES {
            clock.frame(&mut launcher, ms);
            check_frame(&launcher, name, ms);
            let drawn = launcher.drawn();
            let Some((veil, pose)) = launcher.veil() else {
                continue;
            };
            let row = selected(&drawn, &launcher);
            if selection_only {
                // The rows stay; the veil slides from the last row to the new one.
                let from = before.expect("a selection before");
                assert!(
                    between(veil, from, row.top),
                    "{name} +{ms} ms: veil at {veil}, from {from} to {}",
                    row.top
                );
                for item in &drawn {
                    let kept = keys.iter().any(|(k, t)| *k == item.key && *t == item.top);
                    assert!(kept && item.pose.is_rest(), "{name}: {} moved", item.key);
                }
            } else {
                // The results changed: the veil is under the selected row at every frame,
                // never sliding over arriving rows.
                if row.pose.is_rest() {
                    assert_eq!(veil, row.top, "{name} +{ms} ms: veil off its row");
                    assert!(pose.is_rest(), "{name} +{ms} ms");
                } else {
                    assert_eq!(veil, row.top, "{name} +{ms} ms: veil off its arriving row");
                    // Arriving with its row: the same opacity, the same rise.
                    assert_eq!(pose, row.pose, "{name} +{ms} ms");
                }
            }
        }
        clock.rest(&mut launcher);
        let drawn = launcher.drawn();
        if let Some((veil, pose)) = launcher.veil() {
            assert_eq!(
                veil.round(),
                selected(&drawn, &launcher).top.round(),
                "{name}"
            );
            assert!(pose.is_rest());
        }
        assert!(drawn.iter().all(|d| d.pose.is_rest()), "{name}: at rest");
        assert!((launcher.drawn_height() - launcher.height()).abs() < 1.0);
    }
}

/// A row new or moved arrives in its slot, its neighbours after it (`motion::stagger`); a row
/// still at its place does not blink.
#[test]
fn rows_still_at_their_place_stay_and_the_others_arrive_in_turn() {
    let mut launcher = launcher();
    let mut clock = Clock::new();
    clock.rest(&mut launcher);
    let _ = launcher.update(Message::Query("k".into()));
    clock.rest(&mut launcher);
    let first = launcher.drawn();
    // One more letter: the first rows keep their places, the others go.
    let _ = launcher.update(Message::Query("ka".into()));
    clock.frame(&mut launcher, 0);
    for item in launcher.drawn() {
        let stayed = first.iter().any(|f| f.key == item.key && f.top == item.top);
        assert_eq!(item.pose.is_rest(), stayed, "{}", item.key);
    }
    // A section above: every row moved, and they arrive one after the other.
    let _ = launcher.update(Message::Query("k".into()));
    clock.rest(&mut launcher);
    let _ = launcher.update(Message::Query("2*3".into()));
    clock.frame(&mut launcher, 0);
    let arriving: Vec<f32> = launcher.drawn().iter().map(|d| d.pose.opacity).collect();
    assert!(arriving.iter().all(|o| *o < 0.01), "{arriving:?}");
    clock.frame(&mut launcher, motion::STAGGER.as_millis() as u64 + 20);
    let drawn = launcher.drawn();
    assert!(drawn.len() >= 2);
    assert!(drawn[0].pose.opacity > drawn[1].pose.opacity, "{drawn:?}");
}

/// « Réduire les animations »: every change is at its end at once.
#[test]
fn nothing_moves_while_motion_is_reduced() {
    motion::set_thread_still(Some(true));
    let mut launcher = launcher();
    let mut clock = Clock::new();
    clock.rest(&mut launcher);
    for (name, message) in steps() {
        let _ = launcher.update(message);
        clock.frame(&mut launcher, 0);
        assert!(!launcher.animating(), "{name}: still animating");
        assert!(launcher.drawn().iter().all(|d| d.pose.is_rest()), "{name}");
        assert!(
            (launcher.drawn_height() - launcher.height()).abs() < 0.01,
            "{name}"
        );
        if let Some((veil, pose)) = launcher.veil() {
            let drawn = launcher.drawn();
            assert_eq!(veil, selected(&drawn, &launcher).top, "{name}");
            assert!(pose.is_rest());
        }
        clock.rest(&mut launcher);
    }
    let _ = launcher.update(Message::Key(Key::Escape));
    clock.frame(&mut launcher, 0);
    assert_eq!(launcher.presence(), 0.0, "closed at once");
    motion::set_thread_still(None);
}

/// The launcher on the desktop background.
fn on_desktop(element: Element<'_, Message>) -> Element<'_, Message> {
    container(element)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(theme::desktop)
        .into()
}

/// The panel at the last event, as pixels.
fn pixels(
    element: Element<'_, Message>,
    size: (f32, f32),
    name: &str,
) -> Result<image::RgbaImage, Box<dyn std::error::Error>> {
    let mut ui = Simulator::with_size(launcher::settings(), size, on_desktop(element));
    let snapshot = ui.snapshot(&theme::theme())?;
    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let path = tmp.join(format!("{name}.png"));
    let written = tmp.join(format!("{name}-tiny-skia.png"));
    let _ = std::fs::remove_file(&written);
    let _ = snapshot.matches_image(&path);
    Ok(image::open(&written)?.to_rgba8())
}

/// How far the pixels of rows `ys` (in pixels) stand out of `ground`, at most.
fn contrast(image: &image::RgbaImage, ys: std::ops::Range<u32>, ground: [u8; 4]) -> f32 {
    let mut most = 0.0_f32;
    for y in ys.clone().filter(|y| *y < image.height()) {
        for x in 0..image.width() {
            let p = image.get_pixel(x, y).0;
            let d = (0..3)
                .map(|c| (f32::from(p[c]) - f32::from(ground[c])).abs())
                .fold(0.0, f32::max);
            most = most.max(d);
        }
    }
    most
}

/// The rows fade in as one: half-way through their arrival, nothing of them (a tile, a title,
/// a key) stands out more than half as much as at rest. Before lot A-56 the words and the icons
/// took their color when built, outside the fade, and showed whole at once.
#[test]
fn a_row_fades_in_whole_its_tile_and_its_words_with_it() {
    let mut launcher = launcher();
    let mut clock = Clock::new();
    clock.rest(&mut launcher);
    let _ = launcher.update(Message::Query("kit".into()));
    clock.rest(&mut launcher);
    let size = (look::WIDTH, launcher.height());
    let rest = pixels(launcher.view_panel(), size, "launcher-motion-rest").expect("frame");
    let scale = rest.width() as f32 / look::WIDTH;
    // The rows, below the search and its divider, above the panel's bottom padding.
    let top = ((look::PADDING + look::SEARCH_HEIGHT + 2.0) * scale) as u32;
    let bottom = ((launcher.height() - look::PADDING) * scale) as u32;
    let ground = rest.get_pixel(rest.width() / 2, bottom + 2).0;
    let whole = contrast(&rest, top..bottom, ground);
    assert!(whole > 60.0, "the rows show: {whole}");
    // Again, from an empty list: the same rows arrive.
    let _ = launcher.update(Message::Query("zzz".into()));
    clock.rest(&mut launcher);
    let _ = launcher.update(Message::Query("kit".into()));
    // Up to the instant the first row is half there.
    let mut ms = 0;
    loop {
        clock.frame(&mut launcher, ms);
        let opacity = launcher
            .drawn()
            .iter()
            .map(|d| d.pose.opacity)
            .fold(0.0, f32::max);
        if opacity >= 0.4 {
            assert!(opacity <= 0.7, "{opacity}");
            let frame =
                pixels(launcher.view_panel(), size, "launcher-motion-arriving").expect("frame");
            let part = contrast(&frame, top..bottom, ground);
            assert!(
                part <= whole * (opacity + 0.15),
                "a part of the rows shows whole: {part} of {whole} at {opacity}"
            );
            break;
        }
        ms += 4;
        assert!(ms < 400, "the rows never arrived");
    }
}

/// The panel fades out whole when it closes: its icons and its words with its glass.
#[test]
fn the_panel_fades_out_whole() {
    let mut launcher = launcher();
    let mut clock = Clock::new();
    clock.rest(&mut launcher);
    let _ = launcher.update(Message::Query("kit".into()));
    clock.rest(&mut launcher);
    let size = (look::WIDTH + 80.0, launcher.height() + 80.0);
    let rest = pixels(launcher.view_screen(), size, "launcher-motion-open").expect("frame");
    let ground = rest.get_pixel(2, 2).0;
    let whole = contrast(&rest, 0..rest.height(), ground);
    let _ = launcher.update(Message::Key(Key::Escape));
    let mut ms = 0;
    loop {
        clock.frame(&mut launcher, ms);
        let shown = launcher.presence() as f32;
        if shown <= 0.35 {
            let frame =
                pixels(launcher.view_screen(), size, "launcher-motion-closing").expect("frame");
            let part = contrast(&frame, 0..frame.height(), ground);
            assert!(
                part <= whole * (shown + 0.15),
                "something stays: {part} of {whole} at {shown}"
            );
            break;
        }
        ms += 4;
        assert!(ms < 600, "never closed");
    }
}

/// The board of the audit (lot A-56): for each theme, each step of `steps` and Tab to Sherlock
/// and back, frames 0, 16, 33, 66, 100 and 200 ms after, in `target/tmp/launcher-motion.png`.
#[test]
#[ignore = "slow: cargo test -p launcher --test motion -- --ignored board"]
fn the_motion_board() {
    use image::{GenericImage as _, RgbaImage, imageops};
    use sherlock_ui::color::{self, Theme};
    const TIMES: [u64; 6] = [0, 16, 33, 66, 100, 200];
    const SCREEN: (f32, f32) = (700.0, 560.0);
    const SIDE: (u32, u32) = (350, 280);
    const GAP: u32 = 8;
    let mut all = steps();
    all.push(("kit", Message::Query("kit".into())));
    all.push(("Tab: Sherlock", Message::Key(Key::Tab)));
    all.push(("Escape: back", Message::Key(Key::Escape)));
    all.push(("close", Message::Key(Key::Escape)));
    let rows = 2 * all.len() as u32;
    let mut board = RgbaImage::from_pixel(
        TIMES.len() as u32 * (SIDE.0 + GAP) + GAP,
        rows * (SIDE.1 + GAP) + GAP,
        image::Rgba([40, 44, 52, 255]),
    );
    let mut line = 0;
    for which in [Theme::Dark, Theme::Light] {
        color::set_active(which);
        let mut launcher = launcher()
            .with_screen((1920.0, 1080.0))
            .with_conversations(None);
        let mut clock = Clock::new();
        clock.rest(&mut launcher);
        for (step, message) in all.iter().cloned() {
            clock.rest(&mut launcher);
            let _ = launcher.update(message);
            for (column, ms) in TIMES.iter().enumerate() {
                clock.frame(&mut launcher, *ms);
                let shot =
                    pixels(launcher.view_screen(), SCREEN, "launcher-motion-frame").expect("frame");
                let small = imageops::resize(&shot, SIDE.0, SIDE.1, imageops::FilterType::Triangle);
                let x = GAP + column as u32 * (SIDE.0 + GAP);
                let y = GAP + line * (SIDE.1 + GAP);
                board.copy_from(&small, x, y).expect("copied");
            }
            let _ = step;
            line += 1;
        }
    }
    color::set_active(Theme::Dark);
    let tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    board.save(tmp.join("launcher-motion.png")).expect("board");
}
