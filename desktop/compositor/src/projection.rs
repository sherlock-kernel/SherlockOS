//! The projection chooser (lot D-39): Super + P opens a small panel in the middle of each
//! screen, with four choices: the laptop's screen alone, both showing the same, the second to
//! the right, the second alone. Super + P again, or the arrows, move the choice; Enter or a click
//! applies it, Escape or a click outside closes. Space switches Do not disturb for the time of
//! the projection.
//!
//! A choice is a whole configuration of the screens (ADR 0025, `displays.rs`): checked, then
//! applied, then saved with the screens; the second screen keeps how it was projected on
//! (`projection` in `displays.conf`), taken again when it is plugged in. Duplicating screens of
//! different sizes scales the second so that it shows the whole of the laptop's screen, centred.
//! When the last screen lit is unplugged, the laptop's screen comes back (`relight`).

use std::path::PathBuf;
use std::time::Duration;

use desktop_config::displays::Projection;
use sherlock_ui::{
    color,
    projection::{self as ui, Colors, text},
};
use smithay::{
    input::keyboard::Keysym,
    output::{Mode, Output},
    reexports::calloop::RegistrationToken,
    utils::{Logical, Point, Rectangle, Size},
};

use crate::{
    State,
    damage::{Key, Part},
    displays::{Setting, Wanted},
    mission_control::RectF,
    output::View,
    render::Item,
};

/// The panel while it is open.
#[derive(Debug, Clone, Copy)]
struct Open {
    /// The choice under the highlight, and the one before it, for the slide.
    selected: usize,
    previous: usize,
    /// When it opened, and when the highlight last moved.
    opened_at: Duration,
    moved_at: Duration,
    do_not_disturb: bool,
    /// The card under the pointer.
    hovered: Option<usize>,
}

/// A screen plugged in, said by a bubble (lot D-39c): when, its name, how it is projected on.
#[derive(Debug, Clone)]
struct Plugged {
    at: Duration,
    name: String,
    choice: Projection,
    hovered: bool,
}

/// The chooser, and Do not disturb as it was before a projection switched it on.
#[derive(Debug, Default)]
pub struct Chooser {
    open: Option<Open>,
    /// The panel going away: since when, and as it was (lot D-39c).
    closing: Option<(Duration, Open)>,
    /// `notifications.conf`, in the real session; none in the tests that do not give one.
    notifications: Option<PathBuf>,
    /// Do not disturb was switched on by a projection: switched off again when it ends.
    switched_on: bool,
    /// The screens the open panel was drawn on, for the log (lot Q-67).
    drawn: std::cell::RefCell<Vec<String>>,
    /// A presentation runs, « Dupliquer » or « Étendre » chosen with Super + P: notifications
    /// show on the laptop's screen only (lot D-39b).
    presenting: bool,
    /// The screens changed: they come back from black since then (lot D-39c).
    transition: Option<Duration>,
    /// Screens plugged in, coming from black since then.
    arrivals: Vec<(Output, Duration)>,
    plugged: Option<Plugged>,
    /// The timer that closes the panel after `IDLE_CLOSE` without a change of the choice.
    timer: Option<RegistrationToken>,
    /// The last pictures drawn, and what they were drawn from.
    pictures: std::cell::RefCell<Vec<(u64, crate::picture::Picture)>>,
}

/// The anchored surfaces of the shell that live on the main screen (`main_index`): the bar, the
/// dock, the notifications' bubbles (ADR 0025, lot G-04) and the desktop's icons (lot DK-01).
/// Created without a screen of their own, they go there, and follow it when another screen
/// becomes the main one (`State::follow_main_screen`). During a presentation, the main screen is the laptop's: the
/// notifications stay there (lot D-39b).
pub(crate) const MAIN_SCREEN_LAYERS: [&str; 4] = ["bar", "dock", "notifications", "desktop"];

/// What the panel is on the main screen: its rectangle, the cards, the line of Do not disturb.
#[derive(Debug, Clone)]
pub struct Layout {
    pub panel: RectF,
    pub title: RectF,
    pub tiles: [RectF; 4],
    pub option: RectF,
}

/// The bubble of a screen plugged in, and its button « Changer ».
#[derive(Debug, Clone)]
pub struct Bubble {
    pub rect: RectF,
    pub button: RectF,
}

/// The internal screen: its connector is `eDP`, `LVDS` or `DSI`.
pub(crate) fn internal(output: &Output) -> bool {
    internal_connector(&output.name())
}

/// The connector named `name` (`eDP-1`, `HDMI-A-2`) is a laptop's own screen.
pub(crate) fn internal_connector(name: &str) -> bool {
    ["eDP", "LVDS", "DSI"].iter().any(|p| name.starts_with(p))
}

/// Which of `screens` is the main one, each given as (internal, its place when lit): a laptop's
/// own screen; else the one lit at the origin of the space, which Control Room calls the main
/// screen and moves with « En faire l'écran principal » (docs/control-room.md); else the first.
/// A desktop has no internal screen: the first connector the card names (HDMI before
/// DisplayPort on some cards) was taken for the laptop's, and the user's main screen was ignored
/// (lot G-02).
pub(crate) fn main_index(screens: &[(bool, Option<(i32, i32)>)]) -> Option<usize> {
    if screens.is_empty() {
        return None;
    }
    screens
        .iter()
        .position(|(internal, _)| *internal)
        .or_else(|| screens.iter().position(|(_, at)| *at == Some((0, 0))))
        .or(Some(0))
}

/// The order to plug `screens` in, given as for `main_index` with their saved places: the main
/// one first, the others as the card lists them. Clients see the screens' `wl_output` in the
/// order they were plugged in, and many take the first for the main one: the lock and login
/// screens put their form on their first surface until the keyboard comes, XWayland lists them
/// in that order and Wine makes the first the primary monitor of the games (lot G-04).
pub fn main_first(screens: &[(bool, Option<(i32, i32)>)]) -> Vec<usize> {
    let main = main_index(screens);
    main.into_iter()
        .chain((0..screens.len()).filter(|i| Some(*i) != main))
        .collect()
}

/// The label of a choice.
fn label(choice: Projection) -> &'static str {
    match choice {
        Projection::Laptop => text::LAPTOP.get(),
        Projection::Duplicate => text::DUPLICATE.get(),
        Projection::Extend => text::EXTEND.get(),
        Projection::Second => text::SECOND.get(),
    }
}

