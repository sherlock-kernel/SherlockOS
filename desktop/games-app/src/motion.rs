//! The interface's movements (lot J-27): the focused cover growing, a screen coming in, the
//! background crossing from one game's picture to the next and sliding a little with the focus
//! (parallax), a shelf sliding to keep the focus in view, the placeholders breathing while the
//! library loads. All eased tweens of `sherlock_ui::games` durations, read at `now`, so that a
//! capture taken later than they last is still.
//!
//! When nothing may move (`sherlock_ui::motion::still`: « Réduire les animations », « Effets
//! visuels : Aucun »), each is at its end at once and no frame is asked for (lot UX-03).

use std::collections::HashMap;
use std::time::{Duration, Instant};

use sherlock_ui::games as look;
use sherlock_ui::motion::{self, Animation, Appear, Ease, Pose, SCALE_PRECISION};

/// A value going from `from` to `to` from `start`, over `length`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tween {
    from: f32,
    to: f32,
    start: Instant,
    length: Duration,
}

impl Tween {
    pub fn still(value: f32, now: Instant) -> Self {
        Self {
            from: value,
            to: value,
            start: now,
            length: Duration::ZERO,
        }
    }

    pub fn value(&self, now: Instant) -> f32 {
        let t = progress(self.start, self.length, now);
        self.from + (self.to - self.from) * Ease::OutCubic.apply(t)
    }

    /// Goes towards `to` from where it is now.
    pub fn retarget(&mut self, to: f32, now: Instant, length: Duration) {
        if (to - self.to).abs() < f32::EPSILON {
            return;
        }
        *self = Self {
            from: self.value(now),
            to,
            start: now,
            length,
        };
    }

    pub fn moving(&self, now: Instant) -> bool {
        now < self.start + self.length && !motion::still()
    }
}

/// How far `length` has run at `now`, from 0 to 1: all of it when nothing may move.
pub fn progress(start: Instant, length: Duration, now: Instant) -> f32 {
    if length.is_zero() || motion::still() {
        return 1.0;
    }
    (now.saturating_duration_since(start).as_secs_f32() / length.as_secs_f32()).clamp(0.0, 1.0)
}

/// Every movement of the interface.
#[derive(Debug, Clone)]
pub struct Motion {
    pub now: Instant,
    /// When the focus last moved: the focused cover grows from then.
    focus_at: Instant,
    /// When the screen last changed: it comes in from then.
    screen_at: Instant,
    /// The background's game, the one it leaves, since when.
    pub backdrop: Option<String>,
    pub previous: Option<String>,
    backdrop_at: Instant,
    parallax: Tween,
    /// Each shelf's slide, in pixels, by its row.
    slides: HashMap<usize, Tween>,
    /// Where the grid's scrollable really is, as it says (lot J-58): the wheel and the
    /// touchpad move it too, not only the slides.
    scrolled: f32,
    /// The wheel or the touchpad moved the grid since the focus last did: the next slide
    /// starts from where it is, not from where the last one ended.
    wheeled: bool,
    /// When the interface started: the placeholders breathe from then.
    started: Instant,
    /// When a panel last opened: it slides in from then (lot J-36).
    panel_at: Instant,
    /// When a sheet last opened, when the toast last spoke: each arrives from then, as every
    /// sheet and every toast of the desktop does (`motion::Appear`, lot UX-11). `None` when
    /// none did, or when nothing may move.
    sheet_at: Option<Instant>,
    toast_at: Option<Instant>,
}

impl Motion {
    pub fn new(now: Instant) -> Self {
        Self {
            now,
            focus_at: now,
            screen_at: now,
            backdrop: None,
            previous: None,
            backdrop_at: now,
            parallax: Tween::still(0.0, now),
            slides: HashMap::new(),
            scrolled: 0.0,
            wheeled: false,
            started: now,
            panel_at: now,
            sheet_at: None,
            toast_at: None,
        }
    }

    pub fn focus_moved(&mut self) {
        self.focus_at = self.now;
    }

    pub fn screen_changed(&mut self) {
        self.screen_at = self.now;
        self.slides.clear();
        self.wheeled = false;
    }

