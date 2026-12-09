//! The controllers, read from their event devices (`/dev/input/event*` that udev marks
//! `ID_INPUT_JOYSTICK`, which logind opens to the session's user): the cross, the left stick,
//! the four face buttons by their place (south, east, west, north, as the Linux gamepad
//! specification names them), Start and View, the shoulders, the triggers (as buttons or as
//! axes) and the guide button. Neither iced nor the compositor reads controllers; the game reads
//! them itself. What each button asks is the map of lot J-35 (`Press`).
//!
//! Each controller is told by its maker (lot J-28): Xbox and those that copy it, PlayStation,
//! Nintendo and 8BitDo, so that the hints draw its own buttons (A, ✕, B…). A controller that
//! can vibrate does, briefly, when a held action is done (`rumble`).
//!
//! The game reads the same controllers (issue #867): while it runs, or while another window is
//! in front, the interface heeds only the guide button (`heeded`). Steam Input's virtual
//! controller, made from a real one, is left out while a real one is there (`stand_in`), so
//! that a press is not read twice. A direction held moves again after a while (`Repeat`).

use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use iced::futures::Stream;
use iced::futures::channel::mpsc;

use crate::focus::Direction;

/// The family of a controller, by its maker: which glyphs its buttons carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    /// Xbox, and the controllers that copy its layout (Logitech, PowerA, Steam's own).
    #[default]
    Xbox,
    PlayStation,
    /// Nintendo's, and 8BitDo's that print Nintendo's letters.
    Nintendo,
}

impl Kind {
    /// The kind of a controller from its USB or Bluetooth vendor and its name.
    pub fn of(vendor: u16, name: &str) -> Self {
        let name = name.to_lowercase();
        match vendor {
            0x054c => Self::PlayStation,
            0x057e | 0x2dc8 => Self::Nintendo,
            0x045e | 0x046d | 0x0e6f | 0x24c6 | 0x28de => Self::Xbox,
            _ if name.contains("dualsense")
                || name.contains("dualshock")
                || name.contains("playstation") =>
            {
                Self::PlayStation
            }
            _ if name.contains("nintendo") || name.contains("pro controller") => Self::Nintendo,
            _ => Self::Xbox,
        }
    }
}

/// A controller plugged in or paired.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Controller {
    /// Its event device: `event7`.
    pub device: String,
    pub name: String,
    pub kind: Kind,
    /// Its charge in percent, when its driver says it.
    pub battery: Option<u8>,
    /// It can vibrate.
    pub rumble: bool,
}

/// How a controller is joined to the computer, from its input device's bus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    Usb,
    Bluetooth,
}

/// What « Manettes » says of a controller besides its name (lot J-52): how it is joined, and
/// whether it charges, when its driver says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Details {
    pub link: Option<Link>,
    pub charging: bool,
}

/// What the controllers tell the interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Press(Press, Kind),
    Release(Press),
    Connected(Controller),
    /// Sent after `Connected`: what its card says besides its name.
    Details(String, Details),
    /// A press of this controller, the first since another one was pressed (« Utilisée »).
    Used(String),
    Gone(String),
}

/// What a controller or a key asks the interface: the buttons of the game mode's map
/// (`docs/design/game-mode-ux.md`, section 4), named as on an Xbox controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    Move(Direction),
    /// A: the focused part.
    Select,
    /// B: back, or close the sheet.
    Back,
    /// The left face button (X, □): the options of the focused game; in the on-screen
    /// keyboard, erase.
    Options,
    /// The top face button (Y, △): « Rechercher »; in the on-screen keyboard, a space.
    Search,
    /// ≡ (Start, Options, +): « Menu »; in the on-screen keyboard, « Voir les résultats ».
    Menu,
    /// ⧉ (View, Create, −): « Trier et filtrer » in the library.
    View,
    /// The keyboard's Backspace: erase a character, back otherwise.
    Erase,
    /// The shoulders: the previous or next section.
    Previous,
    Next,
    /// The triggers (LT, RT): one screen up or down in a grid.
    PageUp,
    PageDown,
    /// The keyboard's Home and End: the first and the last item of the list.
    First,
    Last,
    /// The guide button: the Quick Access menu.
    Home,
}

const EV_KEY: u16 = 1;
const EV_ABS: u16 = 3;
const EV_FF: u16 = 0x15;
const FF_RUMBLE: u16 = 0x50;
const ABS_X: u16 = 0;
const ABS_Y: u16 = 1;
const ABS_Z: u16 = 2;
const ABS_RZ: u16 = 5;
const BTN_TL2: u16 = 0x138;
const BTN_TR2: u16 = 0x139;
const ABS_HAT0X: u16 = 0x10;
const ABS_HAT0Y: u16 = 0x11;
/// How often new controllers are looked for.
const RESCAN: Duration = Duration::from_secs(2);
/// A direction held moves again after this, then every `REPEAT_EVERY`.
const REPEAT_AFTER: Duration = Duration::from_millis(400);
const REPEAT_EVERY: Duration = Duration::from_millis(120);
/// Steam Input's virtual controller: Valve's vendor, the product of the pad it makes.
const STEAM_VIRTUAL: (u16, u16) = (0x28de, 0x11ff);

/// Whether the interface acts on a controller's press. The game reads the controllers too:
/// while it runs (`playing`) or while another window has the keyboard (`front` false), only the
/// guide button is heeded, to open the Quick Access menu; once open (`menu`), the menu is what
/// the controller drives.
pub fn heeded(press: Press, front: bool, playing: bool, menu: bool) -> bool {
    press == Press::Home || menu || (front && !playing)
}

