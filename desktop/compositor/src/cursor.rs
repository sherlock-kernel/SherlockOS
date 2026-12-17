//! Cursor of the real session, drawn by the compositor in the frame (in nested mode, the host
//! window's cursor is used instead). Lot D-07, after the author's cursor boards
//! (`docs/design/cursors-dark.html`, `docs/design/cursors-light.html`).
//!
//! - **Theme**: the house theme, generated from `assets/cursors/` and installed by
//!   `just install-session`: `sherlockos`, or `sherlockos-light` while the desktop is light, followed
//!   live (lot D-05c). Without it, the user's theme: `XCURSOR_THEME`, else the system's
//!   `default`. A shape missing from the theme shows the arrow.
//! - **Size**: `XCURSOR_SIZE` (24 by default) times the screen's scale. The image of the nearest
//!   size above is shown pixel for pixel, never stretched: sharp at a fractional scale too.
//! - **Chosen** (lot PZ-09): `cursor-size` and `cursor-theme` of `pointer.conf`, which Control
//!   Room writes, take the place of `XCURSOR_SIZE` and of the house theme, followed live
//!   (`Cursors::follow`); a theme that is not installed, or has no arrow, gives the house one.
//! - **Motion**: the waiting cursors turn, a turn per second, each image shown at its time by a
//!   timer; a new shape fades in with a bounce; shaking the pointer makes it larger, until a
//!   second after the last shake. At rest, nothing asks for a frame.

use std::{
    cell::Cell,
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

use sherlock_ui::{
    color::Theme,
    cursor::{
        SHAKE_AMPLITUDE, SHAKE_HOLD, SHAKE_SCALE, SHAKE_TRANSITION, SHAKE_TURNS, SHAKE_WANDER,
        SHAKE_WINDOW, SHAPE_CHANGE, SHAPE_FROM_OPACITY, SHAPE_FROM_SCALE, bounce,
    },
};
use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            element::{
                Kind,
                memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
            },
            gles::GlesRenderer,
            utils::with_renderer_surface_state,
        },
    },
    input::pointer::CursorIcon,
    reexports::{
        calloop::{
            LoopHandle,
            timer::{TimeoutAction, Timer},
        },
        wayland_server::{
            Resource,
            protocol::{wl_buffer::WlBuffer, wl_shm::Format, wl_surface::WlSurface},
        },
    },
    utils::{Logical, Physical, Point, Rectangle, Size, Transform},
    wayland::shm::{BufferData, with_buffer_contents},
};

use crate::State;

/// Size of the cursor at scale 1, in pixels, when `XCURSOR_SIZE` does not set it.
const DEFAULT_SIZE: u32 = 24;

/// The session's cursor size: `XCURSOR_SIZE`, else `DEFAULT_SIZE`.
pub(crate) fn session_size() -> u32 {
    std::env::var("XCURSOR_SIZE")
        .ok()
        .and_then(|s| s.parse().ok())
        .filter(|s| (1..=256).contains(s))
        .unwrap_or(DEFAULT_SIZE)
}

/// What the cursor needs to go on moving.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// Nothing: it is still.
    Rest,
    /// A frame at the next vertical blank: a transition runs.
    Frame,
    /// A frame at this time of the compositor's clock.
    At(Duration),
}

impl Next {
    /// What both need: the sooner.
    fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::Frame, _) | (_, Self::Frame) => Self::Frame,
            (Self::At(a), Self::At(b)) => Self::At(a.min(b)),
            (Self::At(a), Self::Rest) | (Self::Rest, Self::At(a)) => Self::At(a),
            (Self::Rest, Self::Rest) => Self::Rest,
        }
    }
}

/// Where the cursor files are read.
enum Source {
    /// The `cursors` folder of the house theme.
    House(PathBuf),
    /// The user's theme, or the system's.
    System(xcursor::CursorTheme),
}

impl Source {
    /// The theme `named` in `pointer.conf` when it is installed and has its own arrow (lot
    /// PZ-09); else the house one of `theme`.
    fn chosen(theme: Theme, named: Option<&str>) -> Self {
        if let Some(name) = named {
            let theme = xcursor::CursorTheme::load(name);
            if theme.load_icon("default").is_some() {
                tracing::info!(theme = name, "cursor theme chosen");
                return Self::System(theme);
            }
            tracing::warn!(
                theme = name,
                "cursor theme chosen not installed, house theme"
            );
        }
        Self::load(theme)
    }

    /// The house theme of `theme`, if it is installed; else that of the dark desktop; else the
    /// user's theme.
    fn load(theme: Theme) -> Self {
        let first = house_theme(theme);
        let houses = std::iter::once(first)
            .chain((first != cursor_theme::THEME).then_some(cursor_theme::THEME));
        Self::from_house(houses.into_iter().find_map(|name| {
            // Depth 0: the theme itself has the arrow, not one it inherits from.
            let (arrow, depth) =
                xcursor::CursorTheme::load(name).load_icon_with_depth("default")?;
            (depth == 0).then(|| arrow.parent().map(Path::to_path_buf))?
        }))
    }

    fn from_house(house: Option<PathBuf>) -> Self {
        match house {
            Some(dir) => {
                tracing::info!(theme = ?dir, "cursor theme");
                Self::House(dir)
            }
            None => {
                let name = std::env::var("XCURSOR_THEME").unwrap_or_else(|_| "default".into());
                tracing::info!(
                    theme = name,
                    "house cursor theme missing, user cursor theme"
                );
                Self::System(xcursor::CursorTheme::load(&name))
            }
        }
    }