    /// The focused cover's scale: grows to `look::FOCUS_SCALE` on a spring (lot G-13), a little
    /// past it then back.
    pub fn focus_scale(&self) -> f32 {
        self.focus_grow()
            .value(self.now.saturating_duration_since(self.focus_at)) as f32
    }

    fn focus_grow(&self) -> Animation {
        Animation::new(
            look::FOCUS_SPRING,
            1.0,
            f64::from(look::FOCUS_SCALE),
            Duration::ZERO,
        )
    }

    /// Whether the focused cover still grows.
    fn focus_growing(&self) -> bool {
        !self.focus_grow().is_done(
            self.now.saturating_duration_since(self.focus_at),
            SCALE_PRECISION,
        )
    }

    pub fn panel_opened(&mut self) {
        self.panel_at = self.now;
    }

    /// A sheet opens over a game's page: it grows into place from now.
    pub fn sheet_opened(&mut self) {
        self.sheet_at = (!Appear::SHEET.entered(Duration::ZERO)).then_some(self.now);
    }

    /// How the sheet is drawn now: on its way in, or at rest.
    pub fn sheet_pose(&self) -> Pose {
        self.sheet_at.map_or(Pose::REST, |at| {
            Appear::SHEET.entering(self.now.saturating_duration_since(at))
        })
    }

    /// The toast says something new: it rises into place from now.
    pub fn toast_shown(&mut self) {
        self.toast_at = (!Appear::TOAST.entered(Duration::ZERO)).then_some(self.now);
    }

    /// How the toast is drawn now: on its way in, or at rest.
    pub fn toast_pose(&self) -> Pose {
        self.toast_at.map_or(Pose::REST, |at| {
            Appear::TOAST.entering(self.now.saturating_duration_since(at))
        })
    }

    /// Whether `appear` that started at `at` is still on its way in.
    fn arriving(&self, at: Option<Instant>, appear: Appear) -> bool {
        at.is_some_and(|at| !appear.entered(self.now.saturating_duration_since(at)))
    }

    /// How far the panel came in, from 0 to 1.
    pub fn panel_in(&self) -> f32 {
        Ease::OutCubic.apply(progress(self.panel_at, look::PANEL_ENTER, self.now))
    }

    /// How far the screen came in, from 0 to 1.
    pub fn entered(&self) -> f32 {
        Ease::OutCubic.apply(progress(self.screen_at, look::SCREEN_ENTER, self.now))
    }

    /// Shows `game`'s picture behind everything; the one before fades out.
    pub fn show_backdrop(&mut self, game: Option<String>) {
        if game != self.backdrop {
            self.previous = self.backdrop.take();
            self.backdrop = game;
            self.backdrop_at = self.now;
        }
    }

    /// The opacity of the background's picture, from 0 to 1, the previous one's being its
    /// complement.
    pub fn backdrop_shown(&self) -> f32 {
        Ease::OutCubic.apply(progress(self.backdrop_at, look::BACKDROP_FADE, self.now))
    }

    /// The background follows the focus' column a little.
    pub fn parallax_to(&mut self, column: usize) {
        let to = -(column.min(look::PARALLAX_COLUMNS) as f32) * look::PARALLAX_STEP;
        self.parallax.retarget(to, self.now, look::PARALLAX_MOVE);
    }

    pub fn parallax(&self) -> f32 {
        self.parallax.value(self.now)
    }

    /// Slides the shelf of `row` so that its first shown cover is `first`, of width `step`.
    pub fn slide_to(&mut self, row: usize, first: usize, step: f32) {
        let to = first as f32 * step;
        let now = self.now;
        if std::mem::take(&mut self.wheeled) {
            self.slides.insert(row, Tween::still(self.scrolled, now));
        }
        self.slides
            .entry(row)
            .or_insert_with(|| Tween::still(to, now))
            .retarget(to, now, look::SHELF_SLIDE);
    }

    /// The grid's scrollable is at `offset`, as it reported.
    pub fn scrolled(&mut self, offset: f32) {
        self.scrolled = offset;
    }