/// The size in points of a screen at `mode` and `scale`.
fn logical(mode: Mode, scale: f64) -> Size<f64, Logical> {
    (
        f64::from(mode.size.w) / scale,
        f64::from(mode.size.h) / scale,
    )
        .into()
}

/// The dots per inch a point is given on a screen other than the laptop's, for its own scale
/// (lot Q-322): a 27-inch 4K screen (163 dots per inch) gets 1.5, a 24-inch 1080p one 1.
const DOTS_PER_POINT: f64 = 110.0;
/// The smallest size in points a screen's own scale leaves it.
const ROOM: (f64, f64) = (1280.0, 720.0);

/// The scale a screen other than the laptop's gets of its own when nothing was chosen for it
/// (lot Q-322): from its size in pixels and in millimetres (its EDID), about `DOTS_PER_POINT`
/// dots per inch per point, in quarters, from 1 to 3, and never so large that it would show
/// less than `ROOM` points. A size of 0 is how an EDID says « a projector » (or a size it does
/// not know): 1. Never under 1, as on Windows, macOS, GNOME and KDE.
pub fn natural_scale(pixels: (i32, i32), millimetres: (i32, i32)) -> f64 {
    if pixels.0 <= 0 || pixels.1 <= 0 || millimetres.0 <= 0 || millimetres.1 <= 0 {
        return 1.0;
    }
    let dpi = f64::from(pixels.0) / (f64::from(millimetres.0) / 25.4);
    let wanted = (dpi / DOTS_PER_POINT * 4.0).round() / 4.0;
    let room = (f64::from(pixels.0) / ROOM.0).min(f64::from(pixels.1) / ROOM.1);
    let room = (room * 4.0).floor() / 4.0;
    wanted.min(room).clamp(1.0, 3.0)
}

/// The scale a screen keeps of its own, from its scale `now` (lot Q-322): the laptop's keeps
/// whatever it has; another screen never goes under 1 (a 0.5 left by the « Dupliquer » of
/// before, or saved so in `displays.conf`), and takes its `natural` scale instead.
pub fn own_scale(internal: bool, now: f64, natural: f64) -> f64 {
    if internal || now >= 1.0 {
        now
    } else {
        natural.max(1.0)
    }
}

/// `area` points fitted into a frame of `pixels`, centred (lot Q-322): the scale they are drawn
/// at, and the rectangle of the frame they fill, `(x, y, width, height)`; the rest stays black.
pub fn fitted(pixels: (i32, i32), area: (i32, i32)) -> (f64, (i32, i32, i32, i32)) {
    let fit = (f64::from(pixels.0) / f64::from(area.0.max(1)))
        .min(f64::from(pixels.1) / f64::from(area.1.max(1)));
    let size = (
        (f64::from(area.0) * fit).round() as i32,
        (f64::from(area.1) * fit).round() as i32,
    );
    let at = ((pixels.0 - size.0) / 2, (pixels.1 - size.1) / 2);
    (fit, (at.0, at.1, size.0, size.1))
}

/// « Dupliquer » for two screens, each given by its mode in pixels and its own scale (lot
/// Q-322), as Windows, macOS, GNOME and KDE do it: the shared desktop is the smaller of the two,
/// at its own scale (a projector of 1024 × 768 at 1, sharp); the other screen mirrors it, scaled
/// up to fill its frame, with black bars where the shapes differ. Neither screen changes its
/// scale: the « Étendre » that follows finds each at its own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Duplicated {
    /// Where the second screen goes in the space, the laptop's at the origin: centred on it.
    pub second_at: (i32, i32),
    /// The second screen is the shared desktop, and the laptop's mirrors it; else the reverse.
    pub second_shown: bool,
    /// The shared desktop, in points.
    pub desktop: (i32, i32),
    /// The scale the mirror draws the desktop at, and the rectangle of its frame it fills.
    pub fit: f64,
    pub frame: (i32, i32, i32, i32),
}

/// The size in points of a screen of `pixels` at `scale`, rounded as the space does it.
fn points(pixels: (i32, i32), scale: f64) -> (i32, i32) {
    (
        (f64::from(pixels.0) / scale).round() as i32,
        (f64::from(pixels.1) / scale).round() as i32,
    )
}

/// Which of two screens of `laptop` and `second` points is the shared desktop of « Dupliquer »:
/// the second when it is the smaller (`Duplicated`).
pub fn second_shown(laptop: (i32, i32), second: (i32, i32)) -> bool {
    let area = |(w, h): (i32, i32)| i64::from(w) * i64::from(h);
    area(second) < area(laptop)
}

/// « Dupliquer » for a laptop's screen of `laptop` pixels at its scale and a second screen of
/// `second` pixels at its own (`Duplicated`).
pub fn duplicate(laptop: ((i32, i32), f64), second: ((i32, i32), f64)) -> Duplicated {
    let (l, s) = (points(laptop.0, laptop.1), points(second.0, second.1));
    let shown = second_shown(l, s);
    let (desktop, mirror) = if shown { (s, laptop.0) } else { (l, second.0) };
    let (fit, frame) = fitted(mirror, desktop);
    let centred = |a: i32, b: i32| (f64::from(a - b) / 2.0).round() as i32;
    Duplicated {
        second_at: (centred(l.0, s.0), centred(l.1, s.1)),
        second_shown: shown,
        desktop,
        fit,
        frame,
    }
}

impl State {
    /// Where Do not disturb is switched for a projection (`notifications.conf`).
    pub fn set_projection_notifications(&mut self, path: Option<PathBuf>) {
        self.projection.notifications = path;
    }

    pub fn projection_open(&self) -> bool {
        self.projection.open.is_some()
    }

    /// The choice under the highlight, while the panel is open.
    pub fn projection_selected(&self) -> Option<Projection> {
        self.projection.open.map(|o| Projection::ALL[o.selected])
    }

    /// The laptop's screen and the second one, lit or not: the main screen (`main_index`); the
    /// first other one. `None` with a single screen.
    pub fn projection_screens(&self) -> Option<(Output, Output)> {
        let heads = self.heads();
        let places: Vec<(bool, Option<(i32, i32)>)> = heads
            .iter()
            .map(|(screen, lit)| {
                (
                    internal(&screen.output),
                    lit.map(|l| (l.position.x, l.position.y)),
                )
            })
            .collect();
        let laptop = heads.get(main_index(&places)?)?.0.output.clone();
        let second = heads
            .iter()
            .map(|(screen, _)| &screen.output)
            .find(|o| **o != laptop)?
            .clone();
        Some((laptop, second))
    }