    /// The file of `shape`, by its CSS name or one of its legacy names.
    fn find(&self, shape: Shape) -> Option<PathBuf> {
        let names: Vec<&str> = match shape {
            Shape::Icon(icon) => std::iter::once(icon.name())
                .chain(icon.alt_names().iter().copied())
                .collect(),
            Shape::Sherlock => vec![SHERLOCK],
        };
        let mut names = names.into_iter();
        match self {
            Self::House(dir) => names.map(|n| dir.join(n)).find(|p| p.is_file()),
            Self::System(theme) => names.find_map(|n| theme.load_icon(n)),
        }
    }
}

/// The largest cursor image whose pixels are read to tell whether it shows anything: past
/// it, it is taken as shown.
const MAX_BLANK_CHECK: i32 = 256;

/// The image a client gives with `wl_pointer.set_cursor` shows nothing: no buffer, or one whose
/// every pixel is transparent. That is how a client hides the pointer without a null surface:
/// Firefox (GTK 3) over a playing video, attaching no buffer to its cursor surface, and
/// XWayland for an X11 program's invisible cursor (a transparent image), where the compositor
/// drew the arrow instead (lot Q-276). A buffer it cannot read (dmabuf) is taken as shown.
pub fn shows_nothing(surface: &WlSurface) -> bool {
    if !surface.is_alive() {
        return false;
    }
    let buffer = with_renderer_surface_state(surface, |s| s.buffer().map(|b| WlBuffer::clone(b)));
    let Some(Some(buffer)) = buffer else {
        return true;
    };
    with_buffer_contents(&buffer, |ptr, len, data| {
        // SAFETY: smithay maps the pool of `len` bytes at `ptr` for the duration of this
        // closure, and catches a client that shrinks it under us (SIGBUS). The client may
        // write into it meanwhile: the worst is a wrong answer for one frame.
        let pool = unsafe { std::slice::from_raw_parts(ptr, len) };
        transparent(pool, &data)
    })
    .unwrap_or(false)
}

/// Every pixel of the image `data` describes in `pool` is transparent. Only formats with an
/// alpha byte last (in memory) can be; an image too large or out of its pool is not.
fn transparent(pool: &[u8], data: &BufferData) -> bool {
    if !matches!(data.format, Format::Argb8888 | Format::Abgr8888) {
        return false;
    }
    let (width, height) = (data.width, data.height);
    if !(0..=MAX_BLANK_CHECK).contains(&width) || !(0..=MAX_BLANK_CHECK).contains(&height) {
        return false;
    }
    let (Ok(width), Ok(height), Ok(stride), Ok(offset)) = (
        usize::try_from(width),
        usize::try_from(height),
        usize::try_from(data.stride),
        usize::try_from(data.offset),
    ) else {
        return false;
    };
    (0..height).all(|row| {
        let start = offset + row * stride;
        pool.get(start..start + width * 4)
            .is_some_and(|line| line.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 0))
    })
}

/// A shape the compositor shows: a CSS name of `wp_cursor_shape_v1`, or the Sherlock cursor,
/// which no client names (Super + click, lot C-01).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Shape {
    Icon(CursorIcon),
    Sherlock,
}

/// The file of the Sherlock cursor in the house themes (`cursor_theme::SHAPES`).
const SHERLOCK: &str = "sherlock";

/// The house theme of the desktop's `theme`. At startup, it is the one the session names in
/// `XCURSOR_THEME` for every program (`sherlockos-session`), read from the same appearance
/// file; after a change of theme, the compositor follows it and XWayland keeps the first one
/// (see "Cursors" in `docs/cursor.md`).
pub(crate) fn house_theme(theme: Theme) -> &'static str {
    match theme {
        Theme::Light => cursor_theme::LIGHT_THEME,
        Theme::Dark => cursor_theme::THEME,
    }
}

/// One image of a cursor file.
struct Frame {
    buffer: MemoryRenderBuffer,
    hotspot: Point<f64, Physical>,
    size: Size<i32, Physical>,
    delay: Duration,
}

/// The images of a cursor at one size: one, or a turn of them.
struct Image {
    nominal: u32,
    frames: Vec<Frame>,
    turn: Duration,
}

impl Image {
    /// The image shown at `now`, and when the next one is due.
    fn frame(&self, now: Duration) -> Option<(&Frame, Next)> {
        let first = self.frames.first()?;
        if self.turn.is_zero() {
            return Some((first, Next::Rest));
        }
        let mut t = Duration::from_nanos((now.as_nanos() % self.turn.as_nanos()) as u64);
        for frame in &self.frames {
            if t < frame.delay {
                return Some((frame, Next::At(now + (frame.delay - t))));
            }
            t -= frame.delay;
        }
        Some((first, Next::Rest))
    }
}

/// The nominal size to show for `target` pixels: the smallest at least as large, else the
/// largest.
fn pick_size(sizes: impl Iterator<Item = u32> + Clone, target: u32) -> Option<u32> {
    sizes.clone().filter(|&s| s >= target).min().or(sizes.max())
}

/// The largest cursor file read: a theme's biggest, every size of an animated cursor, holds a
/// few megabytes.
const MAX_CURSOR_FILE: u64 = 16 * 1024 * 1024;

/// The bytes of the cursor file at `path`: only a regular file of `MAX_CURSOR_FILE` at most. A
/// link to `/dev/zero` in a cursor theme would otherwise take all the compositor's memory.
fn read_bounded(path: &Path) -> Option<Vec<u8>> {
    use std::io::Read;
    if !std::fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(MAX_CURSOR_FILE + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= MAX_CURSOR_FILE).then_some(bytes)
}

