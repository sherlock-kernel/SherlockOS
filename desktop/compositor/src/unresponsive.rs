//! A window that stopped answering (lot UX-16b). After a key or a click reaches a Wayland
//! application, the compositor pings it (`xdg_wm_base.ping`, answered by its event loop), at
//! most once a second. Without an answer within `TIMEOUT` (5 s, as GNOME), its windows are
//! dimmed and the one of them in front carries a card: « « Titre » ne répond pas », what can be
//! done, « Attendre » and « Forcer à quitter ». The answer, whenever it comes, takes the veil
//! and the card away. « Attendre » hides the card; it comes back if the application stays
//! silent `WAIT` more. « Forcer à quitter » is the dock's (lot D-21i): SIGKILL to the process of
//! the connection. X11 windows are not pinged (`_NET_WM_PING` is left for later).
//!
//! The state of a client lives in the data of its `xdg_wm_base`, so it goes with it.

use std::{
    cell::RefCell,
    sync::Mutex,
    time::{Duration, Instant},
};

use sherlock_ui::{
    color,
    unresponsive::{self as ui, Button, Colors},
};
use smithay::{
    desktop::Window,
    reexports::{
        calloop::timer::{TimeoutAction, Timer},
        wayland_server::{Resource as _, protocol::wl_surface::WlSurface},
    },
    utils::{Logical, Point, Rectangle, SERIAL_COUNTER},
    wayland::seat::WaylandFocus as _,
    wayland::shell::xdg::ShellClient,
};
use tiny_skia::Pixmap;

use crate::{
    State,
    anim::Visual,
    damage::{Key, Part},
    mission_control::RectF,
    output::View,
    projection_draw::{fonts, measure, rect, two_lines, write},
    render::Item,
};

/// What the compositor knows of the answers of a client.
#[derive(Debug, Default)]
struct Watch {
    /// The ping waiting for its answer, sent then.
    pinged: Option<Instant>,
    /// The last ping sent.
    last: Option<Instant>,
    /// « Attendre » was chosen then, for this silence.
    waited: Option<Instant>,
}

/// The card under the pointer, its button, and the button pressed on the card whose release
/// goes to no client.
#[derive(Debug, Default)]
pub struct Unresponsive {
    /// `ui::TIMEOUT`, shorter in the tests.
    timeout: Option<Duration>,
    hovered: Option<(Window, Option<Button>)>,
    swallowed: bool,
    /// The last pictures drawn, and what they were drawn from.
    pictures: RefCell<Vec<(u64, crate::picture::Picture)>>,
}

/// Where the card of a window is, in the space: its glass, the lines of its title and of its
/// sentence, and its buttons.
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub rect: RectF,
    pub title: Vec<String>,
    pub body: Vec<String>,
    pub buttons: [(Button, RectF); 2],
}

fn watch<T>(client: &ShellClient, f: impl FnOnce(&mut Watch) -> T) -> Option<T> {
    client
        .with_data(|data| {
            data.insert_if_missing_threadsafe(|| Mutex::new(Watch::default()));
            let cell = data.get::<Mutex<Watch>>()?;
            let mut watch = cell.lock().ok()?;
            Some(f(&mut watch))
        })
        .ok()
        .flatten()
}

/// The shell client of `window`, a Wayland one.
fn client_of(window: &Window) -> Option<ShellClient> {
    window.toplevel().map(|t| t.client()).filter(|c| c.alive())
}