    /// The main screen among the lit ones (`main_index`): where the pointer starts, the bar,
    /// the dock and the notifications show, and the game mode opens (lot G-04). When it mirrors
    /// a smaller screen (« Dupliquer » on a projector, lot Q-322), the screen it shows.
    pub fn main_screen(&self) -> Option<Output> {
        let places: Vec<(bool, Option<(i32, i32)>)> = self
            .screens
            .iter()
            .map(|s| {
                let at = self
                    .space
                    .output_geometry(&s.output)
                    .map(|a| (a.loc.x, a.loc.y));
                (internal(&s.output), at)
            })
            .collect();
        let main = self.screens.get(main_index(&places)?)?.output.clone();
        Some(self.mirror_of(&main).unwrap_or(main))
    }

    /// How the screens are projected now, as far as one of the four says it.
    pub fn projection_now(&self) -> Option<Projection> {
        let (laptop, second) = self.projection_screens()?;
        let heads = self.heads();
        let lit = |o: &Output| heads.iter().find(|(s, _)| s.output == *o).and_then(|h| h.1);
        Some(match (lit(&laptop), lit(&second)) {
            (Some(_), None) => Projection::Laptop,
            (None, Some(_)) => Projection::Second,
            (Some(a), Some(b)) => {
                let (a, b) = (
                    Rectangle::new(a.position.to_f64(), logical(a.mode, a.scale)),
                    Rectangle::new(b.position.to_f64(), logical(b.mode, b.scale)),
                );
                if a.overlaps(b) {
                    Projection::Duplicate
                } else {
                    Projection::Extend
                }
            }
            (None, None) => return None,
        })
    }

    /// Super + P: opens the panel on the current projection, or moves to the next choice
    /// when it is open. Nothing with a single screen.
    pub fn toggle_projection(&mut self) {
        let now = self.now();
        self.queue_redraw();
        if self.projection.open.is_some() {
            self.move_projection(1);
            if let Some(open) = self.projection.open {
                let selected = Projection::ALL[open.selected].as_str();
                tracing::info!(selected, "Super + P again: the next choice");
            }
            return;
        }
        let Some((laptop, second)) = self.projection_screens() else {
            tracing::info!("Super + P: a single screen, nothing to project on");
            return;
        };
        let current = self.projection_now().unwrap_or(Projection::Laptop);
        let selected = Projection::ALL
            .iter()
            .position(|p| *p == current)
            .unwrap_or(0);
        self.projection.open = Some(Open {
            selected,
            previous: selected,
            opened_at: now,
            moved_at: now,
            do_not_disturb: true,
            hovered: None,
        });
        self.projection.closing = None;
        self.projection.plugged = None;
        self.projection.drawn.borrow_mut().clear();
        self.arm_projection_timer();
        tracing::info!(
            laptop = laptop.name(),
            second = second.name(),
            now = current.as_str(),
            selected = Projection::ALL[selected].as_str(),
            "Super + P: the projection chooser opens"
        );
    }

    /// The highlight moves `step` cards on, round.
    fn move_projection(&mut self, step: usize) {
        let now = self.now();
        let Some(open) = self.projection.open.as_mut() else {
            return;
        };
        let count = Projection::ALL.len();
        open.previous = open.selected;
        open.selected = (open.selected + step) % count;
        open.moved_at = now;
        self.arm_projection_timer();
        self.queue_redraw();
    }

    /// The panel closes, without applying anything, `IDLE_CLOSE` after the choice last moved.
    fn arm_projection_timer(&mut self) {
        use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
        if let Some(token) = self.projection.timer.take() {
            self.loop_handle.remove(token);
        }
        let timer = Timer::from_duration(ui::IDLE_CLOSE);
        let armed = self.loop_handle.insert_source(timer, |_, _, state| {
            state.projection.timer = None;
            let idle = state
                .projection
                .open
                .is_some_and(|o| state.now().saturating_sub(o.moved_at) >= ui::IDLE_CLOSE);
            if idle {
                tracing::info!("projection chooser: closed after a while without a change");
                state.close_projection();
            }
            TimeoutAction::Drop
        });
        match armed {
            Ok(token) => self.projection.timer = Some(token),
            Err(err) => tracing::warn!("projection chooser timer: {}", err.error),
        }
    }

    /// The panel goes, on its spring, without applying anything.
    fn close_projection(&mut self) {
        if let Some(open) = self.projection.open.take() {
            self.projection.closing = Some((self.now(), open));
        }
        if let Some(token) = self.projection.timer.take() {
            self.loop_handle.remove(token);
        }
        self.queue_redraw();
    }

    /// Applies the choice of the panel, which closes; the screens come back from black when
    /// the choice changes them (lot D-39c).
    fn apply_projection(&mut self, choice: Projection, quiet: bool) {
        let changes = self.projection_now() != Some(choice);
        self.close_projection();
        if changes && !sherlock_ui::motion::still() {
            self.projection.transition = Some(self.now());
        }
        self.project(choice, quiet);
    }

    /// The pointer over the panel: the card under it is lit.
    pub(crate) fn projection_motion(&mut self, at: Point<f64, Logical>) {
        let hovered = self
            .projection_main()
            .and_then(|o| self.projection_layout(&o))
            .and_then(|l| l.tiles.iter().position(|t| t.contains(at)));
        if let Some(open) = self.projection.open.as_mut()
            && open.hovered != hovered
        {
            open.hovered = hovered;
            self.queue_redraw();
        }
        let over = self
            .projection_main()
            .and_then(|o| self.plugged_layout(&o))
            .is_some_and(|b| b.button.contains(at));
        if let Some(plugged) = self.projection.plugged.as_mut()
            && plugged.hovered != over
        {
            plugged.hovered = over;
            self.queue_redraw();
        }
    }

    /// A key while the panel is open.
    pub fn projection_key(&mut self, sym: Keysym) {
        self.queue_redraw();
        let Some(open) = self.projection.open else {
            return;
        };
        let count = Projection::ALL.len();
        match sym {
            Keysym::Right | Keysym::Down | Keysym::p | Keysym::P => self.move_projection(1),
            Keysym::Left | Keysym::Up => self.move_projection(count - 1),
            Keysym::space => {
                if let Some(open) = self.projection.open.as_mut() {
                    open.do_not_disturb = !open.do_not_disturb;
                }
            }
            Keysym::Return | Keysym::KP_Enter => {
                let choice = Projection::ALL[open.selected];
                tracing::info!(choice = choice.as_str(), "projection chooser: Enter");
                self.apply_projection(choice, open.do_not_disturb);
            }
            Keysym::Escape => {
                tracing::info!("projection chooser: closed by Escape");
                self.close_projection();
            }
            _ => {}
        }
    }