    /// The wheel or the touchpad scrolled (lot J-58): the content moves freely, the slide of
    /// `row` stops where it is so that the next frames do not take the grid back, and the
    /// focus stays where it is until a key or the stick moves it.
    pub fn wheel(&mut self, row: usize) {
        let now = self.now;
        if let Some(slide) = self.slides.get_mut(&row) {
            *slide = Tween::still(slide.value(now), now);
        }
        self.wheeled = true;
    }

    /// Whether the slide of `row` still moves.
    pub fn sliding(&self, row: usize) -> bool {
        self.slides.get(&row).is_some_and(|s| s.moving(self.now))
    }

    pub fn slide(&self, row: usize) -> f32 {
        self.slides.get(&row).map_or(0.0, |t| t.value(self.now))
    }

    /// The placeholders' opacity while the library loads, between two bounds; the lower one
    /// when nothing may move.
    pub fn breath(&self) -> f32 {
        if motion::still() {
            return look::SKELETON_ALPHA.0;
        }
        let period = look::SKELETON_PERIOD.as_secs_f32();
        let t = self
            .now
            .saturating_duration_since(self.started)
            .as_secs_f32()
            / period;
        let wave = 0.5 - 0.5 * (t * std::f32::consts::TAU).cos();
        look::SKELETON_ALPHA.0 + (look::SKELETON_ALPHA.1 - look::SKELETON_ALPHA.0) * wave
    }