/// The card of a window whose whole frame, title bar included, is `whole`, titled `title`.
pub fn card(whole: RectF, title: &str) -> Card {
    let (w, pad) = (f64::from(ui::CARD_WIDTH), f64::from(ui::PADDING));
    let room = ui::CARD_WIDTH - 2.0 * ui::PADDING;
    let (title, body) = match fonts() {
        Some(f) => (
            two_lines(&f.semibold, ui::title_size(), title, room),
            two_lines(&f.regular, ui::body_size(), ui::text::BODY.get(), room),
        ),
        None => (
            vec![title.to_owned()],
            vec![ui::text::BODY.get().to_owned()],
        ),
    };
    let text = ui::title_line() * title.len() as f32 + 6.0 + ui::body_line() * body.len() as f32;
    let h = f64::from(2.0 * ui::PADDING + text + 16.0 + ui::BUTTON_HEIGHT);
    let center = whole.loc + whole.size.downscale(2.0).to_point();
    let loc: Point<f64, Logical> = (center.x - w / 2.0, center.y - h / 2.0).into();
    let width = |b: Button| {
        let label = fonts().map_or(80.0, |f| measure(&f.semibold, ui::body_size(), b.label()));
        f64::from(label + 2.0 * ui::BUTTON_PADDING)
    };
    let bh = f64::from(ui::BUTTON_HEIGHT);
    let by = loc.y + h - pad - bh;
    let quit_w = width(Button::ForceQuit);
    let quit_x = loc.x + w - pad - quit_w;
    let wait_w = width(Button::Wait);
    let wait_x = quit_x - f64::from(ui::BUTTON_GAP) - wait_w;
    Card {
        rect: Rectangle::new(loc, (w, h).into()),
        title,
        body,
        buttons: [
            (
                Button::Wait,
                Rectangle::new((wait_x, by).into(), (wait_w, bh).into()),
            ),
            (
                Button::ForceQuit,
                Rectangle::new((quit_x, by).into(), (quit_w, bh).into()),
            ),
        ],
    }
}

/// What the card draws inside its glass, at `scale`: the title, the sentence, the buttons.
pub fn draw(card: &Card, scale: f32, hovered: Option<Button>) -> Option<Pixmap> {
    let fonts = fonts()?;
    let colors = Colors::of(color::palette());
    let s = scale;
    let (w, h) = (card.rect.size.w as f32 * s, card.rect.size.h as f32 * s);
    let mut pixmap = Pixmap::new(w.ceil() as u32, h.ceil() as u32)?;
    let pad = ui::PADDING * s;
    let mut y = pad;
    for line in &card.title {
        let middle = y + ui::title_line() * s / 2.0;
        write(
            &mut pixmap,
            &fonts.semibold,
            ui::title_size() * s,
            (pad, middle),
            line,
            colors.title,
        );
        y += ui::title_line() * s;
    }
    y += 6.0 * s;
    for line in &card.body {
        let middle = y + ui::body_line() * s / 2.0;
        write(
            &mut pixmap,
            &fonts.regular,
            ui::body_size() * s,
            (pad, middle),
            line,
            colors.body,
        );
        y += ui::body_line() * s;
    }
    for (button, at) in &card.buttons {
        let x = (at.loc.x - card.rect.loc.x) as f32 * s;
        let y = (at.loc.y - card.rect.loc.y) as f32 * s;
        let (bw, bh) = (at.size.w as f32 * s, at.size.h as f32 * s);
        let fill = match hovered == Some(*button) {
            true => colors.button_hover,
            false => colors.button,
        };
        rect(&mut pixmap, (x, y, bw, bh), bh / 2.0, fill);
        let ink = match button {
            Button::Wait => colors.on_button,
            Button::ForceQuit => colors.on_danger,
        };
        crate::projection_draw::centered(
            &mut pixmap,
            &fonts.semibold,
            ui::body_size() * s,
            (x + bw / 2.0, y + bh / 2.0),
            button.label(),
            ink,
        );
    }
    Some(pixmap)
}

impl State {
    /// The time an application has to answer (the tests shorten it).
    pub fn set_unresponsive_timeout(&mut self, timeout: Duration) {
        self.unresponsive.timeout = Some(timeout);
    }

    fn unresponsive_timeout(&self) -> Duration {
        self.unresponsive.timeout.unwrap_or(ui::TIMEOUT)
    }