    /// A click while the panel is open: on a card, its choice is applied; outside, the panel
    /// closes without a change.
    pub fn projection_click(&mut self, at: Point<f64, Logical>) {
        let Some(open) = self.projection.open else {
            return;
        };
        self.queue_redraw();
        let layout = self
            .projection_main()
            .and_then(|o| self.projection_layout(&o));
        if let Some(layout) = layout {
            if let Some(i) = layout.tiles.iter().position(|t| t.contains(at)) {
                let choice = Projection::ALL[i];
                tracing::info!(
                    choice = choice.as_str(),
                    "projection chooser: a click on a choice"
                );
                self.apply_projection(choice, open.do_not_disturb);
                return;
            }
            if layout.option.contains(at) {
                if let Some(open) = self.projection.open.as_mut() {
                    open.do_not_disturb = !open.do_not_disturb;
                }
                return;
            }
            if layout.panel.contains(at) {
                return;
            }
        }
        tracing::info!("projection chooser: closed by a click outside");
        self.close_projection();
    }

    /// A press on the bubble of a screen plugged in: « Changer » opens the chooser. Whether it
    /// took the press.
    pub(crate) fn plugged_click(&mut self, at: Point<f64, Logical>) -> bool {
        let Some(bubble) = self.projection_main().and_then(|o| self.plugged_layout(&o)) else {
            return false;
        };
        if bubble.button.contains(at) {
            self.projection.plugged = None;
            self.toggle_projection();
            return true;
        }
        bubble.rect.contains(at)
    }

    /// Applies `choice`, and Do not disturb for the time of the projection when `quiet`.
    pub fn project(&mut self, choice: Projection, quiet: bool) {
        let Some(wanted) = self.projection_wanted(choice) else {
            return;
        };
        match self.apply_screens(&wanted) {
            Ok(()) => {
                tracing::info!(choice = choice.as_str(), "projection");
                // Where each screen shows, for the log (lot Q-68).
                for (output, view) in self.views() {
                    tracing::info!(
                        screen = output.name(),
                        area = ?view.area,
                        scale = view.scale,
                        "projection: the screen shows"
                    );
                }
                self.projection.presenting =
                    matches!(choice, Projection::Duplicate | Projection::Extend);
                if choice == Projection::Duplicate {
                    self.gather_on_desktop();
                }
                if let Some((_, second)) = self.projection_screens() {
                    self.remember_projection(&second, choice);
                }
                self.projection_quiet(choice != Projection::Laptop && quiet);
            }
            Err(err) => tracing::warn!(choice = choice.as_str(), "projection refused: {err}"),
        }
    }

    /// The scale `output` keeps of its own (`own_scale`, lot Q-322): what it has, except under 1
    /// on a screen other than the laptop's, which takes its natural scale (`natural_scale`).
    pub fn own_scale_of(&self, output: &Output) -> f64 {
        let now = output.current_scale().fractional_scale();
        let pixels = output
            .current_mode()
            .map_or((0, 0), |m| (m.size.w, m.size.h));
        let size = output.physical_properties().size;
        own_scale(
            internal(output),
            now,
            natural_scale(pixels, (size.w, size.h)),
        )
    }

    /// The configuration of `choice`: each screen at its current mode (its preferred one when
    /// it is off) and its own scale (`own_scale_of`), the laptop's at the origin. « Dupliquer »
    /// centres the second on the laptop's (`duplicate`): the smaller of the two is the desktop
    /// both show, the other mirrors it (`State::mirror_of`).
    pub fn projection_wanted(&self, choice: Projection) -> Option<Vec<Wanted>> {
        let (laptop, second) = self.projection_screens()?;
        let heads = self.heads();
        let mode_of = |o: &Output| {
            let (screen, lit) = heads.iter().find(|(s, _)| s.output == *o)?;
            lit.map(|l| l.mode)
                .or_else(|| screen.details.modes.first().copied())
                .or_else(|| o.current_mode())
        };
        let (laptop_mode, second_mode) = (mode_of(&laptop)?, mode_of(&second)?);
        let at = |output: &Output, mode: Mode, x: i32, y: i32, scale: f64| Wanted {
            output: output.clone(),
            on: Some(Setting {
                mode: Some(mode),
                position: Some((x, y).into()),
                transform: None,
                scale: Some(scale),
            }),
        };
        let off = |output: &Output| Wanted {
            output: output.clone(),
            on: None,
        };
        let laptop_scale = self.own_scale_of(&laptop);
        let second_scale = self.own_scale_of(&second);
        let laptop_size = logical(laptop_mode, laptop_scale);
        let mut wanted = match choice {
            Projection::Laptop => vec![at(&laptop, laptop_mode, 0, 0, laptop_scale), off(&second)],
            Projection::Second => vec![off(&laptop), at(&second, second_mode, 0, 0, second_scale)],
            Projection::Extend => vec![
                at(&laptop, laptop_mode, 0, 0, laptop_scale),
                at(
                    &second,
                    second_mode,
                    laptop_size.w.round() as i32,
                    0,
                    second_scale,
                ),
            ],
            Projection::Duplicate => {
                let pixels = |m: Mode| (m.size.w, m.size.h);
                let duplicated = duplicate(
                    (pixels(laptop_mode), laptop_scale),
                    (pixels(second_mode), second_scale),
                );
                let (x, y) = duplicated.second_at;
                vec![
                    at(&laptop, laptop_mode, 0, 0, laptop_scale),
                    at(&second, second_mode, x, y, second_scale),
                ]
            }
        };
        // Any other screen stays as it is.
        wanted.retain(|w| w.output == laptop || w.output == second);
        Some(wanted)
    }

    /// The screens are as `choice` would put them: places and scales.
    fn projected_as_wanted(&self, choice: Projection) -> bool {
        let Some(wanted) = self.projection_wanted(choice) else {
            return false;
        };
        let heads = self.heads();
        wanted.iter().all(|w| {
            let lit = heads
                .iter()
                .find(|(s, _)| s.output == w.output)
                .and_then(|(_, lit)| *lit);
            match (&w.on, lit) {
                (None, None) => true,
                (Some(setting), Some(lit)) => {
                    setting.position.is_none_or(|p| p == lit.position)
                        && setting.scale.is_none_or(|s| (s - lit.scale).abs() < 1e-6)
                }
                _ => false,
            }
        })
    }