/// What a button of a controller of `kind` asks. The top and left face buttons depend on the
/// driver: Xbox's (`xpad`) report them by their letters, `BTN_Y` (0x134) on top and `BTN_X`
/// (0x133) on the left; PlayStation's and Nintendo's by their place, `BTN_NORTH` (0x133) on top
/// and `BTN_WEST` (0x134) on the left.
pub fn key_of(code: u16, kind: Kind) -> Option<Press> {
    let top = match kind {
        Kind::Xbox => 0x134,
        Kind::PlayStation | Kind::Nintendo => 0x133,
    };
    match code {
        0x133 | 0x134 if code == top => Some(Press::Search),
        0x133 | 0x134 => Some(Press::Options),
        _ => key(code),
    }
}

/// What a button pressed or released asks.
pub fn key(code: u16) -> Option<Press> {
    Some(match code {
        0x130 => Press::Select,          // BTN_SOUTH, A
        0x131 => Press::Back,            // BTN_EAST, B
        0x133 | 0x134 => Press::Options, // X, Y (as drivers name them)
        0x13a => Press::View,            // BTN_SELECT
        0x13b => Press::Menu,            // BTN_START
        0x136 => Press::Previous,        // BTN_TL
        0x137 => Press::Next,            // BTN_TR
        BTN_TL2 => Press::PageUp,
        BTN_TR2 => Press::PageDown,
        0x13c => Press::Home, // BTN_MODE
        0x220 => Press::Move(Direction::Up),
        0x221 => Press::Move(Direction::Down),
        0x222 => Press::Move(Direction::Left),
        0x223 => Press::Move(Direction::Right),
        _ => return None,
    })
}

/// A stick's axis read as -1, 0 or 1, with a band between so that a stick at rest near the
/// threshold does not flicker.
#[derive(Debug, Clone, Copy)]
pub struct Axis {
    pub min: i32,
    pub max: i32,
    pub at: i8,
}

impl Axis {
    /// The new position for `value`, and whether it just left the middle.
    pub fn feed(&mut self, value: i32) -> Option<i8> {
        let middle = (i64::from(self.min) + i64::from(self.max)) / 2;
        let half = (i64::from(self.max) - i64::from(self.min)) / 2;
        if half <= 0 {
            return None;
        }
        let offset = (i64::from(value) - middle) * 100 / half;
        let at = match (self.at, offset) {
            (_, o) if o >= 60 => 1,
            (_, o) if o <= -60 => -1,
            (1, o) if o > 30 => 1,
            (-1, o) if o < -30 => -1,
            _ => 0,
        };
        let changed = at != self.at;
        self.at = at;
        (changed && at != 0).then_some(at)
    }
}

/// A trigger (LT, RT), reported as a button (`BTN_TL2`), as an axis (`ABS_Z`: Xbox's driver),
/// or as both (PlayStation's): pressed once while either holds it.
#[derive(Debug, Clone, Copy, Default)]
struct Trigger {
    /// The axis' range, when the controller has one at rest at its low end.
    range: Option<(i32, i32)>,
    key: bool,
    axis: bool,
}

impl Trigger {
    /// The button (`from_axis` false) or the axis at `value`: whether the trigger was just
    /// pressed (`Some(true)`) or let go. The axis presses past 60 % of its run, lets go
    /// under 30 %, so that a finger resting on it does not flicker.
    fn feed(&mut self, from_axis: bool, value: i32) -> Option<bool> {
        let was = self.key || self.axis;
        if from_axis {
            let (min, max) = self.range?;
            let share =
                (i64::from(value) - i64::from(min)) * 100 / (i64::from(max) - i64::from(min));
            self.axis = share >= 60 || (self.axis && share > 30);
        } else {
            self.key = value != 0;
        }
        let is = self.key || self.axis;
        (was != is).then_some(is)
    }
}

/// The direction of an axis' position.
fn direction(code: u16, at: i8) -> Option<Direction> {
    match (code, at) {
        (ABS_X | ABS_HAT0X, -1) => Some(Direction::Left),
        (ABS_X | ABS_HAT0X, 1) => Some(Direction::Right),
        (ABS_Y | ABS_HAT0Y, -1) => Some(Direction::Up),
        (ABS_Y | ABS_HAT0Y, 1) => Some(Direction::Down),
        _ => None,
    }
}

/// Whether udev marked the event device `name` (`event7`) a joystick.
pub fn joystick(sys_input: &Path, udev_data: &Path, name: &str) -> bool {
    let Ok(dev) = std::fs::read_to_string(sys_input.join(name).join("dev")) else {
        return false;
    };
    let Some((major, minor)) = dev.trim().split_once(':') else {
        return false;
    };
    std::fs::read_to_string(udev_data.join(format!("c{major}:{minor}")))
        .is_ok_and(|data| data.lines().any(|l| l == "E:ID_INPUT_JOYSTICK=1"))
}

/// Whether the controller `/sys/class/input/<name>` was made by a program rather than plugged
/// in: Steam Input's virtual controller (`28de:11ff`), or any made through `uinput`, whose input
/// device sits in `/sys/devices/virtual/input`. A Bluetooth controller paired over `uhid` sits
/// in `/sys/devices/virtual/misc/uhid/…`, and is a real one.
pub fn stand_in(sys_input: &Path, name: &str) -> bool {
    let device = sys_input.join(name).join("device");
    let id = |file: &str| {
        std::fs::read_to_string(device.join("id").join(file))
            .ok()
            .and_then(|t| u16::from_str_radix(t.trim(), 16).ok())
    };
    if id("vendor").zip(id("product")) == Some(STEAM_VIRTUAL) {
        return true;
    }
    let Ok(path) = std::fs::canonicalize(&device) else {
        return false;
    };
    let mut up = path.ancestors().skip(1).map(Path::file_name);
    up.next() == Some(Some("input".as_ref())) && up.next() == Some(Some("virtual".as_ref()))
}