    /// A key or a click reached `surface`: the application that has it is pinged, unless a
    /// ping waits already or one went less than a second ago.
    pub(crate) fn ping_after_input(&mut self, surface: Option<&WlSurface>) {
        let Some(id) = surface.and_then(|s| s.client()).map(|c| c.id()) else {
            return;
        };
        let Some(client) = self
            .space
            .elements()
            .filter_map(|w| w.toplevel().map(|t| t.wl_surface().clone()).zip(Some(w)))
            .find(|(s, _)| s.client().map(|c| c.id()) == Some(id.clone()))
            .and_then(|(_, w)| client_of(w))
        else {
            return;
        };
        let now = Instant::now();
        let due = watch(&client, |w| {
            w.pinged.is_none() && w.last.is_none_or(|at| now - at >= ui::PING_EVERY)
        });
        if due != Some(true) {
            return;
        }
        match client.send_ping(SERIAL_COUNTER.next_serial()) {
            Ok(()) => {
                watch(&client, |w| {
                    w.pinged = Some(now);
                    w.last = Some(now);
                });
                // Looked at again once the answer is late: the veil and the card come then.
                let late = self.unresponsive_timeout() + Duration::from_millis(10);
                let _ =
                    self.loop_handle
                        .insert_source(Timer::from_duration(late), |_, _, state| {
                            state.queue_redraw();
                            TimeoutAction::Drop
                        });
            }
            Err(err) => tracing::debug!("no ping: {err:?}"),
        }
    }

    /// A client answered a ping: its windows are themselves again.
    pub(crate) fn unresponsive_pong(&mut self, client: &ShellClient) {
        let timeout = self.unresponsive_timeout();
        let was = watch(client, |w| {
            let late = w.pinged.is_some_and(|at| at.elapsed() >= timeout);
            w.pinged = None;
            w.waited = None;
            late
        });
        if was == Some(true) {
            tracing::info!("an application answers again");
            self.queue_redraw();
        }
    }

    /// Since when `window` has not answered, once it is late: its application was pinged
    /// `TIMEOUT` ago or more without an answer.
    pub fn unresponsive_since(&self, window: &Window) -> Option<Instant> {
        let timeout = self.unresponsive_timeout();
        let client = client_of(window)?;
        watch(&client, |w| w.pinged)
            .flatten()
            .map(|at| at + timeout)
            .filter(|late| Instant::now() >= *late)
    }

    /// Whether `window` carries the card now: late, « Attendre » not chosen in the last `WAIT`,
    /// and the front window of its application.
    pub fn unresponsive_asks(&self, window: &Window) -> bool {
        if self.unresponsive_since(window).is_none() {
            return false;
        }
        let Some(client) = client_of(window) else {
            return false;
        };
        let waiting = watch(&client, |w| {
            w.waited.is_some_and(|at| at.elapsed() < ui::WAIT)
        });
        if waiting == Some(true) {
            return false;
        }
        let front = self
            .space
            .elements()
            .filter(|w| self.is_visible(w) && client_of(w).as_ref() == Some(&client))
            .max_by_key(|w| crate::window_data(w).focused_at.get());
        front == Some(window)
    }

    /// The whole frame of `window` in the space, its title bar included.
    fn whole(&self, window: &Window) -> Option<RectF> {
        let mut rect = self.space.element_geometry(window)?.to_f64();
        let inset = f64::from(crate::decorations::inset(window));
        rect.loc.y -= inset;
        rect.size.h += inset;
        Some(rect)
    }

    /// The card of `window`, where it is now, while it shows.
    pub fn unresponsive_card(&self, window: &Window) -> Option<Card> {
        if !self.unresponsive_asks(window) {
            return None;
        }
        let title = ui::text::title(State::title(window).as_deref());
        Some(card(self.whole(window)?, &title))
    }

    /// The window under `at` whose card is shown, front first, and the card.
    fn card_at(&self, at: Point<f64, Logical>) -> Option<(Window, Card)> {
        let (window, _) = self.space.element_under(at)?;
        let window = window.clone();
        let card = self.unresponsive_card(&window)?;
        card.rect.contains(at).then_some((window, card))
    }

    /// The pointer moved: a button of a card lights under it.
    pub(crate) fn unresponsive_motion(&mut self, at: Point<f64, Logical>) {
        let hovered = self.card_at(at).map(|(window, card)| {
            let button = card
                .buttons
                .iter()
                .find(|(_, r)| r.contains(at))
                .map(|b| b.0);
            (window, button)
        });
        if hovered != self.unresponsive.hovered {
            self.unresponsive.hovered = hovered;
            self.queue_redraw();
        }
    }