/// Reads the images of the file at `path` at the size nearest above `target`.
fn read(path: &Path, target: u32) -> Option<Image> {
    let bytes = read_bounded(path)?;
    let images = xcursor::parser::parse_xcursor(&bytes)?;
    let nominal = pick_size(images.iter().map(|i| i.size), target)?;
    let frames: Vec<Frame> = images
        .iter()
        .filter(|i| i.size == nominal)
        .map(|i| Frame {
            // Xcursor pixels are premultiplied ARGB words in the machine's order, as `Argb8888`.
            buffer: MemoryRenderBuffer::from_slice(
                &i.pixels_rgba,
                Fourcc::Argb8888,
                (i.width as i32, i.height as i32),
                1,
                Transform::Normal,
                None,
            ),
            hotspot: (f64::from(i.xhot), f64::from(i.yhot)).into(),
            size: (i.width as i32, i.height as i32).into(),
            delay: Duration::from_millis(u64::from(i.delay)),
        })
        .collect();
    // One image is still, whatever its delay says.
    let turn = match frames.len() {
        0 | 1 => Duration::ZERO,
        _ => frames.iter().map(|f| f.delay).sum(),
    };
    (!frames.is_empty()).then_some(Image {
        nominal,
        frames,
        turn,
    })
}

/// The turns of the pointer along one axis. A turn counts once the pointer has come back
/// `SHAKE_AMPLITUDE` from the farthest point of its run: a jitter, however fast, never turns, and
/// each run between two turns is at least that long. The count does not depend on how often
/// the pointer is sampled (a mouse at 1000 Hz, a frame at 60 Hz).
#[derive(Default)]
struct Axis {
    /// The direction of the run, -1 or 1, once it is long enough; 0 before.
    direction: f64,
    /// Where the run started (before a direction), else its farthest point and when.
    extreme: Option<(f64, Duration)>,
    /// When the turns of the window were made: the time of their farthest point.
    turns: VecDeque<Duration>,
}

impl Axis {
    /// The pointer is at `v` at `now`: whether it just turned.
    fn feed(&mut self, v: f64, now: Duration) -> bool {
        let Some((far, at)) = self.extreme else {
            self.extreme = Some((v, now));
            return false;
        };
        let d = v - far;
        if self.direction == 0.0 {
            if d.abs() >= SHAKE_AMPLITUDE {
                self.direction = d.signum();
                self.extreme = Some((v, now));
            }
            return false;
        }
        if d * self.direction > 0.0 {
            self.extreme = Some((v, now));
            return false;
        }
        if -d * self.direction < SHAKE_AMPLITUDE {
            return false;
        }
        self.turns.push_back(at);
        self.direction = -self.direction;
        self.extreme = Some((v, now));
        true
    }

    /// The turns made within the window before `now`.
    fn recent(&mut self, now: Duration) -> usize {
        while self
            .turns
            .front()
            .is_some_and(|&t| now.saturating_sub(t) > SHAKE_WINDOW)
        {
            self.turns.pop_front();
        }
        self.turns.len()
    }
}

/// Shake to find: the turns of the pointer, its path, and the growth they started.
#[derive(Default)]
struct Shake {
    x: Axis,
    y: Axis,
    /// The places of the pointer within the window, and when.
    trace: VecDeque<(Duration, Point<f64, Logical>)>,
    /// When the growth started, while the cursor is larger.
    grown: Option<Duration>,
    /// The last turn of a shake: the growth holds until `SHAKE_HOLD` after it.
    last: Duration,
}

impl Shake {
    /// The pointer is at `at` (logical pixels, the whole desktop's) at `now`; `held`: a button
    /// is held (a drag, a slider), which is never a shake.
    fn feed(&mut self, at: Point<f64, Logical>, held: bool, now: Duration) {
        if held {
            (self.x, self.y) = (Axis::default(), Axis::default());
            self.trace.clear();
            return;
        }
        if self.trace.back().is_some_and(|&(_, last)| last == at) {
            return;
        }
        while self
            .trace
            .front()
            .is_some_and(|&(t, _)| now.saturating_sub(t) > SHAKE_WINDOW)
        {
            self.trace.pop_front();
        }
        self.trace.push_back((now, at));
        let turned = self.x.feed(at.x, now) | self.y.feed(at.y, now);
        if !turned {
            return;
        }
        // Grown already: each turn of the shake that goes on keeps it so, until it shrinks.
        if self.grown.is_some() {
            if now < self.last + SHAKE_HOLD {
                self.last = now;
            }
            return;
        }
        let turns = self.x.recent(now).max(self.y.recent(now));
        if turns >= SHAKE_TURNS && self.wanders() {
            self.x.turns.clear();
            self.y.turns.clear();
            self.grown = Some(now);
            self.last = now;
        }
    }

    /// The path of the window is `SHAKE_WANDER` times as long as the distance it covers: the
    /// pointer went back and forth, not somewhere.
    fn wanders(&self) -> bool {
        let (Some(&(_, first)), Some(&(_, last))) = (self.trace.front(), self.trace.back()) else {
            return false;
        };
        let length = |a: Point<f64, Logical>, b: Point<f64, Logical>| (b.x - a.x).hypot(b.y - a.y);
        let path: f64 = self
            .trace
            .iter()
            .zip(self.trace.iter().skip(1))
            .map(|(a, b)| length(a.1, b.1))
            .sum();
        path >= SHAKE_WANDER * length(first, last)
    }