/// Whether a controller's presses are read, `live` being every controller read now and
/// whether it is a stand-in: a stand-in only while no real controller is there, so that
/// Steam's copy of a press is not read again, and Steam's controller alone still works.
fn listened(stand_in: bool, live: &HashMap<String, bool>) -> bool {
    !stand_in || live.values().all(|s| *s)
}

/// The controllers read now, by their event device, each with whether it is a stand-in.
type Live = std::sync::Arc<Mutex<HashMap<String, bool>>>;

/// A direction held, moved again after `REPEAT_AFTER`, then every `REPEAT_EVERY`, until let go.
/// It is held from one source, a button of the cross or an axis, so that a stick at rest does
/// not let go the cross.
#[derive(Debug, Default)]
pub struct Repeat {
    /// The direction, its source (event type and code), when it moves next.
    held: Option<(Direction, (u16, u16), Instant)>,
}

impl Repeat {
    pub fn hold(&mut self, direction: Direction, from: (u16, u16), now: Instant) {
        self.held = Some((direction, from, now + REPEAT_AFTER));
    }

    /// Lets go the direction held from `from`, if it is.
    pub fn let_go(&mut self, from: (u16, u16)) {
        if self.held.is_some_and(|(_, held, _)| held == from) {
            self.held = None;
        }
    }

    /// How long until the next move, if a direction is held.
    pub fn wait(&self, now: Instant) -> Option<Duration> {
        self.held
            .map(|(_, _, at)| at.saturating_duration_since(now))
    }

    /// The direction to move again now, if it is time.
    pub fn due(&mut self, now: Instant) -> Option<Direction> {
        let (direction, from, at) = self.held?;
        if now < at {
            return None;
        }
        self.held = Some((direction, from, now + REPEAT_EVERY));
        Some(direction)
    }
}

/// What one controller's events mean: its buttons by its maker, its axes, its direction held.
#[derive(Debug)]
pub struct Reader {
    kind: Kind,
    axes: [(u16, Option<Axis>); 4],
    /// LT and RT.
    triggers: [Trigger; 2],
    repeat: Repeat,
}

impl Reader {
    /// A reader for a controller of `kind`, its stick's axes ranging over `x` and `y`.
    pub fn new(kind: Kind, x: Option<(i32, i32)>, y: Option<(i32, i32)>) -> Self {
        let axis = |range: Option<(i32, i32)>| range.map(|(min, max)| Axis { min, max, at: 0 });
        let hat = Some(Axis {
            min: -1,
            max: 1,
            at: 0,
        });
        Self {
            kind,
            axes: [
                (ABS_X, axis(x)),
                (ABS_Y, axis(y)),
                (ABS_HAT0X, hat),
                (ABS_HAT0Y, hat),
            ],
            triggers: [Trigger::default(); 2],
            repeat: Repeat::default(),
        }
    }

    /// The same, its triggers' axes ranging over `z` and `rz` (none: buttons only).
    pub fn with_triggers(mut self, z: Option<(i32, i32)>, rz: Option<(i32, i32)>) -> Self {
        self.triggers[0].range = z;
        self.triggers[1].range = rz;
        self
    }

    /// A trigger's button or axis moved: LT or RT pressed or let go.
    fn trigger(&mut self, side: usize, from_axis: bool, value: i32) -> Option<Event> {
        let press = [Press::PageUp, Press::PageDown][side];
        Some(match self.triggers[side].feed(from_axis, value)? {
            true => Event::Press(press, self.kind),
            false => Event::Release(press),
        })
    }

    /// What the event `type_`, `code`, `value` read at `now` asks.
    pub fn event(&mut self, type_: u16, code: u16, value: i32, now: Instant) -> Option<Event> {
        let from = (type_, code);
        match (type_, code) {
            (EV_KEY, BTN_TL2) => return self.trigger(0, false, value),
            (EV_KEY, BTN_TR2) => return self.trigger(1, false, value),
            (EV_ABS, ABS_Z) => return self.trigger(0, true, value),
            (EV_ABS, ABS_RZ) => return self.trigger(1, true, value),
            _ => {}
        }
        match type_ {
            EV_KEY if value == 1 => {
                let press = key_of(code, self.kind)?;
                if let Press::Move(direction) = press {
                    self.repeat.hold(direction, from, now);
                }
                Some(Event::Press(press, self.kind))
            }
            EV_KEY if value == 0 => {
                self.repeat.let_go(from);
                key_of(code, self.kind).map(Event::Release)
            }
            EV_ABS => {
                let axis = self
                    .axes
                    .iter_mut()
                    .find(|(c, _)| *c == code)
                    .and_then(|(_, axis)| axis.as_mut())?;
                let moved = axis.feed(value);
                if axis.at == 0 {
                    self.repeat.let_go(from);
                }
                let direction = direction(code, moved?)?;
                self.repeat.hold(direction, from, now);
                Some(Event::Press(Press::Move(direction), self.kind))
            }
            _ => None,
        }
    }

    /// The direction held moved again, when it is time.
    pub fn tick(&mut self, now: Instant) -> Option<Event> {
        self.repeat
            .due(now)
            .map(|d| Event::Press(Press::Move(d), self.kind))
    }

    /// How long to wait for an event before `tick`, in milliseconds for `poll` (-1: forever).
    fn timeout(&self, now: Instant) -> i32 {
        self.repeat.wait(now).map_or(-1, |wait| {
            i32::try_from(wait.as_micros().div_ceil(1000)).unwrap_or(i32::MAX)
        })
    }
}