    /// A press or a release of the left button at `at`: the card takes the press on it, and
    /// its release. Whether it took it.
    pub(crate) fn unresponsive_button(&mut self, pressed: bool, at: Point<f64, Logical>) -> bool {
        if !pressed {
            return std::mem::take(&mut self.unresponsive.swallowed);
        }
        let Some((window, card)) = self.card_at(at) else {
            return false;
        };
        self.unresponsive.swallowed = true;
        match card
            .buttons
            .iter()
            .find(|(_, r)| r.contains(at))
            .map(|b| b.0)
        {
            Some(Button::Wait) => self.unresponsive_wait(&window),
            Some(Button::ForceQuit) => {
                tracing::info!(
                    title = State::title(&window),
                    "forced to quit: not responding"
                );
                self.force_quit(&window);
            }
            None => {}
        }
        self.queue_redraw();
        true
    }

    /// « Attendre »: the card goes, and comes back after `WAIT` if nothing answers.
    pub fn unresponsive_wait(&mut self, window: &Window) {
        let Some(client) = client_of(window) else {
            return;
        };
        watch(&client, |w| w.waited = Some(Instant::now()));
        self.queue_redraw();
        let _ = self.loop_handle.insert_source(
            Timer::from_duration(ui::WAIT + Duration::from_millis(10)),
            |_, _, state| {
                state.queue_redraw();
                TimeoutAction::Drop
            },
        );
    }
}

/// A picture drawn again only when what it shows changes; `id` tells.
fn picture(
    state: &State,
    id: u64,
    draw: impl FnOnce() -> Option<Pixmap>,
) -> Option<crate::picture::Picture> {
    let mut kept = state.unresponsive.pictures.borrow_mut();
    if let Some((_, picture)) = kept.iter().find(|(k, _)| *k == id) {
        return Some(picture.clone());
    }
    let picture = crate::picture::Picture::of(draw()?, id);
    kept.push((id, picture.clone()));
    if kept.len() > 6 {
        kept.remove(0);
    }
    Some(picture)
}