    /// Switches Do not disturb on for a projection, or back off once it ends if a projection
    /// switched it on. Through `notifications.conf`, which the notifications daemon follows.
    fn projection_quiet(&mut self, on: bool) {
        let Some(path) = self.projection.notifications.clone() else {
            return;
        };
        let (mut config, _) =
            notifications_config::NotificationsConfig::load(&path).unwrap_or_default();
        let change = match (on, config.do_not_disturb, self.projection.switched_on) {
            (true, false, _) => Some(true),
            (false, true, true) => Some(false),
            _ => None,
        };
        let Some(value) = change else {
            if !on {
                self.projection.switched_on = false;
            }
            return;
        };
        config.do_not_disturb = value;
        match config.save(&path) {
            Ok(()) => self.projection.switched_on = value,
            Err(err) => tracing::warn!("Do not disturb for the projection: {err}"),
        }
    }

    /// The second screen `output` was plugged in: projected on as it was last time, if it was;
    /// it comes from black, and a bubble says how it is projected on, with « Changer » (lot
    /// D-39c).
    pub(crate) fn projection_plugged(&mut self, output: &Output) {
        let second = self
            .projection_screens()
            .is_some_and(|(_, second)| second == *output);
        if second && !sherlock_ui::motion::still() {
            let now = self.now();
            self.projection.arrivals.retain(|(o, _)| o != output);
            self.projection.arrivals.push((output.clone(), now));
        }
        let saved = self.saved_projection(output);
        let output = output.clone();
        // Not while the screen is being added: the hardware is busy with it.
        self.loop_handle.insert_idle(move |state| {
            if !state
                .projection_screens()
                .is_some_and(|(_, second)| second == output)
            {
                return;
            }
            // Already as last time (the screens placed from displays.conf): nothing to do. The
            // projection lays its screens out again, the main one at the origin and the other on
            // its right, which undid an arrangement made in Control Room at each start (lot G-02).
            // « Dupliquer » is laid out again unless it already is as it would be: a projector
            // saved at 0.5 by the « Dupliquer » of before lot Q-322 comes back at its own scale,
            // centred, and the laptop's screen mirrors it.
            let again = |c: &Projection| {
                state.projection_now() != Some(*c)
                    || (*c == Projection::Duplicate && !state.projected_as_wanted(*c))
            };
            if let Some(choice) = saved.filter(again) {
                tracing::info!(
                    screen = output.name(),
                    choice = choice.as_str(),
                    "a screen plugged in: projected on as last time"
                );
                state.project(choice, false);
            }
            let Some(choice) = state.projection_now() else {
                return;
            };
            let properties = output.physical_properties();
            let name = format!("{} {}", properties.make, properties.model);
            let name = name.trim();
            let name = if name.is_empty() || properties.make == "compositor" {
                output.name()
            } else {
                name.to_owned()
            };
            // The names come from the screen's EDID, which the screen writes: printable
            // characters only, and short.
            let name: String = name
                .chars()
                .filter(|c| !c.is_control() && !matches!(c, '\u{200b}'..='\u{206f}'))
                .take(ui::BUBBLE_NAME)
                .collect();
            state.projection.plugged = Some(Plugged {
                at: state.now(),
                name,
                choice,
                hovered: false,
            });
            state.queue_redraw();
        });
    }

    /// The last screen lit was unplugged while the laptop's was off: it comes back, rather
    /// than leave the machine black.
    pub(crate) fn relight(&mut self) {
        if !self.screens.is_empty() || self.displays.off.is_empty() {
            return;
        }
        self.loop_handle.insert_idle(|state| {
            if !state.screens.is_empty() {
                return;
            }
            let Some(screen) = state.displays.off.first() else {
                return;
            };
            let wanted = Wanted {
                output: screen.output.clone(),
                on: Some(Setting {
                    mode: screen.details.modes.first().copied(),
                    position: Some((0, 0).into()),
                    ..Setting::default()
                }),
            };
            match state.apply_screens(&[wanted]) {
                Ok(()) => tracing::info!("the last screen lit is gone: the laptop's is lit again"),
                Err(err) => tracing::warn!("lighting a screen again: {err}"),
            }
            state.projection_quiet(false);
        });
    }

    /// The laptop's screen while a presentation runs (« Dupliquer » or « Étendre » chosen with
    /// Super + P, both screens still there): where notifications go (lot D-39b). When it
    /// mirrors a smaller screen, the screen it shows, which both screens show (lot Q-322).
    pub fn presentation_screen(&self) -> Option<Output> {
        if !self.projection.presenting {
            return None;
        }
        let (laptop, _) = self.projection_screens()?;
        if !self.space.outputs().any(|o| *o == laptop) {
            return None;
        }
        Some(self.mirror_of(&laptop).unwrap_or(laptop))
    }

    /// « Dupliquer » made the laptop's screen a mirror of a smaller one (lot Q-322): the
    /// windows and the pointer that only the laptop's showed come onto the shared desktop,
    /// on their spring; maximized and snapped ones are fitted to it.
    fn gather_on_desktop(&mut self) {
        let Some((laptop, _)) = self.projection_screens() else {
            return;
        };
        let Some(desktop) = self.mirror_of(&laptop) else {
            return;
        };
        let Some(area) = self.space.output_geometry(&desktop) else {
            return;
        };
        let middle =
            |r: Rectangle<i32, Logical>| r.loc.to_f64() + r.size.to_f64().downscale(2.0).to_point();
        if let Some(pointer) = self.seat.get_pointer()
            && !area.to_f64().contains(pointer.current_location())
        {
            self.pointer_motion(middle(area), 0);
        }
        self.reflow(&desktop);
        let Some(work) = self.work_area(&desktop) else {
            return;
        };
        // Whole windows (their title bar included) not inside the desktop's work area come in:
        // pushed in from the side they stick out of, at its top left corner when larger.
        let inside = |window: &smithay::desktop::Window,
                      loc: Point<i32, Logical>,
                      size: Size<i32, Logical>| {
            let inset = crate::decorations::inset(window);
            let whole: Size<i32, Logical> = Size::from((size.w, size.h + inset));
            let top = loc.y - inset;
            let clamp =
                |at: i32, len: i32, from: i32, room: i32| at.min(from + room - len).max(from);
            Point::from((
                clamp(loc.x, whole.w, work.loc.x, work.size.w),
                clamp(top, whole.h, work.loc.y, work.size.h) + inset,
            ))
        };
        let windows: Vec<smithay::desktop::Window> = self.space.elements().cloned().collect();
        for window in windows {
            let Some(geometry) = self.space.element_geometry(&window) else {
                continue;
            };
            let loc = inside(&window, geometry.loc, geometry.size);
            if loc == geometry.loc {
                continue;
            }
            crate::window_data(&window)
                .motion
                .borrow_mut()
                .animate_next_change();
            self.move_window(&window, loc, false);
        }
        tracing::info!(
            desktop = desktop.name(),
            mirror = laptop.name(),
            "« Dupliquer »: the laptop's screen mirrors the smaller one"
        );
    }