/// The range of an absolute axis, by `EVIOCGABS`.
fn range(file: &std::fs::File, code: u16) -> Option<(i32, i32)> {
    absinfo(file, code).map(|(_, min, max)| (min, max))
}

/// The range of a trigger's axis: only when it rests at its low end. Some controllers give
/// `ABS_Z` and `ABS_RZ` to their right stick, which rests in the middle.
fn trigger_range(file: &std::fs::File, code: u16) -> Option<(i32, i32)> {
    let (value, min, max) = absinfo(file, code)?;
    (i64::from(value) - i64::from(min) <= (i64::from(max) - i64::from(min)) / 4)
        .then_some((min, max))
}

/// An absolute axis' value and range, by `EVIOCGABS`.
fn absinfo(file: &std::fs::File, code: u16) -> Option<(i32, i32, i32)> {
    use std::os::fd::AsRawFd;
    // struct input_absinfo: value, minimum, maximum, fuzz, flat, resolution.
    let mut info = [0i32; 6];
    let size = std::mem::size_of_val(&info) as libc::c_ulong;
    // _IOR('E', 0x40 + abs, struct input_absinfo)
    let request: libc::c_ulong =
        (2 << 30) | (size << 16) | (0x45 << 8) | (0x40 + code as libc::c_ulong);
    // SAFETY: `file` is an open event device for the call's length, and `info` is a buffer of
    // exactly the size the request names, which the kernel fills.
    let done = unsafe { libc::ioctl(file.as_raw_fd(), request as _, info.as_mut_ptr()) };
    (done == 0 && info[2] > info[1]).then_some((info[0], info[1], info[2]))
}

/// Reads one controller until it goes or the interface stops listening. A stand-in's presses
/// are sent only while it is `listened`.
fn read(
    path: &Path,
    kind: Kind,
    stand_in: bool,
    live: &Live,
    sender: &mpsc::UnboundedSender<Event>,
) {
    use std::os::fd::AsRawFd;
    // Writable when it can be, to make it vibrate.
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .or_else(|_| std::fs::File::open(path));
    let Ok(mut file) = file else {
        return;
    };
    if let (Ok(copy), Some(name)) = (file.try_clone(), path.file_name())
        && let Ok(mut devices) = rumblers().lock()
    {
        devices.insert(name.to_string_lossy().into_owned(), (copy, None));
    }
    let mut reader = Reader::new(kind, range(&file, ABS_X), range(&file, ABS_Y))
        .with_triggers(trigger_range(&file, ABS_Z), trigger_range(&file, ABS_RZ));
    // struct input_event on 64-bit Linux: a timeval (16 bytes), type, code, value.
    let mut event = [0u8; 24];
    loop {
        let mut wanted = libc::pollfd {
            fd: file.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: `wanted` is one valid `pollfd` on a descriptor open for the call's length.
        let ready = unsafe { libc::poll(&mut wanted, 1, reader.timeout(Instant::now())) };
        let event = match ready {
            0 => reader.tick(Instant::now()),
            n if n < 0 => {
                if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                    continue;
                }
                return;
            }
            _ => {
                if file.read_exact(&mut event).is_err() {
                    return;
                }
                let type_ = u16::from_ne_bytes([event[16], event[17]]);
                let code = u16::from_ne_bytes([event[18], event[19]]);
                let value = i32::from_ne_bytes([event[20], event[21], event[22], event[23]]);
                reader.event(type_, code, value, Instant::now())
            }
        };
        let heard = !stand_in || live.lock().is_ok_and(|live| listened(true, &live));
        let Some(event) = event.filter(|_| heard) else {
            continue;
        };
        if matches!(event, Event::Press(..))
            && let Some(name) = path.file_name()
        {
            let name = name.to_string_lossy();
            if newly_used(last_pressed(), &name)
                && sender
                    .unbounded_send(Event::Used(name.into_owned()))
                    .is_err()
            {
                return;
            }
        }
        if sender.unbounded_send(event).is_err() {
            return;
        }
    }
}

/// What a controller of `/sys/class/input/<name>` is: its name, maker, charge, vibration.
pub fn describe(sys_input: &Path, name: &str) -> Controller {
    let device = sys_input.join(name).join("device");
    let text = |file: &str| {
        std::fs::read_to_string(device.join(file))
            .map(|t| t.trim().to_owned())
            .unwrap_or_default()
    };
    let label = text("name");
    let vendor = u16::from_str_radix(&text("id/vendor"), 16).unwrap_or(0);
    // The charge, under the HID device's power supply.
    let battery = std::fs::read_dir(device.join("device/power_supply"))
        .ok()
        .and_then(|mut entries| entries.next())
        .and_then(|e| e.ok())
        .and_then(|e| std::fs::read_to_string(e.path().join("capacity")).ok())
        .and_then(|c| c.trim().parse::<u8>().ok())
        .filter(|c| *c <= 100);
    // EV_FF in the device's event types.
    let rumble =
        u64::from_str_radix(&text("capabilities/ev"), 16).is_ok_and(|ev| ev & (1 << EV_FF) != 0);
    Controller {
        device: name.to_owned(),
        kind: Kind::of(vendor, &label),
        name: if label.is_empty() {
            name.to_owned()
        } else {
            label
        },
        battery,
        rumble,
    }
}