/// The veil over `window` while it does not answer, and its card, in front of it; whether
/// they move.
pub(crate) fn push_items(
    items: &mut Vec<Item>,
    state: &State,
    (window, visual, decorated): (&Window, Visual, bool),
    view: &View,
) -> bool {
    let Some(since) = state.unresponsive_since(window) else {
        return false;
    };
    let share = |t: Duration| match sherlock_ui::motion::still() {
        true => 1.0,
        false => (t.as_secs_f32() / ui::FADE.as_secs_f32()).clamp(0.0, 1.0),
    };
    let alpha = share(since.elapsed()) * visual.opacity;
    let owner = window.wl_surface().map(|s| s.id());
    let inset = match decorated {
        true => f64::from(sherlock_ui::decorations::INSET) * visual.scale,
        false => 0.0,
    };
    let mut whole = visual.rect;
    whole.loc.y -= inset;
    whole.size.h += inset;
    if let Some(card) = state.unresponsive_card(window) {
        let card = Card {
            rect: Rectangle::new(
                card.rect.loc + (whole.loc - state.whole(window).unwrap_or(whole).loc),
                card.rect.size,
            ),
            ..card
        };
        let hovered = state
            .unresponsive
            .hovered
            .as_ref()
            .filter(|(w, _)| w == window)
            .and_then(|(_, b)| *b);
        let scale = view.scale as f32;
        let id = {
            use std::hash::{Hash as _, Hasher as _};
            let mut hasher = std::hash::DefaultHasher::new();
            format!("{:?}{:?}{scale}{hovered:?}", card.title, card.rect.size).hash(&mut hasher);
            format!("{:?}", color::palette().window).hash(&mut hasher);
            hasher.finish()
        };
        let picture = picture(state, id, || draw(&card, scale, hovered));
        let colors = sherlock_ui::projection::Colors::of(color::palette());
        let parts = [
            Part::Unresponsive(0),
            Part::Unresponsive(1),
            Part::Unresponsive(2),
            Part::Unresponsive(3),
        ];
        let mut glass = Vec::new();
        crate::projection::glass(
            &mut glass,
            view,
            (card.rect, ui::RADIUS, alpha),
            (parts, picture),
            &colors,
        );
        // Each window has its own card: its keys say whose.
        for item in glass {
            items.push(match item {
                Item::Picture {
                    key,
                    rect,
                    picture,
                    alpha,
                } => Item::Picture {
                    key: Key::of(owner.clone(), key.part),
                    rect,
                    picture,
                    alpha,
                },
                Item::Shape {
                    key,
                    rect,
                    fill,
                    border,
                    border_width,
                    radius,
                    alpha,
                } => Item::Shape {
                    key: Key::of(owner.clone(), key.part),
                    rect,
                    fill,
                    border,
                    border_width,
                    radius,
                    alpha,
                },
                Item::Shadow {
                    key,
                    shadow,
                    color,
                    radius,
                    alpha,
                } => Item::Shadow {
                    key: Key::of(owner.clone(), key.part),
                    shadow,
                    color,
                    radius,
                    alpha,
                },
                Item::Blur { key, rects, alpha } => Item::Blur {
                    key: Key::of(owner.clone(), key.part),
                    rects,
                    alpha,
                },
                other => other,
            });
        }
    }
    let frame = view.rect(whole);
    let at_rest = whole.size.to_f64().downscale(visual.scale).to_i32_round();
    let radius = crate::render::corner_radius(at_rest)
        * view.scale as f32
        * visual.scale as f32
        * visual.decoration;
    let veil = Colors::of(color::palette()).veil.premultiplied();
    items.push(Item::Shape {
        key: Key::of(owner, Part::Unresponsive(4)),
        rect: frame,
        fill: veil,
        border: veil,
        border_width: 0.0,
        radius,
        alpha: alpha * ui::VEIL,
    });
    alpha < 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The card sits in the middle of the window, its buttons at the bottom right, « Forcer à
    /// quitter » last, inside its padding.
    #[test]
    fn the_card_is_in_the_middle_and_its_buttons_at_its_corner() {
        let whole = Rectangle::new((100.0, 50.0).into(), (800.0, 600.0).into());
        let card = card(whole, "«\u{a0}Nébuleuse\u{a0}» ne répond pas");
        let center = |r: RectF| (r.loc.x + r.size.w / 2.0, r.loc.y + r.size.h / 2.0);
        assert_eq!(center(card.rect), center(whole));
        let [(first, wait), (last, quit)] = card.buttons;
        assert_eq!((first, last), (Button::Wait, Button::ForceQuit));
        assert!(wait.loc.x + wait.size.w < quit.loc.x);
        let pad = f64::from(ui::PADDING);
        let right = card.rect.loc.x + card.rect.size.w;
        let bottom = card.rect.loc.y + card.rect.size.h;
        assert!((quit.loc.x + quit.size.w - (right - pad)).abs() < 0.01);
        assert!((quit.loc.y + quit.size.h - (bottom - pad)).abs() < 0.01);
        assert!(wait.loc.x >= card.rect.loc.x + pad);
        assert!(!card.body.is_empty() && card.body.len() <= 2);
    }

    /// The card draws its title, its sentence and its buttons, at scales 1 and 2: there is
    /// ink in each of their places.
    #[test]
    fn the_card_draws_what_it_says() {
        if fonts().is_none() {
            return;
        }
        let whole = Rectangle::new((0.0, 0.0).into(), (800.0, 600.0).into());
        let card = card(whole, "«\u{a0}Nébuleuse\u{a0}» ne répond pas");
        for s in [1.0f32, 2.0] {
            let pixmap = draw(&card, s, Some(Button::Wait)).unwrap();
            assert_eq!(pixmap.width(), (card.rect.size.w as f32 * s).ceil() as u32);
            let inked = |(x0, y0, x1, y1): (f32, f32, f32, f32)| {
                let mut n = 0;
                for y in (y0 * s) as u32..(y1 * s) as u32 {
                    for x in (x0 * s) as u32..(x1 * s) as u32 {
                        n += usize::from(pixmap.pixel(x, y).is_some_and(|p| p.alpha() > 128));
                    }
                }
                n
            };
            let pad = ui::PADDING;
            assert!(
                inked((pad, pad, 300.0, pad + ui::title_line())) > 50,
                "title at {s}"
            );
            for (button, at) in &card.buttons {
                let x = (at.loc.x - card.rect.loc.x) as f32;
                let y = (at.loc.y - card.rect.loc.y) as f32;
                let r = (x, y, x + at.size.w as f32, y + at.size.h as f32);
                assert!(inked(r) > 200, "{button:?} at {s}");
            }
        }
    }
}