    /// The screen of a new anchored surface that names none: the main screen for the bar, the
    /// dock and the notifications (`MAIN_SCREEN_LAYERS`, lot G-04), the one under the pointer
    /// for the others (the launcher, the panels).
    pub fn screen_for_layer(&self, namespace: &str) -> Option<Output> {
        if MAIN_SCREEN_LAYERS.contains(&namespace) {
            return self
                .presentation_screen()
                .or_else(|| self.main_screen())
                .or_else(|| self.pointer_output());
        }
        self.pointer_output()
    }

    /// The screen the panel and the bubble show on: the laptop's when lit, else the other; the
    /// one the laptop's shows when it mirrors it (lot Q-322).
    pub fn projection_main(&self) -> Option<Output> {
        let (laptop, second) = self.projection_screens()?;
        let lit = |o: &Output| self.space.outputs().any(|x| x == o);
        if lit(&laptop) {
            Some(self.mirror_of(&laptop).unwrap_or(laptop))
        } else {
            lit(&second).then_some(second)
        }
    }

    /// The bubble of the screen just plugged in, on `output`, while it shows.
    pub fn plugged_layout(&self, output: &Output) -> Option<Bubble> {
        let plugged = self.projection.plugged.as_ref()?;
        if self.now().saturating_sub(plugged.at) >= ui::BUBBLE_STAYS
            || self.projection_main().as_ref() != Some(output)
        {
            return None;
        }
        let screen = self.space.output_geometry(output)?.to_f64();
        let (w, h) = (f64::from(ui::BUBBLE_WIDTH), f64::from(ui::BUBBLE_HEIGHT));
        let x = screen.loc.x + (screen.size.w - w) / 2.0;
        let y = screen.loc.y + f64::from(ui::BUBBLE_TOP);
        let rect = Rectangle::new((x, y).into(), (w, h).into());
        let (bw, bh) = (
            f64::from(ui::BUBBLE_BUTTON_WIDTH),
            f64::from(ui::BUBBLE_BUTTON_HEIGHT),
        );
        let inset = (h - bh) / 2.0;
        let button = Rectangle::new((x + w - inset - bw, y + inset).into(), (bw, bh).into());
        Some(Bubble { rect, button })
    }

    /// The panel on `output`, while it is open or closing: on the main screen only.
    pub fn projection_layout(&self, output: &Output) -> Option<Layout> {
        if self.projection.open.is_none() && self.projection.closing.is_none() {
            return None;
        }
        if self.projection_main().as_ref() != Some(output) {
            return None;
        }
        let screen = self.space.output_geometry(output)?.to_f64();
        let (tw, th, gap) = (
            f64::from(ui::CARD_WIDTH),
            f64::from(ui::CARD_HEIGHT),
            f64::from(ui::CARD_GAP),
        );
        let padding = f64::from(ui::PADDING);
        let inner = 4.0 * tw + 3.0 * gap;
        let width = inner + 2.0 * padding;
        let (title, option, between) = (
            f64::from(ui::TITLE_HEIGHT),
            f64::from(ui::OPTION_HEIGHT),
            f64::from(ui::GAP),
        );
        let height = 2.0 * padding + title + between + th + between + option;
        let x = screen.loc.x + (screen.size.w - width) / 2.0;
        let y = screen.loc.y + (screen.size.h - height) / 2.0;
        let panel = Rectangle::new((x, y).into(), (width, height).into());
        let title_rect = Rectangle::new((x + padding, y + padding).into(), (inner, title).into());
        let ty = y + padding + title + between;
        let tiles = std::array::from_fn(|i| {
            let tx = x + padding + i as f64 * (tw + gap);
            Rectangle::new((tx, ty).into(), (tw, th).into())
        });
        let option_rect = Rectangle::new(
            (x + padding, ty + th + between).into(),
            (inner, option).into(),
        );
        Some(Layout {
            panel,
            title: title_rect,
            tiles,
            option: option_rect,
        })
    }
}

/// How far the panel has appeared (or still shows while it closes) at `now`, and where the
/// highlight is between two cards. At once with reduced motion.
fn motion(open: &Open, closing: Option<Duration>, now: Duration) -> (f64, f64) {
    if sherlock_ui::motion::still() {
        return (if closing.is_some() { 0.0 } else { 1.0 }, 1.0);
    }
    let since = |at: Duration| now.saturating_sub(at).as_secs_f64();
    let appear = match closing {
        Some(at) => 1.0 - (since(at) / ui::CLOSE.as_secs_f64()).clamp(0.0, 1.0),
        None => 1.0 - ui::SPRING.solve(1.0, 0.0, since(open.opened_at)).0,
    };
    let t = (since(open.moved_at) / ui::SLIDE.as_secs_f64()).clamp(0.0, 1.0);
    let slide = 1.0 - (1.0 - t).powi(3);
    (appear.clamp(0.0, 1.2), slide)
}

/// A picture drawn again only when what it shows changes; `id` tells.
fn picture(
    state: &State,
    id: u64,
    draw: impl FnOnce() -> Option<tiny_skia::Pixmap>,
) -> Option<crate::picture::Picture> {
    let mut kept = state.projection.pictures.borrow_mut();
    if let Some((_, picture)) = kept.iter().find(|(k, _)| *k == id) {
        return Some(picture.clone());
    }
    let picture = crate::picture::Picture::of(draw()?, id);
    kept.push((id, picture.clone()));
    // The panel and the bubble, a few looks of each.
    if kept.len() > 8 {
        kept.remove(0);
    }
    Some(picture)
}