    /// How much larger the cursor is at `now`, and what it needs next.
    fn factor(&mut self, now: Duration) -> (f32, Next) {
        let Some(grown) = self.grown else {
            return (1.0, Next::Rest);
        };
        let progress = |since: Duration| {
            now.saturating_sub(since).as_secs_f32() / SHAKE_TRANSITION.as_secs_f32()
        };
        let shrink = (self.last + SHAKE_HOLD).max(grown + SHAKE_TRANSITION);
        if now < shrink {
            return match progress(grown) {
                p if p < 1.0 => (1.0 + (SHAKE_SCALE - 1.0) * bounce(p), Next::Frame),
                _ => (SHAKE_SCALE, Next::At(shrink)),
            };
        }
        match progress(shrink) {
            p if p < 1.0 => (SHAKE_SCALE + (1.0 - SHAKE_SCALE) * bounce(p), Next::Frame),
            _ => {
                self.grown = None;
                (1.0, Next::Rest)
            }
        }
    }
}

/// How the cursor is drawn at a time.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Look {
    /// The growth of a shake.
    shake: f32,
    /// The scale of a new shape, while it fades in.
    change: f32,
    alpha: f32,
    next: Next,
}

/// The theme, the images already read, and the state of the cursor's motion.
pub struct Cursors {
    /// The desktop's theme, whose house cursors `source` reads.
    theme: Theme,
    source: Source,
    size: u32,
    /// The session's size, `XCURSOR_SIZE`: the size when `pointer.conf` names none.
    session_size: u32,
    /// The theme `pointer.conf` names, `None` for the house one (lot PZ-09).
    named: Option<String>,
    images: HashMap<(Shape, u32), Option<Rc<Image>>>,
    /// The shape shown, since when.
    shown: Option<(Shape, Duration)>,
    shake: Shake,
    /// The time the wake-up timer is set for, if one is.
    wake: Rc<Cell<Option<Duration>>>,
}

impl Cursors {
    /// The cursors of the desktop's `theme`.
    pub fn load(theme: Theme) -> Self {
        let size = session_size();
        tracing::info!(size, "cursor size");
        Self::new(theme, Source::load(theme), size)
    }

    fn new(theme: Theme, source: Source, size: u32) -> Self {
        Self {
            theme,
            source,
            size,
            session_size: size,
            named: None,
            images: HashMap::new(),
            shown: None,
            shake: Shake::default(),
            wake: Rc::default(),
        }
    }

    /// Follows the desktop's `theme` and the pointer's `size` and theme `named` in
    /// `pointer.conf` (lot PZ-09; `None`: the session's size, the house theme): on a change,
    /// the cursors read again from their files. The shape shown and a shake go on.
    pub fn follow(&mut self, theme: Theme, (size, named): (Option<u32>, Option<&str>)) {
        let size = size.unwrap_or(self.session_size);
        if size != self.size {
            tracing::info!(size, "cursor size");
            self.size = size;
        }
        let named_changed = named != self.named.as_deref();
        // Another desktop theme only changes the house cursors.
        if named_changed || (theme != self.theme && named.is_none()) {
            self.named = named.map(str::to_owned);
            self.source = Source::chosen(theme, named);
            self.images.clear();
        }
        self.theme = theme;
    }

    /// The images of `icon` for `target` pixels, the arrow's if the theme has none.
    fn image(&mut self, icon: Shape, target: u32) -> Option<Rc<Image>> {
        let source = &self.source;
        self.images
            .entry((icon, target))
            .or_insert_with(|| {
                let image = [icon, Shape::Icon(CursorIcon::Default)]
                    .into_iter()
                    .find_map(|i| read(&source.find(i)?, target));
                if image.is_none() {
                    tracing::warn!(?icon, "no cursor image in the theme");
                }
                image.map(Rc::new)
            })
            .clone()
    }

    /// The pointer is at `at` on the desktop (logical pixels) at `now`, a button `held` or not:
    /// for shake to find. Once per frame of a screen, before its `element`; a capture of the
    /// screen or of a window, whose pixels are another frame, does not call it (lot Q-276).
    pub fn track(&mut self, at: Point<f64, Logical>, held: bool, now: Duration) {
        self.shake.feed(at, held, now);
    }

    /// The motion at `now` of `icon`.
    fn look(&mut self, icon: Shape, now: Duration) -> Look {
        if self.shown.is_none_or(|(shown, _)| shown != icon) {
            self.shown = Some((icon, now));
        }
        let (shake, next) = self.shake.factor(now);
        let since = self
            .shown
            .map_or(SHAPE_CHANGE, |(_, t)| now.saturating_sub(t));
        let p = since.as_secs_f32() / SHAPE_CHANGE.as_secs_f32();
        if p >= 1.0 {
            return Look {
                shake,
                change: 1.0,
                alpha: 1.0,
                next,
            };
        }
        let e = bounce(p);
        Look {
            shake,
            change: SHAPE_FROM_SCALE + (1.0 - SHAPE_FROM_SCALE) * e,
            alpha: (SHAPE_FROM_OPACITY + (1.0 - SHAPE_FROM_OPACITY) * e).min(1.0),
            next: next.and(Next::Frame),
        }
    }