/// How the controller of `/sys/class/input/<name>` is joined (`id/bustype`: 3 USB, 5
/// Bluetooth), and whether its battery charges or is full (`status` of its power supply): then
/// it is on a cable.
pub fn details(sys_input: &Path, name: &str) -> Details {
    let device = sys_input.join(name).join("device");
    let link = std::fs::read_to_string(device.join("id/bustype"))
        .ok()
        .and_then(|bus| u16::from_str_radix(bus.trim(), 16).ok())
        .and_then(|bus| match bus {
            0x03 => Some(Link::Usb),
            0x05 => Some(Link::Bluetooth),
            _ => None,
        });
    let charging = std::fs::read_dir(device.join("device/power_supply"))
        .ok()
        .and_then(|mut entries| entries.next())
        .and_then(|e| e.ok())
        .and_then(|e| std::fs::read_to_string(e.path().join("status")).ok())
        .is_some_and(|s| matches!(s.trim(), "Charging" | "Full"));
    Details { link, charging }
}

/// The controller pressed last, by its event device: a press of another one is told once
/// (`Event::Used`), not at every press.
fn last_pressed() -> &'static Mutex<Option<String>> {
    static LAST: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    LAST.get_or_init(Mutex::default)
}

/// Whether a press of `name` is the first since another controller was pressed.
fn newly_used(last: &Mutex<Option<String>>, name: &str) -> bool {
    let Ok(mut last) = last.lock() else {
        return false;
    };
    if last.as_deref() == Some(name) {
        return false;
    }
    *last = Some(name.to_owned());
    true
}

/// Each controller's event device opened, the rumble effect uploaded to it, by its name.
type Rumblers = HashMap<String, (std::fs::File, Option<i16>)>;

/// The controllers that can vibrate, by their event device, with the effect uploaded to each.
fn rumblers() -> &'static Mutex<Rumblers> {
    static RUMBLERS: OnceLock<Mutex<Rumblers>> = OnceLock::new();
    RUMBLERS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Makes `device` vibrate (every controller when `None`) for `ms` milliseconds, its two motors at
/// `strong` and `weak` out of 65535. A controller that cannot is left alone.
pub fn rumble(device: Option<&str>, ms: u16, strong: u16, weak: u16) {
    let Ok(mut devices) = rumblers().lock() else {
        return;
    };
    for (name, (file, effect)) in devices.iter_mut() {
        if device.is_some_and(|d| d != name) {
            continue;
        }
        if let Some(id) = upload(file, *effect, ms, strong, weak) {
            *effect = Some(id);
            play(file, id);
        }
    }
}

/// `struct ff_effect` of the kernel's `input.h`, a rumble: type, id, direction, trigger,
/// replay, then the union whose rumble part is two magnitudes, the union 8-byte aligned.
#[repr(C)]
struct FfEffect {
    kind: u16,
    id: i16,
    direction: u16,
    trigger_button: u16,
    trigger_interval: u16,
    replay_length: u16,
    replay_delay: u16,
    _pad: u16,
    strong: u16,
    weak: u16,
    _rest: [u8; 28],
}

/// Uploads a rumble effect (`EVIOCSFF`), replacing `effect` when there is one.
fn upload(
    file: &std::fs::File,
    effect: Option<i16>,
    ms: u16,
    strong: u16,
    weak: u16,
) -> Option<i16> {
    use std::os::fd::AsRawFd;
    let mut ff = FfEffect {
        kind: FF_RUMBLE,
        id: effect.unwrap_or(-1),
        direction: 0,
        trigger_button: 0,
        trigger_interval: 0,
        replay_length: ms,
        replay_delay: 0,
        _pad: 0,
        strong,
        weak,
        _rest: [0; 28],
    };
    let size = std::mem::size_of::<FfEffect>() as libc::c_ulong;
    // _IOW('E', 0x80, struct ff_effect)
    let request: libc::c_ulong = (1 << 30) | (size << 16) | (0x45 << 8) | 0x80;
    // SAFETY: `file` is an open event device, and `ff` a `struct ff_effect` of the size the
    // request names (48 bytes on 64-bit Linux), which the kernel reads and whose id it writes.
    let done = unsafe { libc::ioctl(file.as_raw_fd(), request as _, &mut ff as *mut FfEffect) };
    (done >= 0).then_some(ff.id)
}

/// Plays the effect `id` once: an `EV_FF` event written to the device.
fn play(mut file: &std::fs::File, id: i16) {
    use std::io::Write;
    let mut event = [0u8; 24];
    event[16..18].copy_from_slice(&EV_FF.to_ne_bytes());
    event[18..20].copy_from_slice(&(id as u16).to_ne_bytes());
    event[20..24].copy_from_slice(&1i32.to_ne_bytes());
    if let Err(error) = file.write_all(&event) {
        tracing::debug!(%error, "no vibration");
    }
}