fn hash(what: impl std::hash::Hash) -> u64 {
    use std::hash::Hasher;
    let mut hasher = std::hash::DefaultHasher::new();
    what.hash(&mut hasher);
    hasher.finish()
}

/// A glass on `output`: its picture, the glass and its border, the blur behind, its shadow.
pub(crate) fn glass(
    items: &mut Vec<Item>,
    view: &View,
    (rect, radius, alpha): (RectF, f32, f32),
    (parts, picture): ([Part; 4], Option<crate::picture::Picture>),
    colors: &Colors,
) {
    let frame = view.rect(rect);
    let scale = view.scale as f32;
    let radius = radius * scale;
    if let Some(picture) = picture {
        items.push(Item::Picture {
            key: Key::of(None, parts[0]),
            rect: frame,
            picture,
            alpha,
        });
    }
    items.push(Item::Shape {
        key: Key::of(None, parts[1]),
        rect: frame,
        fill: colors.panel.premultiplied(),
        border: colors.border.premultiplied(),
        border_width: scale,
        radius,
        alpha,
    });
    items.push(Item::Blur {
        key: Key::of(None, parts[2]),
        rects: crate::render::rounded_rects(frame, radius),
        alpha,
    });
    items.push(Item::Shadow {
        key: Key::of(None, parts[3]),
        shadow: crate::render::Shadow::of(frame, view.scale),
        color: color::palette().shadow.premultiplied(),
        radius,
        alpha,
    });
}

/// The chooser, the bubble of a screen plugged in, and the black a change of the screens comes
/// back from, on `output`, in front of the desktop; whether something moves.
pub(crate) fn push_items(
    items: &mut Vec<Item>,
    state: &State,
    (output, view): (&Output, &View),
    now: Duration,
) -> bool {
    let colors = Colors::of(color::palette());
    let mut moving = false;
    // The screens changed, or this one was just plugged in: back from black.
    let black = |since: Duration, span: Duration| {
        let t = now.saturating_sub(since).as_secs_f64() / span.as_secs_f64();
        (t < 1.0).then_some((1.0 - t * t) as f32)
    };
    let fade = state
        .projection
        .transition
        .and_then(|at| black(at, ui::TRANSITION))
        .into_iter()
        .chain(
            state
                .projection
                .arrivals
                .iter()
                .filter(|(o, _)| o == output)
                .filter_map(|(_, at)| black(*at, ui::ARRIVAL)),
        )
        .fold(0.0f32, f32::max);
    if fade > 0.0 {
        moving = true;
        let dark = sherlock_ui::screen_off::BLACK.premultiplied();
        items.push(Item::Shape {
            key: Key::of(None, Part::Projection(9)),
            rect: view.frame,
            fill: dark,
            border: dark,
            border_width: 0.0,
            radius: 0.0,
            alpha: fade,
        });
    }
    // The panel, open or closing.
    let open = state
        .projection
        .open
        .map(|o| (o, None))
        .or(state.projection.closing.map(|(at, o)| (o, Some(at))));
    if let (Some((open, closing)), Some(layout)) = (open, state.projection_layout(output)) {
        // Once per screen and opening, in the log: where the panel shows, and how (lot Q-67).
        {
            let mut drawn = state.projection.drawn.borrow_mut();
            if !drawn.contains(&output.name()) {
                drawn.push(output.name());
                tracing::info!(
                    screen = output.name(),
                    scale = view.scale,
                    panel = ?view.rect(layout.panel),
                    frame = ?view.frame,
                    "projection chooser drawn"
                );
            }
        }
        let (appear, slide) = motion(&open, closing, now);
        let current = state
            .projection_now()
            .and_then(|p| Projection::ALL.iter().position(|q| *q == p));
        let look = crate::projection_draw::Look {
            scale: view.scale as f32,
            selected: open.selected,
            previous: open.previous,
            slide: slide as f32,
            hovered: open.hovered,
            current,
            do_not_disturb: open.do_not_disturb,
            labels: Projection::ALL.map(|p| label(p).to_owned()),
            title: text::TITLE.get().to_owned(),
            option: match open.do_not_disturb {
                true => text::DO_NOT_DISTURB_ON.get().to_owned(),
                false => text::DO_NOT_DISTURB_OFF.get().to_owned(),
            },
        };
        let id = hash(format!("{look:?}{colors:?}{:?}", layout.panel.size));
        let picture = picture(state, id, || {
            crate::projection_draw::panel(layout.panel, &layout.tiles, &colors, &look)
        });
        // It grows from its centre as it appears.
        let grow =
            f64::from(ui::APPEAR_SCALE) + (1.0 - f64::from(ui::APPEAR_SCALE)) * appear.min(1.0);
        let center = layout.panel.loc + layout.panel.size.downscale(2.0).to_point();
        let size = layout.panel.size.upscale(grow);
        let rect = Rectangle::new(center - size.downscale(2.0).to_point(), size);
        let alpha = appear.clamp(0.0, 1.0) as f32;
        let parts = [
            Part::Projection(0),
            Part::Projection(1),
            Part::Projection(2),
            Part::Projection(3),
        ];
        glass(
            items,
            view,
            (rect, ui::RADIUS, alpha),
            (parts, picture),
            &colors,
        );
        moving |= alpha < 1.0
            || slide < 1.0
            || closing.is_some_and(|at| now.saturating_sub(at) < ui::CLOSE);
    }
    // The bubble of a screen plugged in.
    if let (Some(plugged), Some(bubble)) = (&state.projection.plugged, state.plugged_layout(output))
    {
        let since = now.saturating_sub(plugged.at);
        let edge = |t: Duration| (t.as_secs_f64() / ui::CLOSE.as_secs_f64()).clamp(0.0, 1.0);
        let alpha = edge(since).min(edge(ui::BUBBLE_STAYS.saturating_sub(since))) as f32;
        let sentence = text::plugged(&plugged.name, label(plugged.choice));
        let change = text::CHANGE.get();
        let scale = view.scale as f32;
        let id = hash(format!(
            "{sentence}{change}{scale}{}{colors:?}",
            plugged.hovered
        ));
        let picture = picture(state, id, || {
            crate::projection_draw::bubble(
                bubble.rect,
                bubble.button,
                &colors,
                (scale, &sentence, change, plugged.hovered),
            )
        });
        let parts = [
            Part::Projection(4),
            Part::Projection(5),
            Part::Projection(6),
            Part::Projection(7),
        ];
        glass(
            items,
            view,
            (bubble.rect, ui::BUBBLE_RADIUS, alpha),
            (parts, picture),
            &colors,
        );
        moving = true;
    }
    moving
}