    /// The cursor `icon` with its tip at `at`, in frame pixels, on a screen at `scale`, at
    /// `now`, `press` times its size (it sinks at a click shown, lot C-01); and what it needs
    /// next. `None` if the theme has no image for it, not even the arrow.
    pub fn element(
        &mut self,
        renderer: &mut GlesRenderer,
        icon: Shape,
        at: Point<f64, Physical>,
        (scale, press): (f64, f32),
        now: Duration,
    ) -> Option<(MemoryRenderBufferRenderElement<GlesRenderer>, Next)> {
        let look = self.look(icon, now);
        let base = (f64::from(self.size) * scale).round().max(1.0) as u32;
        // While shaken, the image of the largest size, scaled down: sharp at its peak.
        let grown = self.shake.grown.is_some();
        let target = match grown {
            true => (base as f32 * SHAKE_SCALE).round() as u32,
            false => base,
        };
        let image = self.image(icon, target)?;
        let (frame, next) = image.frame(now)?;
        let ratio = match grown {
            true => f64::from(base) * f64::from(look.shake) / f64::from(image.nominal),
            false => 1.0,
        } * f64::from(look.change)
            * f64::from(press);
        let size = frame.size.to_f64().upscale(ratio).to_i32_round();
        let element = MemoryRenderBufferRenderElement::from_buffer(
            renderer,
            at - frame.hotspot.upscale(ratio),
            &frame.buffer,
            (look.alpha < 1.0).then_some(look.alpha),
            Some(Rectangle::from_size(frame.size.to_f64().to_logical(1.0))),
            Some(size.to_logical(1)),
            Kind::Cursor,
        );
        let element = element
            .inspect_err(|err| tracing::warn!("cursor image: {err}"))
            .ok()?;
        Some((element, look.next.and(next)))
    }

    /// A frame at `at` (the compositor's clock, now being `now`), for a still cursor that will
    /// move then: one timer at a time, the soonest.
    pub fn wake_at(&self, handle: &LoopHandle<'static, State>, at: Duration, now: Duration) {
        if self.wake.get().is_some_and(|set| set <= at) {
            return;
        }
        self.wake.set(Some(at));
        let wake = self.wake.clone();
        let timer = Timer::from_duration(at.saturating_sub(now));
        let inserted = handle.insert_source(timer, move |_, _, state| {
            if wake.get() == Some(at) {
                wake.set(None);
            }
            state.queue_redraw();
            TimeoutAction::Drop
        });
        if let Err(err) = inserted {
            self.wake.set(None);
            tracing::warn!("cursor timer: {}", err.error);
        }
    }
}

#[cfg(test)]
mod tests {
    use cursor_theme::xcursor::{Image as XImage, encode};

    use super::*;

    const MS: Duration = Duration::from_millis(1);