    /// Whether something still moves: frames are asked for only then.
    pub fn moving(&self, loading: bool) -> bool {
        if motion::still() {
            return false;
        }
        loading
            || self.focus_growing()
            || self.now < self.screen_at + look::SCREEN_ENTER
            || self.now < self.panel_at + look::PANEL_ENTER
            || self.arriving(self.sheet_at, Appear::SHEET)
            || self.arriving(self.toast_at, Appear::TOAST)
            || self.now < self.backdrop_at + look::BACKDROP_FADE
            || self.parallax.moving(self.now)
            || self.slides.values().any(|s| s.moving(self.now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tweens_end_where_asked_and_turn_from_where_they_are() {
        let t0 = Instant::now();
        let mut tween = Tween::still(0.0, t0);
        tween.retarget(100.0, t0, Duration::from_millis(200));
        assert!(tween.moving(t0 + Duration::from_millis(100)));
        let middle = tween.value(t0 + Duration::from_millis(100));
        assert!(middle > 50.0 && middle < 100.0, "eased out: {middle}");
        assert_eq!(tween.value(t0 + Duration::from_secs(1)), 100.0);
        tween.retarget(
            0.0,
            t0 + Duration::from_millis(100),
            Duration::from_millis(200),
        );
        assert_eq!(tween.value(t0 + Duration::from_millis(100)), middle);
        assert_eq!(tween.value(t0 + Duration::from_secs(1)), 0.0);
    }

    /// Lot UX-03: when nothing may move, every movement is at its end at each instant and no
    /// frame is asked for, loading or not.
    #[test]
    fn when_nothing_may_move_everything_is_at_its_end() {
        motion::set_thread_still(Some(true));
        let t0 = Instant::now();
        let mut moves = Motion::new(t0);
        moves.focus_moved();
        moves.screen_changed();
        moves.show_backdrop(Some("steam:1".into()));
        moves.parallax_to(3);
        moves.slide_to(2, 0, 100.0);
        moves.slide_to(2, 4, 100.0);
        moves.panel_opened();
        for after in [0, 1, 16, 60, 200] {
            moves.now = t0 + Duration::from_millis(after);
            assert!(!moves.moving(false) && !moves.moving(true), "{after} ms");
            assert!((moves.focus_scale() - look::FOCUS_SCALE).abs() < 1e-6);
            assert_eq!(moves.entered(), 1.0);
            assert_eq!(moves.panel_in(), 1.0);
            assert_eq!(moves.backdrop_shown(), 1.0);
            assert_eq!(moves.parallax(), -3.0 * look::PARALLAX_STEP);
            assert_eq!(moves.slide(2), 400.0);
            assert!(!moves.sliding(2));
            assert_eq!(moves.breath(), look::SKELETON_ALPHA.0);
        }
        // The setting off again: the same state moves.
        motion::set_thread_still(Some(false));
        moves.now = t0 + Duration::from_millis(16);
        assert!(moves.moving(false) && moves.entered() < 1.0);
        motion::set_thread_still(None);
    }

    #[test]
    fn everything_settles() {
        let t0 = Instant::now();
        let mut motion = Motion::new(t0);
        motion.focus_moved();
        motion.screen_changed();
        motion.show_backdrop(Some("steam:1".into()));
        motion.parallax_to(3);
        motion.slide_to(2, 4, 100.0);
        motion.panel_opened();
        assert!(motion.moving(false));
        assert!(motion.focus_scale() < 1.01 && motion.entered() < 0.01);
        motion.now = t0 + Duration::from_millis(60);
        assert!(motion.focus_scale() > 1.0, "the cover grows at once");
        motion.now = t0;
        assert!(motion.panel_in() < 0.01);
        motion.now = t0 + Duration::from_secs(2);
        assert!(!motion.moving(false));
        assert!(
            motion.moving(true),
            "the placeholders breathe while loading"
        );
        assert!((motion.focus_scale() - look::FOCUS_SCALE).abs() < 1e-4);
        assert_eq!(motion.entered(), 1.0);
        assert_eq!(motion.panel_in(), 1.0);
        assert_eq!(motion.backdrop_shown(), 1.0);
        assert_eq!(motion.parallax(), -3.0 * look::PARALLAX_STEP);
        assert_eq!(
            motion.slide(2),
            400.0,
            "a new shelf starts where it is asked"
        );
        let b = motion.breath();
        assert!(b >= look::SKELETON_ALPHA.0 && b <= look::SKELETON_ALPHA.1);
    }

    /// Lot UX-11: a sheet grows into place and a toast rises into place, on the kit's
    /// `Appear`; each asks for frames until it is there, and neither does when nothing may
    /// move.
    #[test]
    fn a_sheet_and_a_toast_arrive_as_the_kit_says() {
        motion::set_thread_still(Some(false));
        let t0 = Instant::now();
        let mut moves = Motion::new(t0);
        // Long after the start: nothing else moves.
        moves.now = t0 + Duration::from_secs(10);
        assert!(!moves.moving(false));
        assert_eq!(moves.sheet_pose(), Pose::REST);
        assert_eq!(moves.toast_pose(), Pose::REST);

        let opened = moves.now;
        moves.sheet_opened();
        let first = moves.sheet_pose();
        assert_eq!((first.opacity, first.scale), (0.0, Appear::SHEET.scale));
        assert!(moves.moving(false), "frames come");
        moves.now = opened + Appear::SHEET.enter / 2;
        let half = moves.sheet_pose();
        assert!(half.opacity > 0.0 && half.opacity < 1.0, "{half:?}");
        assert!(half.scale > Appear::SHEET.scale && half.scale < 1.0);
        assert_eq!(moves.toast_pose(), Pose::REST, "the toast did not speak");
        moves.now = opened + Appear::SHEET.enter;
        assert_eq!(moves.sheet_pose(), Pose::REST);
        assert!(!moves.moving(false));

        let said = moves.now;
        moves.toast_shown();
        let first = moves.toast_pose();
        assert_eq!((first.opacity, first.offset), (0.0, Appear::TOAST.rise));
        assert!(moves.moving(false));
        moves.now = said + Appear::TOAST.enter / 2;
        let half = moves.toast_pose();
        assert!(half.offset > 0.0 && half.offset < Appear::TOAST.rise);
        moves.now = said + Appear::TOAST.enter;
        assert_eq!(moves.toast_pose(), Pose::REST);
        assert!(!moves.moving(false));

        // « Réduire les animations »: there at once, nothing kept, no frame.
        motion::set_thread_still(Some(true));
        moves.sheet_opened();
        moves.toast_shown();
        assert_eq!(moves.sheet_pose(), Pose::REST);
        assert_eq!(moves.toast_pose(), Pose::REST);
        assert!(!moves.moving(false));
        motion::set_thread_still(None);
    }
}