#[cfg(test)]
mod tests {
    /// Lot G-02: the main screen is a laptop's own, else the one at the origin, else the first.
    #[test]
    fn the_main_screen_is_the_internal_one_else_the_one_at_the_origin() {
        use super::main_index;
        // A desktop: HDMI first, DisplayPort moved to the origin in Control Room.
        assert_eq!(
            main_index(&[(false, Some((1920, 0))), (false, Some((0, 0)))]),
            Some(1)
        );
        // A laptop: its own screen, wherever it is.
        assert_eq!(
            main_index(&[(false, Some((0, 0))), (true, Some((2560, 0)))]),
            Some(1)
        );
        // Nothing at the origin yet (a screen off, the other still being placed): the first.
        assert_eq!(
            main_index(&[(false, None), (false, Some((1680, 0)))]),
            Some(0)
        );
        assert_eq!(main_index(&[]), None);
    }

    /// Lot G-04: the screen saved at the origin is plugged in first, the others in the card's
    /// order; with nothing saved, the card's order.
    #[test]
    fn the_main_screen_is_plugged_in_first() {
        use super::main_first;
        // The author's desktop: the Apple screen on HDMI-A-2 listed first, the Acer on DP-2
        // saved at the origin.
        assert_eq!(
            main_first(&[(false, Some((1920, 0))), (false, Some((0, 0)))]),
            vec![1, 0]
        );
        assert_eq!(
            main_first(&[(false, None), (false, None), (true, None)]),
            vec![2, 0, 1]
        );
        assert_eq!(main_first(&[(false, None), (false, None)]), vec![0, 1]);
        assert!(main_first(&[]).is_empty());
    }

    use super::*;

    /// Lot Q-322: the author's laptop (1920 × 1080) and the classroom's NEC projector (1024 ×
    /// 768, 4:3). The projector is the desktop at scale 1, sharp; the laptop's screen mirrors it,
    /// scaled up to its height, black bars on the sides. Before, the projector was put at 0.5
    /// and showed the laptop's 1920 × 1080 shrunk into 960 × 540.
    #[test]
    fn duplicated_on_a_projector_the_projector_is_the_desktop_at_scale_1() {
        let d = duplicate(((1920, 1080), 1.0), ((1024, 768), 1.0));
        assert!(d.second_shown);
        assert_eq!(d.desktop, (1024, 768));
        assert_eq!(d.second_at, (448, 156));
        assert!((d.fit - 1.406_25).abs() < 1e-9, "{}", d.fit);
        assert_eq!(d.frame, (240, 0, 1440, 1080));
    }

    /// Lot Q-322: a 2560 × 1600 laptop at 1.5 and a 1280 × 800 projector: the projector is the
    /// desktop, and the laptop's screen shows it at exactly 2, without bars.
    #[test]
    fn duplicated_on_a_projector_of_half_the_pixels_the_laptop_doubles_it() {
        let d = duplicate(((2560, 1600), 1.5), ((1280, 800), 1.0));
        assert!(d.second_shown);
        assert_eq!(d.desktop, (1280, 800));
        assert_eq!(d.fit, 2.0);
        assert_eq!(d.frame, (0, 0, 2560, 1600));
        assert_eq!(d.second_at, (214, 134));
    }

    /// Lot Q-322: a 1366 × 768 laptop and a 1920 × 1080 television: the laptop's screen is the
    /// desktop, and the television mirrors it, scaled up; its own scale stays 1.
    #[test]
    fn duplicated_on_a_larger_television_the_television_mirrors_the_laptop() {
        let d = duplicate(((1366, 768), 1.0), ((1920, 1080), 1.0));
        assert!(!d.second_shown);
        assert_eq!(d.desktop, (1366, 768));
        assert!(d.fit > 1.4 && d.fit < 1.41, "{}", d.fit);
        assert_eq!(d.frame, (0, 0, 1920, 1079));
        assert_eq!(d.second_at, (-277, -156));
        // The same size: the laptop's is the desktop, as before.
        assert!(!duplicate(((1920, 1080), 1.0), ((1920, 1080), 1.0)).second_shown);
    }

    /// Lot Q-322: a screen other than the laptop's never goes under 1: the 0.5 left by the
    /// « Dupliquer » of before gives way to its natural scale, from its size and pixels.
    #[test]
    fn a_screen_other_than_the_laptops_never_scales_under_1() {
        // The projector: its EDID gives no size.
        assert_eq!(natural_scale((1024, 768), (0, 0)), 1.0);
        // Even with a made-up small size, never under 1 nor below 1280 × 720 points.
        assert_eq!(natural_scale((1024, 768), (100, 75)), 1.0);
        // A 24-inch 1080p screen, a 27-inch 1440p one: 1; a 27-inch 4K one: 1.5.
        assert_eq!(natural_scale((1920, 1080), (531, 299)), 1.0);
        assert_eq!(natural_scale((2560, 1440), (597, 336)), 1.0);
        assert_eq!(natural_scale((3840, 2160), (597, 336)), 1.5);
        // A television of 1.4 m: 1.
        assert_eq!(natural_scale((3840, 2160), (1430, 800)), 1.0);
        assert_eq!(own_scale(false, 0.5, 1.0), 1.0);
        assert_eq!(own_scale(false, 0.5, 1.5), 1.5);
        assert_eq!(own_scale(false, 1.25, 1.0), 1.25);
        // The laptop's keeps what it has.
        assert_eq!(own_scale(true, 0.75, 1.0), 0.75);
    }

    #[test]
    fn the_panel_appears_and_the_highlight_slides() {
        let open = Open {
            selected: 1,
            previous: 0,
            opened_at: Duration::ZERO,
            moved_at: Duration::from_millis(100),
            do_not_disturb: true,
            hovered: None,
        };
        assert_eq!(motion(&open, None, Duration::ZERO).0, 0.0);
        assert!((motion(&open, None, Duration::from_secs(2)).0 - 1.0).abs() < 0.01);
        let (_, half) = motion(&open, None, Duration::from_millis(100) + ui::SLIDE / 2);
        assert!(half > 0.5 && half < 1.0, "{half}");
        let closing = Duration::from_secs(3);
        assert_eq!(motion(&open, Some(closing), closing + ui::CLOSE).0, 0.0);
        assert_eq!(label(Projection::Extend), text::EXTEND.get());
    }
}