    /// A house theme in a fresh folder: every shape with an image per size of `sizes`,
    /// `frames` images each, 40 ms apart, and every alias as a link.
    fn theme(test: &str, sizes: &[u32], frames: u32) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cursor-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for shape in cursor_theme::SHAPES {
            let images: Vec<XImage> = sizes
                .iter()
                .flat_map(|&size| {
                    (0..frames).map(move |f| XImage {
                        size,
                        width: size,
                        height: size,
                        hotspot: (size / 4, f),
                        delay: 40,
                        pixels: vec![0xFF00_0000; (size * size) as usize],
                    })
                })
                .collect();
            std::fs::write(dir.join(shape.name), encode(&images)).unwrap();
            for alias in shape.aliases {
                std::os::unix::fs::symlink(shape.name, dir.join(alias)).unwrap();
            }
        }
        dir
    }

    const ICONS: [CursorIcon; 36] = [
        CursorIcon::Default,
        CursorIcon::ContextMenu,
        CursorIcon::Help,
        CursorIcon::Pointer,
        CursorIcon::Progress,
        CursorIcon::Wait,
        CursorIcon::Cell,
        CursorIcon::Crosshair,
        CursorIcon::Text,
        CursorIcon::VerticalText,
        CursorIcon::Alias,
        CursorIcon::Copy,
        CursorIcon::Move,
        CursorIcon::NoDrop,
        CursorIcon::NotAllowed,
        CursorIcon::Grab,
        CursorIcon::Grabbing,
        CursorIcon::EResize,
        CursorIcon::NResize,
        CursorIcon::NeResize,
        CursorIcon::NwResize,
        CursorIcon::SResize,
        CursorIcon::SeResize,
        CursorIcon::SwResize,
        CursorIcon::WResize,
        CursorIcon::EwResize,
        CursorIcon::NsResize,
        CursorIcon::NeswResize,
        CursorIcon::NwseResize,
        CursorIcon::ColResize,
        CursorIcon::RowResize,
        CursorIcon::AllScroll,
        CursorIcon::ZoomIn,
        CursorIcon::ZoomOut,
        CursorIcon::DndAsk,
        CursorIcon::AllResize,
    ];

    #[test]
    fn every_shape_a_client_names_finds_its_own_drawing() {
        let dir = theme("names", &[24], 1);
        let source = Source::House(dir.clone());
        for icon in ICONS {
            let path = source
                .find(Shape::Icon(icon))
                .unwrap_or_else(|| panic!("{icon:?}"));
            // The file reached through the link is the shape that lists this CSS name.
            let shape = cursor_theme::shape(icon.name()).unwrap_or_else(|| panic!("{icon:?}"));
            assert_eq!(
                path.canonicalize().unwrap(),
                dir.join(shape.name).canonicalize().unwrap(),
                "{icon:?}"
            );
        }
    }

    /// The shapes the components of the shell ask for (lot UI-01), and the Sherlock cursor of
    /// Super + click, show their drawings: the hand that points, the open and the closed hand
    /// (lot UI-07), the I-beam,
    /// the forbidden sign.
    #[test]
    fn the_shapes_of_the_shell_find_their_drawings() {
        let dir = theme("shell", &[24], 1);
        let source = Source::House(dir.clone());
        let drawing = |shape: Shape| {
            let path = source.find(shape).unwrap_or_else(|| panic!("{shape:?}"));
            let path = path.canonicalize().unwrap();
            path.file_name().unwrap().to_string_lossy().into_owned()
        };
        assert_eq!(drawing(Shape::Icon(CursorIcon::Pointer)), "pointer");
        assert_eq!(
            drawing(Shape::Icon(CursorIcon::Grab)),
            "grab",
            "the open hand (UI-07)"
        );
        assert_eq!(drawing(Shape::Icon(CursorIcon::Grabbing)), "grabbing");
        assert_eq!(drawing(Shape::Icon(CursorIcon::Text)), "text");
        assert_eq!(drawing(Shape::Icon(CursorIcon::NotAllowed)), "not-allowed");
        assert_eq!(drawing(Shape::Icon(CursorIcon::Move)), "move");
        assert_eq!(drawing(Shape::Icon(CursorIcon::NwseResize)), "nwse-resize");
        assert_eq!(drawing(Shape::Sherlock), "sherlock");
    }

    #[test]
    fn the_nearest_size_above_is_shown() {
        let sizes = [24, 32, 48, 64, 96].into_iter();
        assert_eq!(pick_size(sizes.clone(), 24), Some(24));
        // Scale 1.25: 30 pixels, the image of 32, not a blurred 24.
        assert_eq!(pick_size(sizes.clone(), 30), Some(32));
        assert_eq!(pick_size(sizes.clone(), 36), Some(48));
        assert_eq!(pick_size(sizes.clone(), 200), Some(96));
        assert_eq!(pick_size(std::iter::empty(), 24), None);

        let dir = theme("sizes", &[24, 32, 48], 1);
        let mut cursors = Cursors::new(Theme::Dark, Source::House(dir), 24);
        let image = cursors.image(Shape::Icon(CursorIcon::Text), 30).unwrap();
        assert_eq!(image.nominal, 32);
        assert_eq!(image.frames[0].hotspot, (8.0, 0.0).into());
        assert_eq!(image.frames[0].size, (32, 32).into());
    }

    #[test]
    fn a_missing_theme_or_shape_falls_back() {
        // No house theme: the user's theme takes over.
        assert!(matches!(Source::from_house(None), Source::System(_)));
        // The text cursor is missing from the house theme: the arrow.
        let dir = theme("fallback", &[24], 1);
        std::fs::remove_file(dir.join("text")).unwrap();
        let mut cursors = Cursors::new(Theme::Dark, Source::House(dir), 24);
        assert!(cursors.image(Shape::Icon(CursorIcon::Text), 24).is_some());
        // Nothing at all: no cursor, rather than a wrong one.
        let empty = std::env::temp_dir().join(format!("cursor-empty-{}", std::process::id()));
        let mut none = Cursors::new(Theme::Dark, Source::House(empty), 24);
        assert!(none.image(Shape::Icon(CursorIcon::Default), 24).is_none());
    }

    #[test]
    fn the_waiting_cursor_turns_at_the_pace_of_its_images() {
        let dir = theme("turn", &[24], 3);
        let mut cursors = Cursors::new(Theme::Dark, Source::House(dir), 24);
        let image = cursors.image(Shape::Icon(CursorIcon::Wait), 24).unwrap();
        assert_eq!(image.turn, 120 * MS);
        let (frame, next) = image.frame(50 * MS).unwrap();
        assert_eq!(frame.hotspot.y, 1.0);
        assert_eq!(next, Next::At(80 * MS));
        // A turn later, the same image.
        assert_eq!(image.frame(170 * MS).unwrap().0.hotspot.y, 1.0);
        // A still cursor needs nothing.
        let still = theme("still", &[24], 1);
        let mut cursors = Cursors::new(Theme::Dark, Source::House(still), 24);
        let image = cursors.image(Shape::Icon(CursorIcon::Default), 24).unwrap();
        assert_eq!(image.frame(50 * MS).unwrap().1, Next::Rest);
    }

    #[test]
    fn a_new_shape_fades_in_then_rests() {
        let mut cursors = Cursors::new(Theme::Dark, Source::House(PathBuf::new()), 24);
        let first = cursors.look(Shape::Icon(CursorIcon::Default), Duration::ZERO);
        assert!((first.change - SHAPE_FROM_SCALE).abs() < 1e-3);
        assert!((first.alpha - SHAPE_FROM_OPACITY).abs() < 1e-3);
        assert_eq!(first.next, Next::Frame);
        let rest = cursors.look(Shape::Icon(CursorIcon::Default), SHAPE_CHANGE);
        assert_eq!((rest.change, rest.alpha, rest.next), (1.0, 1.0, Next::Rest));
        // Another shape: another fade.
        let pointer = cursors.look(Shape::Icon(CursorIcon::Pointer), SHAPE_CHANGE + 10 * MS);
        assert_eq!(pointer.next, Next::Frame);
    }

    /// A jitter between -1 and 1, the same at each run.
    fn noise(i: u32) -> f64 {
        f64::from(i.wrapping_mul(2_654_435_761) % 2001) / 1000.0 - 1.0
    }

    /// Feeds `shake` the places of `path` (logical pixels, by the time in seconds since
    /// `start`) every `period`, for `length`: when it grew, if it did.
    fn trace(
        shake: &mut Shake,
        start: Duration,
        (period, length): (Duration, Duration),
        held: bool,
        path: impl Fn(f64, u32) -> (f64, f64),
    ) -> Option<Duration> {
        let samples = (length.as_secs_f64() / period.as_secs_f64()).round() as u32;
        for i in 0..=samples {
            let t = period * i;
            let (x, y) = path(t.as_secs_f64(), i);
            shake.feed((x, y).into(), held, start + t);
        }
        shake.grown
    }

    const MOUSE_1000_HZ: Duration = Duration::from_millis(1);
    const FRAME_60_HZ: Duration = Duration::from_micros(16_667);

    /// A deliberate shake: 300 pixels wide, four times back and forth a second.
    fn shake_path(t: f64, _: u32) -> (f64, f64) {
        (
            500.0 + 150.0 * (t * 4.0 * std::f64::consts::TAU).sin(),
            300.0,
        )
    }

    #[test]
    fn a_deliberate_shake_grows_the_cursor() {
        let half = Duration::from_millis(500);
        // From a mouse at 1000 Hz, whose moves are a pixel or two each.
        let mut shake = Shake::default();
        let grown = trace(
            &mut shake,
            Duration::ZERO,
            (MOUSE_1000_HZ, half),
            false,
            shake_path,
        );
        assert!(grown.is_some_and(|t| t < half), "{grown:?}");
        // Sampled at each frame of a 60 Hz screen, with some jitter.
        let mut shake = Shake::default();
        let grown = trace(
            &mut shake,
            Duration::ZERO,
            (FRAME_60_HZ, half),
            false,
            |t, i| {
                let (x, y) = shake_path(t, i);
                (x + 4.0 * noise(i), y + 4.0 * noise(i + 7))
            },
        );
        assert!(grown.is_some_and(|t| t < half), "{grown:?}");
        // On the diagonal, smaller, while drifting down the screen.
        let mut shake = Shake::default();
        let grown = trace(
            &mut shake,
            Duration::ZERO,
            (MOUSE_1000_HZ, half),
            false,
            |t, i| {
                let (x, _) = shake_path(t, i);
                let swing = (x - 500.0) * 0.6;
                (500.0 + swing, 300.0 + swing + 150.0 * t)
            },
        );
        assert!(grown.is_some_and(|t| t < half), "{grown:?}");
    }

    #[test]
    fn one_quick_back_and_forth_is_no_shake() {
        // 200 pixels to the right in 150 ms and back, with a jitter and a small overshoot at
        // the end: one turn, whatever the rate.
        let path = |t: f64, i: u32| {
            let x = match t {
                t if t < 0.15 => 200.0 * t / 0.15,
                t if t < 0.30 => 200.0 * (0.30 - t) / 0.15,
                t if t < 0.34 => -25.0 * ((t - 0.30) / 0.04),
                _ => -25.0,
            };
            (x + 5.0 * noise(i), 300.0 + 5.0 * noise(i + 3))
        };
        for period in [MOUSE_1000_HZ, FRAME_60_HZ] {
            let mut shake = Shake::default();
            let span = (period, Duration::from_millis(600));
            assert_eq!(trace(&mut shake, Duration::ZERO, span, false, path), None);
        }
        // There and back again, 120 ms each way: two turns are no shake yet.
        let mut shake = Shake::default();
        let span = (MOUSE_1000_HZ, Duration::from_millis(400));
        let grown = trace(&mut shake, Duration::ZERO, span, false, |t, _| {
            let x = match t {
                t if t < 0.12 => 200.0 * t / 0.12,
                t if t < 0.24 => 200.0 * (0.24 - t) / 0.12,
                t if t < 0.36 => 200.0 * (t - 0.24) / 0.12,
                _ => 200.0,
            };
            (x, 300.0)
        });
        assert_eq!(grown, None);
    }

    #[test]
    fn a_jittery_straight_move_is_no_shake() {
        // 600 pixels in 600 ms, the hand shaking 15 pixels each way at each sample, at 1000 Hz
        // and at each frame.
        for period in [MOUSE_1000_HZ, FRAME_60_HZ] {
            let mut shake = Shake::default();
            let span = (period, Duration::from_millis(600));
            let grown = trace(&mut shake, Duration::ZERO, span, false, |t, i| {
                (1000.0 * t + 15.0 * noise(i), 300.0 + 15.0 * noise(i + 11))
            });
            assert_eq!(grown, None, "{period:?}");
        }
        // A fast jitter in place, 30 pixels wide: no run is long enough.
        let mut shake = Shake::default();
        let span = (MOUSE_1000_HZ, Duration::from_secs(1));
        let grown = trace(&mut shake, Duration::ZERO, span, false, |_, i| {
            let side = if (i / 20) % 2 == 0 { -15.0 } else { 15.0 };
            (500.0 + side, 300.0)
        });
        assert_eq!(grown, None);
    }

    #[test]
    fn a_slow_back_and_forth_is_no_shake() {
        // 300 pixels each way, a run every half second, for two seconds.
        let mut shake = Shake::default();
        let span = (FRAME_60_HZ, Duration::from_secs(2));
        let grown = trace(&mut shake, Duration::ZERO, span, false, |t, _| {
            (500.0 + 150.0 * (t * std::f64::consts::TAU).sin(), 300.0)
        });
        assert_eq!(grown, None);
    }

    #[test]
    fn a_slider_dragged_back_and_forth_is_no_shake() {
        // The motion of a shake, a button held: nothing, at the release either.
        let mut shake = Shake::default();
        let half = Duration::from_millis(500);
        assert_eq!(
            trace(
                &mut shake,
                Duration::ZERO,
                (MOUSE_1000_HZ, half),
                true,
                shake_path
            ),
            None
        );
        let after = half + MS;
        assert_eq!(
            trace(
                &mut shake,
                after,
                (MOUSE_1000_HZ, 100 * MS),
                false,
                |_, _| (520.0, 300.0)
            ),
            None
        );
    }

    #[test]
    fn shaking_the_pointer_makes_it_larger_for_a_while() {
        let mut shake = Shake::default();
        // A slow move one way: nothing.
        let span = (30 * MS, 300 * MS);
        let grown = trace(&mut shake, Duration::ZERO, span, false, |t, _| {
            (1000.0 * t, 0.0)
        });
        assert_eq!(grown, None);
        assert_eq!(shake.factor(300 * MS), (1.0, Next::Rest));
        // Later, a shake.
        let start = 2000 * MS;
        let span = (MOUSE_1000_HZ, 500 * MS);
        let shaken = trace(&mut shake, start, span, false, shake_path).unwrap();
        // The shake goes on after the growth: it holds a second after its last turn.
        let last = shake.last;
        assert!(last > shaken, "{last:?} {shaken:?}");
        let now = start + 500 * MS;
        assert_eq!(shake.factor(shaken).1, Next::Frame);
        let shrink = last + SHAKE_HOLD;
        assert_eq!(
            shake.factor(now.max(shaken + SHAKE_TRANSITION)),
            (SHAKE_SCALE, Next::At(shrink))
        );
        // Then back, with a bounce, and at rest.
        assert_eq!(shake.factor(shrink + 100 * MS).1, Next::Frame);
        assert_eq!(shake.factor(shrink + SHAKE_TRANSITION), (1.0, Next::Rest));
        assert_eq!(shake.grown, None);
    }

    #[test]
    fn only_a_fully_transparent_image_shows_nothing() {
        let data = |format, width, height, stride, offset| BufferData {
            offset,
            width,
            height,
            stride,
            format,
        };
        // Two rows of 2 pixels, 12 bytes apart, after 4 bytes of something else.
        let mut pool = vec![0xFF_u8; 4 + 12 * 2];
        for row in 0..2 {
            pool[4 + row * 12..4 + row * 12 + 8].fill(0);
        }
        let blank = data(Format::Argb8888, 2, 2, 12, 4);
        assert!(transparent(&pool, &blank));
        assert!(transparent(&pool, &data(Format::Abgr8888, 2, 2, 12, 4)));
        // One pixel a little opaque.
        pool[4 + 12 + 7] = 1;
        assert!(!transparent(&pool, &blank));
        pool[4 + 12 + 7] = 0;
        // Without alpha, out of its pool, or too large to read: taken as shown.
        assert!(!transparent(&pool, &data(Format::Xrgb8888, 2, 2, 12, 4)));
        assert!(!transparent(&pool, &data(Format::Argb8888, 2, 3, 12, 4)));
        assert!(!transparent(&pool, &data(Format::Argb8888, 2, 2, 12, -4)));
        let large = vec![0_u8; 300 * 300 * 4];
        assert!(!transparent(
            &large,
            &data(Format::Argb8888, 300, 300, 1200, 0)
        ));
    }

    #[test]
    fn the_house_theme_follows_the_desktop() {
        assert_eq!(house_theme(Theme::Dark), cursor_theme::THEME);
        assert_eq!(house_theme(Theme::Light), cursor_theme::LIGHT_THEME);
        let dir = theme("follow", &[24], 1);
        let mut cursors = Cursors::new(Theme::Dark, Source::House(dir), 24);
        assert!(
            cursors
                .image(Shape::Icon(CursorIcon::Default), 24)
                .is_some()
        );
        // The same theme: the images read stay.
        cursors.follow(Theme::Dark, (None, None));
        assert_eq!(cursors.images.len(), 1);
        // The other one: its cursors, read again.
        cursors.follow(Theme::Light, (None, None));
        assert_eq!(cursors.theme, Theme::Light);
        assert!(cursors.images.is_empty());
    }

    /// Lot PZ-09: the size and the theme of `pointer.conf` followed live; without them, the
    /// session's size; a theme that is not installed gives the house one.
    #[test]
    fn the_pointer_s_size_and_theme_are_followed() {
        let dir = theme("chosen", &[24, 48], 1);
        let mut cursors = Cursors::new(Theme::Dark, Source::House(dir.clone()), 24);
        cursors.follow(Theme::Dark, (Some(48), None));
        assert_eq!(cursors.size, 48);
        let _ = cursors.image(Shape::Icon(CursorIcon::Default), 48);
        assert_eq!(cursors.images.len(), 1, "the house theme kept");
        cursors.follow(Theme::Dark, (None, None));
        assert_eq!(cursors.size, 24, "the session's size again");
        cursors.follow(Theme::Dark, (None, Some("no-such-cursor-theme-pz09")));
        assert_eq!(cursors.named.as_deref(), Some("no-such-cursor-theme-pz09"));
        assert!(cursors.images.is_empty(), "read again");
        let _ = cursors.image(Shape::Icon(CursorIcon::Default), 24);
        // The same choice: nothing read again.
        cursors.follow(Theme::Light, (None, Some("no-such-cursor-theme-pz09")));
        assert_eq!(cursors.images.len(), 1);
        assert_eq!(cursors.theme, Theme::Light);
    }

    #[test]
    fn the_sooner_need_wins() {
        assert_eq!(Next::Rest.and(Next::At(MS)), Next::At(MS));
        assert_eq!(Next::At(2 * MS).and(Next::At(MS)), Next::At(MS));
        assert_eq!(Next::At(MS).and(Next::Frame), Next::Frame);
        assert_eq!(Next::Rest.and(Next::Rest), Next::Rest);
    }
}