/// What every controller plugged in, now or later, does.
pub fn events() -> impl Stream<Item = Event> + use<> {
    let (sender, receiver) = mpsc::unbounded();
    let spawned = std::thread::Builder::new()
        .name("controllers".into())
        .spawn(move || {
            let sys = PathBuf::from("/sys/class/input");
            let udev = PathBuf::from("/run/udev/data");
            let mut reading: HashSet<String> = HashSet::new();
            let live: Live = Live::default();
            while !sender.is_closed() {
                let names: Vec<String> = std::fs::read_dir(&sys)
                    .map(|entries| {
                        entries
                            .flatten()
                            .map(|e| e.file_name().to_string_lossy().into_owned())
                            .filter(|n| n.starts_with("event"))
                            .collect()
                    })
                    .unwrap_or_default();
                // A controller unplugged leaves the set when its thread ends.
                if let Ok(live) = live.lock() {
                    reading.retain(|n| live.contains_key(n));
                }
                // The real controllers first, so that a stand-in found with them is left out.
                let mut found: Vec<(String, bool)> = names
                    .into_iter()
                    .filter(|n| !reading.contains(n) && joystick(&sys, &udev, n))
                    .map(|n| {
                        let stand_in = stand_in(&sys, &n);
                        (n, stand_in)
                    })
                    .collect();
                found.sort_by_key(|(_, stand_in)| *stand_in);
                for (name, stand_in) in found {
                    let controller = describe(&sys, &name);
                    tracing::info!(device = %name, ?controller.kind, stand_in, "controller found");
                    let kind = controller.kind;
                    let shown = live.lock().is_ok_and(|mut live| {
                        let shown = listened(stand_in, &live);
                        live.insert(name.clone(), stand_in);
                        shown
                    });
                    // A stand-in beside a real controller is not one more for the interface.
                    if shown
                        && (sender.unbounded_send(Event::Connected(controller)).is_err()
                            || sender
                                .unbounded_send(Event::Details(name.clone(), details(&sys, &name)))
                                .is_err())
                    {
                        return;
                    }
                    reading.insert(name.clone());
                    let sender = sender.clone();
                    let live = live.clone();
                    let _ = std::thread::Builder::new()
                        .name(format!("controller-{name}"))
                        .spawn(move || {
                            let path = Path::new("/dev/input").join(&name);
                            read(&path, kind, stand_in, &live, &sender);
                            if let Ok(mut live) = live.lock() {
                                live.remove(&name);
                            }
                            if let Ok(mut devices) = rumblers().lock() {
                                devices.remove(&name);
                            }
                            // Plugged again under the same name, it is told again once pressed.
                            if let Ok(mut last) = last_pressed().lock()
                                && last.as_deref() == Some(name.as_str())
                            {
                                *last = None;
                            }
                            let _ = sender.unbounded_send(Event::Gone(name));
                        });
                }
                std::thread::sleep(RESCAN);
            }
        });
    if let Err(error) = spawned {
        tracing::warn!(%error, "the controllers are not read");
    }
    receiver
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_the_buttons() {
        assert_eq!(key(0x130), Some(Press::Select));
        assert_eq!(key(0x131), Some(Press::Back));
        assert_eq!(key(0x13b), Some(Press::Menu));
        assert_eq!(key(0x13a), Some(Press::View));
        assert_eq!(key(0x136), Some(Press::Previous));
        assert_eq!(key(0x137), Some(Press::Next));
        assert_eq!(key(0x138), Some(Press::PageUp));
        assert_eq!(key(0x139), Some(Press::PageDown));
        assert_eq!(key(0x13c), Some(Press::Home));
        assert_eq!(key(0x134), Some(Press::Options));
        // The top button searches, whatever the driver calls it.
        assert_eq!(key_of(0x134, Kind::Xbox), Some(Press::Search));
        assert_eq!(key_of(0x133, Kind::Xbox), Some(Press::Options));
        assert_eq!(key_of(0x133, Kind::PlayStation), Some(Press::Search));
        assert_eq!(key_of(0x134, Kind::Nintendo), Some(Press::Options));
        assert_eq!(key_of(0x130, Kind::Nintendo), Some(Press::Select));
        assert_eq!(key(0x221), Some(Press::Move(Direction::Down)));
        assert_eq!(key(0x110), None);
    }

    #[test]
    fn a_stick_moves_once_per_push() {
        let mut x = Axis {
            min: -32768,
            max: 32767,
            at: 0,
        };
        assert_eq!(x.feed(1000), None);
        assert_eq!(x.feed(25000), Some(1));
        // Held, then wobbling above the release threshold: no new move.
        assert_eq!(x.feed(30000), None);
        assert_eq!(x.feed(12000), None);
        assert_eq!(x.feed(0), None);
        assert_eq!(x.feed(-30000), Some(-1));
        assert_eq!(direction(ABS_X, -1), Some(Direction::Left));
        let mut hat = Axis {
            min: -1,
            max: 1,
            at: 0,
        };
        assert_eq!(hat.feed(1), Some(1));
        assert_eq!(hat.feed(0), None);
        assert_eq!(hat.feed(1), Some(1));
    }

    #[test]
    fn tells_the_controllers_by_their_maker() {
        assert_eq!(Kind::of(0x045e, "Xbox Wireless Controller"), Kind::Xbox);
        assert_eq!(
            Kind::of(0x054c, "Sony Interactive Entertainment DualSense"),
            Kind::PlayStation
        );
        assert_eq!(
            Kind::of(0x057e, "Nintendo Switch Pro Controller"),
            Kind::Nintendo
        );
        assert_eq!(Kind::of(0x2dc8, "8BitDo Pro 2"), Kind::Nintendo);
        assert_eq!(Kind::of(0x1234, "Wireless DualShock 4"), Kind::PlayStation);
        assert_eq!(Kind::of(0x1234, "Generic USB Gamepad"), Kind::Xbox);
        assert_eq!(
            std::mem::size_of::<FfEffect>(),
            48,
            "struct ff_effect on 64-bit Linux"
        );
    }

    #[test]
    fn describes_a_controller_from_sys() {
        let root = std::env::temp_dir().join(format!("games-pad-sys-{}", std::process::id()));
        let device = root.join("event7/device");
        std::fs::create_dir_all(device.join("id")).unwrap();
        std::fs::create_dir_all(device.join("capabilities")).unwrap();
        std::fs::create_dir_all(device.join("device/power_supply/ps-controller-battery")).unwrap();
        std::fs::write(device.join("name"), "DualSense Wireless Controller\n").unwrap();
        std::fs::write(device.join("id/vendor"), "054c\n").unwrap();
        std::fs::write(device.join("capabilities/ev"), "20001b\n").unwrap();
        std::fs::write(
            device.join("device/power_supply/ps-controller-battery/capacity"),
            "75\n",
        )
        .unwrap();
        let pad = describe(&root, "event7");
        assert_eq!(pad.kind, Kind::PlayStation);
        assert_eq!(pad.battery, Some(75));
        assert!(pad.rumble, "EV_FF is bit 21");
        assert_eq!(describe(&root, "event9").name, "event9");
        // Lot J-52: how it is joined, whether it charges.
        assert_eq!(details(&root, "event7"), Details::default());
        std::fs::write(device.join("id/bustype"), "0005\n").unwrap();
        let battery = device.join("device/power_supply/ps-controller-battery/status");
        std::fs::write(&battery, "Discharging\n").unwrap();
        let wireless = Details {
            link: Some(Link::Bluetooth),
            charging: false,
        };
        assert_eq!(details(&root, "event7"), wireless);
        std::fs::write(device.join("id/bustype"), "0003\n").unwrap();
        std::fs::write(&battery, "Charging\n").unwrap();
        let plugged = Details {
            link: Some(Link::Usb),
            charging: true,
        };
        assert_eq!(details(&root, "event7"), plugged);
        std::fs::write(device.join("id/bustype"), "0006\n").unwrap();
        assert_eq!(details(&root, "event7").link, None, "a virtual one");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_controller_is_told_used_once_until_another_is_pressed() {
        let last = Mutex::default();
        assert!(newly_used(&last, "event7"));
        assert!(!newly_used(&last, "event7"), "not at every press");
        assert!(newly_used(&last, "event9"));
        assert!(newly_used(&last, "event7"));
    }

    #[test]
    fn knows_a_joystick_by_udev() {
        let root = std::env::temp_dir().join(format!("games-pad-{}", std::process::id()));
        let sys = root.join("sys");
        let udev = root.join("udev");
        std::fs::create_dir_all(sys.join("event7")).unwrap();
        std::fs::create_dir_all(sys.join("event3")).unwrap();
        std::fs::create_dir_all(&udev).unwrap();
        std::fs::write(sys.join("event7/dev"), "13:71\n").unwrap();
        std::fs::write(sys.join("event3/dev"), "13:67\n").unwrap();
        std::fs::write(udev.join("c13:71"), "E:ID_INPUT=1\nE:ID_INPUT_JOYSTICK=1\n").unwrap();
        std::fs::write(udev.join("c13:67"), "E:ID_INPUT_KEYBOARD=1\n").unwrap();
        assert!(joystick(&sys, &udev, "event7"));
        assert!(!joystick(&sys, &udev, "event3"));
        assert!(!joystick(&sys, &udev, "event9"));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn over_a_game_or_another_window_only_the_guide_button_is_heeded() {
        let all = [
            Press::Move(Direction::Right),
            Press::Select,
            Press::Back,
            Press::Options,
            Press::Search,
            Press::Menu,
            Press::View,
            Press::Previous,
            Press::Next,
            Press::PageUp,
            Press::PageDown,
        ];
        for press in all {
            assert!(heeded(press, true, false, false), "the interface in front");
            assert!(!heeded(press, true, true, false), "a game runs: {press:?}");
            assert!(
                !heeded(press, false, false, false),
                "another window: {press:?}"
            );
            assert!(
                heeded(press, false, true, true),
                "the Quick Access menu open"
            );
        }
        assert!(heeded(Press::Home, true, true, false));
        assert!(heeded(Press::Home, false, false, false));
    }

    #[test]
    fn tells_a_controller_made_by_a_program() {
        use std::os::unix::fs::symlink;
        let root = std::env::temp_dir().join(format!("games-pad-made-{}", std::process::id()));
        let class = root.join("class");
        std::fs::create_dir_all(&class).unwrap();
        let device = |event: &str, at: &str, vendor: &str, product: &str| {
            let input = root.join(at);
            std::fs::create_dir_all(input.join("id")).unwrap();
            std::fs::write(input.join("id/vendor"), format!("{vendor}\n")).unwrap();
            std::fs::write(input.join("id/product"), format!("{product}\n")).unwrap();
            std::fs::create_dir_all(class.join(event)).unwrap();
            symlink(&input, class.join(event).join("device")).unwrap();
        };
        // Steam Input's pad, made through uinput.
        device("event20", "devices/virtual/input/input40", "28de", "11ff");
        // Another program's, through uinput, as a pad of Microsoft's.
        device("event21", "devices/virtual/input/input41", "045e", "028e");
        // Paired over Bluetooth Low Energy, through uhid: a real one.
        device(
            "event22",
            "devices/virtual/misc/uhid/0005:045E:0B13.0001/input/input42",
            "045e",
            "0b13",
        );
        // Plugged in by USB: a DualSense, and Valve's own controller.
        device(
            "event7",
            "devices/pci0000:00/usb1/1-2/1-2:1.3/0003:054C:0CE6.0002/input/input14",
            "054c",
            "0ce6",
        );
        device(
            "event8",
            "devices/pci0000:00/usb1/1-3/1-3:1.2/0003:28DE:1205.0003/input/input15",
            "28de",
            "1205",
        );
        assert!(stand_in(&class, "event20"));
        assert!(stand_in(&class, "event21"));
        assert!(!stand_in(&class, "event22"));
        assert!(!stand_in(&class, "event7"));
        assert!(!stand_in(&class, "event8"));
        assert!(!stand_in(&class, "event9"), "gone");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn steam_s_copy_is_read_only_alone() {
        let live = |pads: &[(&str, bool)]| -> HashMap<String, bool> {
            pads.iter().map(|(n, s)| ((*n).to_owned(), *s)).collect()
        };
        let both = live(&[("event7", false), ("event20", true)]);
        assert!(listened(false, &both), "the real controller");
        assert!(!listened(true, &both), "Steam's copy of its presses");
        // Steam's controller alone: it is the one in hand.
        assert!(listened(true, &live(&[("event20", true)])));
        assert!(listened(true, &live(&[])));
    }

    #[test]
    fn a_direction_held_moves_again() {
        let t = Instant::now();
        let ms = Duration::from_millis;
        let right = Some(Event::Press(Press::Move(Direction::Right), Kind::Xbox));
        let mut pad = Reader::new(Kind::Xbox, Some((-32768, 32767)), Some((-32768, 32767)));
        assert_eq!(pad.timeout(t), -1, "nothing held: wait for the controller");
        // The cross, as an axis, held to the right.
        assert_eq!(pad.event(EV_ABS, ABS_HAT0X, 1, t), right);
        assert_eq!(pad.timeout(t), 400);
        assert_eq!(pad.tick(t + ms(399)), None);
        assert_eq!(pad.tick(t + ms(400)), right);
        assert_eq!(pad.tick(t + ms(450)), None);
        // The stick at rest, wobbling, does not let the cross go.
        assert_eq!(pad.event(EV_ABS, ABS_X, 900, t + ms(500)), None);
        assert_eq!(pad.tick(t + ms(520)), right);
        assert_eq!(pad.tick(t + ms(640)), right);
        // Let go: no more moves.
        assert_eq!(pad.event(EV_ABS, ABS_HAT0X, 0, t + ms(700)), None);
        assert_eq!(pad.tick(t + ms(2000)), None);
        assert_eq!(pad.timeout(t + ms(2000)), -1);
        // The stick pushed down and held.
        let down = Some(Event::Press(Press::Move(Direction::Down), Kind::Xbox));
        assert_eq!(pad.event(EV_ABS, ABS_Y, 30000, t), down);
        assert_eq!(pad.tick(t + ms(400)), down);
        assert_eq!(
            pad.event(EV_ABS, ABS_Y, 20000, t + ms(450)),
            None,
            "still pushed"
        );
        assert_eq!(pad.tick(t + ms(520)), down);
        assert_eq!(pad.event(EV_ABS, ABS_Y, 100, t + ms(560)), None);
        assert_eq!(pad.tick(t + ms(2000)), None);
        // The cross, as buttons.
        let up = Some(Event::Press(Press::Move(Direction::Up), Kind::Xbox));
        assert_eq!(pad.event(EV_KEY, 0x220, 1, t), up);
        assert_eq!(pad.tick(t + ms(400)), up);
        assert_eq!(
            pad.event(EV_KEY, 0x220, 0, t + ms(450)),
            Some(Event::Release(Press::Move(Direction::Up)))
        );
        assert_eq!(pad.tick(t + ms(2000)), None);
        // A button pressed does not repeat.
        assert_eq!(
            pad.event(EV_KEY, 0x130, 1, t),
            Some(Event::Press(Press::Select, Kind::Xbox))
        );
        assert_eq!(pad.tick(t + ms(2000)), None);
    }

    #[test]
    fn the_triggers_page_once_whether_buttons_or_axes() {
        let t = Instant::now();
        let lt = Some(Event::Press(Press::PageUp, Kind::Xbox));
        // Xbox's driver: an axis from 0 to 1023, no button.
        let mut xbox =
            Reader::new(Kind::Xbox, None, None).with_triggers(Some((0, 1023)), Some((0, 1023)));
        assert_eq!(xbox.event(EV_ABS, ABS_Z, 300, t), None, "a finger resting");
        assert_eq!(xbox.event(EV_ABS, ABS_Z, 800, t), lt);
        assert_eq!(xbox.event(EV_ABS, ABS_Z, 1023, t), None, "held: once");
        assert_eq!(xbox.event(EV_ABS, ABS_Z, 400, t), None, "above the release");
        assert_eq!(
            xbox.event(EV_ABS, ABS_Z, 100, t),
            Some(Event::Release(Press::PageUp))
        );
        assert_eq!(
            xbox.event(EV_ABS, ABS_RZ, 1000, t),
            Some(Event::Press(Press::PageDown, Kind::Xbox))
        );
        assert_eq!(
            xbox.tick(t + Duration::from_secs(2)),
            None,
            "a trigger does not repeat"
        );
        // PlayStation's: the button and the axis of the same press, read once.
        let l2 = Some(Event::Press(Press::PageUp, Kind::PlayStation));
        let mut ps = Reader::new(Kind::PlayStation, None, None)
            .with_triggers(Some((0, 255)), Some((0, 255)));
        assert_eq!(ps.event(EV_ABS, ABS_Z, 200, t), l2);
        assert_eq!(ps.event(EV_KEY, BTN_TL2, 1, t), None);
        assert_eq!(ps.event(EV_ABS, ABS_Z, 0, t), None, "the button still down");
        assert_eq!(
            ps.event(EV_KEY, BTN_TL2, 0, t),
            Some(Event::Release(Press::PageUp))
        );
        // Nintendo's: buttons only; a right stick on ABS_Z is not a trigger.
        let mut nintendo = Reader::new(Kind::Nintendo, None, None);
        assert_eq!(nintendo.event(EV_ABS, ABS_Z, 32767, t), None);
        assert_eq!(
            nintendo.event(EV_KEY, BTN_TR2, 1, t),
            Some(Event::Press(Press::PageDown, Kind::Nintendo))
        );
    }
}
