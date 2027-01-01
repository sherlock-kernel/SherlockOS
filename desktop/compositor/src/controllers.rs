//! The game controllers count as an input (lot Q-340). libinput leaves every joystick and
//! gamepad out ("device is a joystick or a gamepad, ignoring"), so a game played with one
//! looked like nobody was there: the screens darkened, the session locked. Their event devices
//! are read here, only to know that somebody uses them: nothing of what they say goes further
//! than `State::controller_input`.
//!
//! - **Read beside the game.** The devices are opened read only and never grabbed (no
//!   `EVIOCGRAB`): the game and Steam get every event as before.
//! - **Which ones.** What udev marks `ID_INPUT_JOYSTICK` on our seat, with at least one button of
//!   a controller (`wanted`): not the motion sensors nor the touchpad that the PlayStation and
//!   Nintendo drivers give as devices of their own. Steam Input's virtual controller is read like
//!   any other: when Steam holds the real one, it is the one that speaks.
//! - **Permission.** logind gives the user of the seat's active session access to the joysticks
//!   (`uaccess`), which is how the games open them. Away from the console they are closed, and
//!   opened again when it comes back.
//! - **Drift.** A button always counts. An axis counts once it has moved by `SHARE` of its run
//!   from where it last counted (`Axis`): a worn stick that trembles or rests off its middle does
//!   not keep the session awake.
//! - **On a thread of its own.** A controller may speak 1000 times a second: the loop hears of it
//!   once every `REST` at most, and the thread sleeps in between.

use std::{
    collections::HashMap,
    fs::File,
    io::{self, ErrorKind, Read},
    os::fd::{AsFd, BorrowedFd, OwnedFd},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use smithay::reexports::{
    calloop::{LoopHandle, RegistrationToken, channel},
    rustix::{
        self,
        event::{EventfdFlags, PollFd, PollFlags, Timespec, eventfd, poll},
        fs::{Mode, OFlags},
        ioctl::{Ioctl, IoctlOutput, Opcode, opcode},
    },
    udev::{Device, Enumerator, EventType, MonitorBuilder, MonitorSocket},
};

use crate::{Error, State};

/// After a use, the controllers are left alone that long: the inactivity counts in seconds.
const REST: Duration = Duration::from_millis(250);
/// After events that are no use (a stick that trembles), that long: the kernel keeps at least
/// 64 events for each reader.
const BREATH: Duration = Duration::from_millis(10);
/// A controller that did not open is tried again that often, `TRIES` times: at the return to the
/// console, logind may give the access a little after the session is active.
const RETRY: Duration = Duration::from_secs(1);
const TRIES: u8 = 5;
/// Controllers read at once, at most.
const MAX_PADS: usize = 32;
/// Hotplug messages read at a time, at most.
const MAX_HOTPLUGS: usize = 256;

/// `struct input_event` on 64-bit Linux: a timeval (16 bytes), type, code, value.
const EVENT: usize = 24;
/// Events per read, and reads per turn of the thread: a device that never stops cannot hold it.
const EVENTS: usize = 64;
const READS: usize = 16;

const EV_SYN: u16 = 0;
const EV_KEY: u16 = 1;
const EV_ABS: u16 = 3;
const SYN_DROPPED: u16 = 3;
/// `INPUT_PROP_ACCELEROMETER`, a motion sensor.
const PROP_ACCELEROMETER: usize = 6;

/// An axis counts once it has moved by one `SHARE`th of its run: a quarter of the way from a
/// stick's middle to its edge, about the dead zone games give a stick.
const SHARE: i64 = 8;

/// The axes of `linux/input-event-codes.h` a hand moves: sticks, triggers, throttle, rudder,
/// wheel, pedals (`ABS_X` to `ABS_BRAKE`) and the crosses (`ABS_HAT0X` to `ABS_HAT3Y`).
fn axes() -> impl Iterator<Item = u16> {
    (0x00..=0x0a).chain(0x10..=0x17)
}

/// A button of a controller: `BTN_JOYSTICK` to `BTN_THUMBR`, the cross as buttons, and the
/// numbered ones of sticks with many.
fn controller_button(code: usize) -> bool {
    matches!(code, 0x120..=0x13f | 0x220..=0x223 | 0x2c0..=0x2e7)
}

/// Bits set in a mask of `/sys/class/input/*/device/` (`capabilities/key`, `properties`): words
/// of 64 bits in hexadecimal, the highest first.
fn bits(mask: &str) -> impl Iterator<Item = usize> {
    mask.split_whitespace()
        .rev()
        // KEY_MAX is 0x2ff.
        .take(0x300 / 64)
        .enumerate()
        .flat_map(|(at, word)| {
            let word = u64::from_str_radix(word, 16).unwrap_or(0);
            (0..64)
                .filter(move |bit| word & (1 << bit) != 0)
                .map(move |bit| at * 64 + bit)
        })
}

/// Whether an event device is a controller to read: marked a joystick by udev, no motion sensor
/// nor touchpad, with a button of a controller among its `keys`.
fn wanted(marked: impl Fn(&str) -> bool, properties: &str, keys: &str) -> bool {
    marked("ID_INPUT_JOYSTICK")
        && !marked("ID_INPUT_ACCELEROMETER")
        && !marked("ID_INPUT_TOUCHPAD")
        && !bits(properties).any(|bit| bit == PROP_ACCELEROMETER)
        && bits(keys).any(controller_button)
}

/// An axis, and where it last counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Axis {
    from: i64,
    /// How far from there counts.
    step: i64,
}

impl Axis {
    /// `None` without a run: the controller does not have it.
    fn new(info: AbsInfo) -> Option<Self> {
        let run = i64::from(info.maximum) - i64::from(info.minimum);
        if run <= 0 {
            return None;
        }
        // What the driver itself calls noise, when it is more; never so much that the whole run
        // would not count.
        let noise = i64::from(info.flat).max(i64::from(info.fuzz));
        Some(Self {
            from: info.value.into(),
            step: (run / SHARE).max(noise).clamp(1, (run / 2).max(1)),
        })
    }

    /// The axis is at `value`: whether somebody moved it.
    fn moved(&mut self, value: i32) -> bool {
        let value = i64::from(value);
        let moved = (value - self.from).abs() >= self.step;
        if moved {
            self.from = value;
        }
        moved
    }
}

/// What the events of one controller say.
#[derive(Debug, Default)]
struct Judge {
    axes: HashMap<u16, Axis>,
}

/// What came out of a controller.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Heard {
    /// Somebody uses it.
    used: bool,
    /// The kernel dropped events: where the axes are must be read again.
    dropped: bool,
}

impl Judge {
    /// Whether an event is a use: a button pressed or let go (not repeated), an axis moved.
    fn used(&mut self, kind: u16, code: u16, value: i32) -> bool {
        match kind {
            EV_KEY => matches!(value, 0 | 1),
            EV_ABS => self.axes.get_mut(&code).is_some_and(|a| a.moved(value)),
            _ => false,
        }
    }

    /// Reads what waits in `source`, a non-blocking event device.
    fn read(&mut self, source: &mut impl Read) -> io::Result<Heard> {
        let mut heard = Heard::default();
        let mut buffer = [0u8; EVENT * EVENTS];
        for _ in 0..READS {
            let length = match source.read(&mut buffer) {
                Ok(0) => return Err(ErrorKind::UnexpectedEof.into()),
                Ok(length) => length,
                Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                Err(err) => return Err(err),
            };
            for event in buffer[..length].as_chunks::<EVENT>().0 {
                let kind = u16::from_ne_bytes([event[16], event[17]]);
                let code = u16::from_ne_bytes([event[18], event[19]]);
                let value = i32::from_ne_bytes([event[20], event[21], event[22], event[23]]);
                heard.dropped |= (kind, code) == (EV_SYN, SYN_DROPPED);
                heard.used |= self.used(kind, code, value);
            }
        }
        Ok(heard)
    }
}

/// `struct input_absinfo`: where an axis is, and its run.
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
struct AbsInfo {
    value: i32,
    minimum: i32,
    maximum: i32,
    fuzz: i32,
    flat: i32,
    resolution: i32,
}

/// `EVIOCGABS(axis)`.
struct GetAbs {
    axis: u8,
    info: AbsInfo,
}

// SAFETY: `EVIOCGABS` is `_IOR('E', 0x40 + axis, struct input_absinfo)`: the kernel writes one
// `struct input_absinfo`, whose layout `AbsInfo` has, at the pointer given, which is the one
// `info` of `self` lives at for the call. Any bytes make a valid `AbsInfo`.
unsafe impl Ioctl for GetAbs {
    type Output = AbsInfo;
    const IS_MUTATING: bool = true;

    fn opcode(&self) -> Opcode {
        opcode::read::<AbsInfo>(b'E', 0x40 + self.axis)
    }

    fn as_ptr(&mut self) -> *mut std::ffi::c_void {
        (&raw mut self.info).cast()
    }

    unsafe fn output_from_ptr(
        _: IoctlOutput,
        info: *mut std::ffi::c_void,
    ) -> rustix::io::Result<AbsInfo> {
        // SAFETY: rustix gives back the pointer of `as_ptr`, aligned, filled by the kernel.
        Ok(unsafe { info.cast::<AbsInfo>().read() })
    }
}

/// Where the axis `code` of an event device is, and its run (empty when it has no such axis).
fn absinfo(device: BorrowedFd<'_>, code: u16) -> Option<AbsInfo> {
    let axis = u8::try_from(code).ok().filter(|code| *code < 0x40)?;
    let request = GetAbs {
        axis,
        info: AbsInfo::default(),
    };
    // SAFETY: `GetAbs` is the request it says (above); on a descriptor that is no event device
    // the kernel answers an error.
    unsafe { rustix::ioctl::ioctl(device, request) }.ok()
}

/// A controller read.
struct Pad {
    file: File,
    judge: Judge,
}

impl Pad {
    fn open(node: &Path) -> io::Result<Self> {
        let flags = OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC | OFlags::NOCTTY;
        let file = File::from(rustix::fs::open(node, flags, Mode::empty())?);
        let axes = axes()
            .filter_map(|code| Some((code, Axis::new(absinfo(file.as_fd(), code)?)?)))
            .collect();
        Ok(Self {
            file,
            judge: Judge { axes },
        })
    }

    /// Reads what waits: whether somebody uses it. An error: it is gone.
    fn read(&mut self) -> io::Result<bool> {
        let heard = self.judge.read(&mut self.file)?;
        let mut used = heard.used;
        if heard.dropped {
            for (code, axis) in &mut self.judge.axes {
                if let Some(info) = absinfo(self.file.as_fd(), *code) {
                    used |= axis.moved(info.value);
                }
            }
        }
        Ok(used)
    }
}

/// What the loop tells the thread.
struct Shared {
    /// Written at each change below.
    wake: OwnedFd,
    /// The session has its console.
    active: AtomicBool,
    stop: AtomicBool,
}

impl Shared {
    fn wake(&self) {
        // Full, it is already awake.
        let _ = rustix::io::write(&self.wake, &1u64.to_ne_bytes());
    }
}

/// The controllers listened to, until dropped.
pub struct Controllers {
    shared: Arc<Shared>,
}

impl Controllers {
    /// Listens to the controllers of `seat`, those plugged in later too: each use reaches
    /// `State::controller_input` through the source given back.
    pub fn listen(
        handle: &LoopHandle<'static, State>,
        seat: String,
    ) -> Result<(Self, RegistrationToken), Error> {
        let (sender, uses) = channel::channel();
        let token = handle
            .insert_source(uses, |event, _, state: &mut State| {
                if let channel::Event::Msg(()) = event {
                    state.controller_input();
                }
            })
            .map_err(|err| err.error)?;
        let fail = |err: io::Error| Error::Session(format!("controllers: {err}"));
        let flags = EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK;
        let started = eventfd(0, flags).map_err(io::Error::from).and_then(|wake| {
            let shared = Arc::new(Shared {
                wake,
                active: AtomicBool::new(true),
                stop: AtomicBool::new(false),
            });
            let theirs = shared.clone();
            std::thread::Builder::new()
                .name("controllers".into())
                .spawn(move || {
                    if let Err(err) = run(&theirs, &seat, || sender.send(()).is_ok()) {
                        tracing::warn!("controllers: {err}: they no longer count as an input");
                    }
                })?;
            Ok(Self { shared })
        });
        match started {
            Ok(controllers) => Ok((controllers, token)),
            Err(err) => {
                handle.remove(token);
                Err(fail(err))
            }
        }
    }

    /// The session has its console, or left it: the controllers are another session's then.
    pub fn set_active(&self, active: bool) {
        self.shared.active.store(active, Ordering::Release);
        self.shared.wake();
    }
}

impl Drop for Controllers {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        self.shared.wake();
    }
}

/// The controllers open, by their event device.
struct Pads {
    seat: String,
    open: HashMap<PathBuf, Pad>,
}

impl Pads {
    /// Opens `device` if it is a controller of the seat not read yet. Returns whether it must be
    /// tried again.
    fn consider(&mut self, device: &Device) -> bool {
        let Some(node) = device
            .devnode()
            .filter(|_| device.sysname().to_string_lossy().starts_with("event"))
        else {
            return false;
        };
        if self.open.contains_key(node) || self.open.len() >= MAX_PADS {
            return false;
        }
        let seat = device.property_value("ID_SEAT");
        if seat.map_or("seat0".into(), |s| s.to_string_lossy()) != self.seat {
            return false;
        }
        let Some(parent) = device.parent() else {
            return false;
        };
        let text = |name: &str| {
            let value = parent.attribute_value(name);
            value
                .map(|v| v.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        let marked = |name: &str| device.property_value(name).is_some_and(|v| v == "1");
        if !wanted(marked, &text("properties"), &text("capabilities/key")) {
            return false;
        }
        match Pad::open(node) {
            Ok(pad) => {
                let (node, name) = (node.to_owned(), text("name"));
                tracing::info!(node = %node.display(), name, "controller: its use counts as an input");
                self.open.insert(node, pad);
                false
            }
            Err(err) => {
                tracing::debug!(node = %node.display(), "controller not opened: {err}");
                true
            }
        }
    }

    /// Opens every controller plugged in. Returns whether one must be tried again.
    fn scan(&mut self) -> io::Result<bool> {
        let mut devices = Enumerator::new()?;
        devices.match_subsystem("input")?;
        devices.match_property("ID_INPUT_JOYSTICK", "1")?;
        let mut again = false;
        for device in devices.scan_devices()? {
            again |= self.consider(&device);
        }
        Ok(again)
    }

    /// The controllers plugged in and out since the last time. Returns whether one must be tried
    /// again.
    fn hotplug(&mut self, monitor: &MonitorSocket, active: bool) -> bool {
        let mut again = false;
        for event in monitor.iter().take(MAX_HOTPLUGS) {
            if event.event_type() == EventType::Remove {
                if let Some(node) = event.devnode() {
                    self.open.remove(node);
                }
            } else if active {
                again |= self.consider(&event);
            }
        }
        again
    }

    /// Reads what waits in the controllers `ready`: whether somebody uses one.
    fn read(&mut self, ready: &[PathBuf]) -> bool {
        let mut used = false;
        for node in ready {
            match self.open.get_mut(node).map(Pad::read) {
                Some(Ok(moved)) => used |= moved,
                Some(Err(err)) => {
                    tracing::debug!(node = %node.display(), "controller gone: {err}");
                    self.open.remove(node);
                }
                None => {}
            }
        }
        used
    }
}

/// Waits until one of `fds` has something to say, or `timeout`. Returns which have.
fn wait(fds: &[BorrowedFd<'_>], timeout: Option<Duration>) -> io::Result<Vec<bool>> {
    let mut polled: Vec<PollFd<'_>> = fds
        .iter()
        .map(|fd| PollFd::from_borrowed_fd(*fd, PollFlags::IN))
        .collect();
    let timeout = timeout.map(|t| Timespec {
        tv_sec: t.as_secs() as i64,
        tv_nsec: t.subsec_nanos().into(),
    });
    match poll(&mut polled, timeout.as_ref()) {
        Ok(_) => Ok(polled.iter().map(|fd| !fd.revents().is_empty()).collect()),
        Err(rustix::io::Errno::INTR) => Ok(vec![false; fds.len()]),
        Err(err) => Err(err.into()),
    }
}

/// The thread: reads the controllers and calls `used` at each use, every `REST` at most, until
/// told to stop or until `used` says nobody listens.
fn run(shared: &Shared, seat: &str, used: impl Fn() -> bool) -> io::Result<()> {
    // Listening first: a controller plugged in during the scan is not missed.
    let monitor = MonitorBuilder::new()?.match_subsystem("input")?.listen()?;
    let mut pads = Pads {
        seat: seat.to_owned(),
        open: HashMap::new(),
    };
    let mut active = false;
    // The next try of a controller that did not open, and how many are left.
    let mut retry: Option<(Instant, u8)> = None;
    // Until then, only the loop is listened to.
    let mut rest: Option<Instant> = None;
    loop {
        if shared.stop.load(Ordering::Acquire) {
            return Ok(());
        }
        let now = Instant::now();
        let mut again = false;
        let was = std::mem::replace(&mut active, shared.active.load(Ordering::Acquire));
        if !active {
            pads.open.clear();
            (retry, rest) = (None, None);
        } else if !was {
            again = pads.scan()?;
        } else if let Some((at, left)) = retry
            && now >= at
        {
            retry = None;
            if pads.scan()? && left > 1 {
                retry = Some((now + RETRY, left - 1));
            }
        }
        rest = rest.filter(|until| *until > now);

        let nodes: Vec<PathBuf> = pads.open.keys().cloned().collect();
        let mut fds = vec![shared.wake.as_fd()];
        if rest.is_none() {
            fds.push(monitor.as_fd());
            fds.extend(nodes.iter().map(|node| pads.open[node].file.as_fd()));
        }
        if again {
            retry = Some((now + RETRY, TRIES));
        }
        let until = rest.or(retry.map(|(at, _)| at));
        let ready = wait(&fds, until.map(|at| at.saturating_duration_since(now)))?;

        if ready[0] {
            // Emptied; what it says is in `shared`.
            let _ = rustix::io::read(&shared.wake, &mut [0u8; 8]);
            continue;
        }
        if rest.is_some() {
            continue;
        }
        if ready[1] && pads.hotplug(&monitor, active) {
            retry = Some((Instant::now() + RETRY, TRIES));
        }
        let speaking: Vec<PathBuf> = nodes
            .into_iter()
            .zip(&ready[2..])
            .filter_map(|(node, ready)| ready.then_some(node))
            .collect();
        if speaking.is_empty() {
            continue;
        }
        let pause = if pads.read(&speaking) {
            if !used() {
                return Ok(());
            }
            REST
        } else {
            BREATH
        };
        rest = Some(Instant::now() + pause);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STICK: AbsInfo = AbsInfo {
        value: 0,
        minimum: -32768,
        maximum: 32767,
        fuzz: 16,
        flat: 128,
        resolution: 0,
    };

    fn event(kind: u16, code: u16, value: i32) -> [u8; EVENT] {
        let mut event = [0u8; EVENT];
        event[16..18].copy_from_slice(&kind.to_ne_bytes());
        event[18..20].copy_from_slice(&code.to_ne_bytes());
        event[20..].copy_from_slice(&value.to_ne_bytes());
        event
    }

    /// An event device with `0` waiting, then nothing more.
    struct Device(Vec<u8>);

    impl Read for Device {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            if self.0.is_empty() {
                return Err(ErrorKind::WouldBlock.into());
            }
            let length = self.0.len().min(buffer.len());
            buffer[..length].copy_from_slice(&self.0[..length]);
            self.0.drain(..length);
            Ok(length)
        }
    }

    fn judge() -> Judge {
        Judge {
            axes: HashMap::from([(0, Axis::new(STICK).unwrap())]),
        }
    }

    fn heard(judge: &mut Judge, events: &[[u8; EVENT]]) -> Heard {
        judge.read(&mut Device(events.concat())).unwrap()
    }

    #[test]
    fn a_button_counts_pressed_and_let_go_but_not_repeated() {
        let mut judge = judge();
        assert!(heard(&mut judge, &[event(EV_KEY, 0x130, 1), event(EV_SYN, 0, 0)]).used);
        assert!(heard(&mut judge, &[event(EV_KEY, 0x130, 0)]).used);
        assert!(!heard(&mut judge, &[event(EV_KEY, 0x130, 2)]).used);
        // Force feedback, a scan code, an axis it does not have.
        let others = [event(0x15, 0, 1), event(4, 4, 9), event(EV_ABS, 0x28, 99)];
        assert!(!heard(&mut judge, &others).used);
        assert_eq!(heard(&mut judge, &[]), Heard::default());
    }

    #[test]
    fn a_stick_that_drifts_or_trembles_does_not_count() {
        // At rest 9 % off its middle, trembling by 3 %, for a long time.
        let info = AbsInfo {
            value: 3000,
            ..STICK
        };
        let mut axis = Axis::new(info).unwrap();
        for i in 0..100_000 {
            assert!(!axis.moved(3000 + (i * 37) % 1000 - 500), "at {i}");
        }
        // Pushed, then let go.
        assert!(axis.moved(20000));
        assert!(!axis.moved(20500));
        assert!(axis.moved(3100));
        assert!(!axis.moved(2500));
    }

    #[test]
    fn a_stick_pushed_slowly_counts() {
        let mut axis = Axis::new(STICK).unwrap();
        let counted = (0..32767).filter(|v| axis.moved(*v)).count();
        assert_eq!(counted, 4, "once every quarter of the way");
    }

    #[test]
    fn triggers_and_crosses_count_and_an_axis_without_a_run_is_left_out() {
        let axis = |minimum, maximum, flat| {
            Axis::new(AbsInfo {
                value: 0,
                minimum,
                maximum,
                flat,
                ..AbsInfo::default()
            })
        };
        let mut trigger = axis(0, 255, 0).unwrap();
        assert!(!trigger.moved(20));
        assert!(trigger.moved(200));
        let mut cross = axis(-1, 1, 0).unwrap();
        assert!(cross.moved(1) && !cross.moved(1) && cross.moved(0));
        assert_eq!(axis(0, 0, 0), None);
        assert_eq!(axis(5, -5, 0), None);
        // A driver that calls everything noise, and the widest run.
        assert!(axis(0, 100, 1000).unwrap().moved(50));
        assert!(axis(i32::MIN, i32::MAX, 0).unwrap().moved(i32::MAX));
    }

    #[test]
    fn a_flood_is_read_by_parts_and_dropped_events_are_told() {
        let mut judge = judge();
        let mut device = Device(event(EV_ABS, 0, 10).repeat(EVENTS * READS + 1));
        assert_eq!(judge.read(&mut device).unwrap(), Heard::default());
        assert_eq!(device.0.len(), EVENT, "the rest waits for the next turn");
        assert!(heard(&mut judge, &[event(EV_SYN, SYN_DROPPED, 0)]).dropped);
        // Unplugged.
        assert!(judge.read(&mut io::empty()).is_err());
    }

    #[test]
    fn the_controllers_are_read_not_their_sensors_nor_the_keyboards() {
        let marked = |names: &'static [&'static str]| move |name: &str| names.contains(&name);
        // An Xbox controller's buttons, from its `capabilities/key`.
        let xbox = "7cdb000000000000 0 0 0 0";
        assert!(wanted(marked(&["ID_INPUT_JOYSTICK"]), "0", xbox));
        // A flight stick: BTN_TRIGGER and on.
        let stick = "ffff00000000 0 0 0 0";
        assert!(wanted(marked(&["ID_INPUT_JOYSTICK"]), "0", stick));
        // A DualSense's motion sensors and touchpad.
        assert!(!wanted(marked(&["ID_INPUT_ACCELEROMETER"]), "40", "0"));
        assert!(!wanted(marked(&["ID_INPUT_JOYSTICK"]), "40", xbox));
        assert!(!wanted(marked(&["ID_INPUT_TOUCHPAD"]), "5", xbox));
        // A sensor marked a joystick, without a button; a mouse; a mask that is none.
        assert!(!wanted(marked(&["ID_INPUT_JOYSTICK"]), "0", "0"));
        assert!(!wanted(marked(&["ID_INPUT_MOUSE"]), "0", "1f0000 0 0 0 0"));
        assert!(!wanted(marked(&["ID_INPUT_JOYSTICK"]), "0", "xyz"));
    }

    #[test]
    fn bits_of_a_mask_count_from_its_last_word() {
        assert_eq!(bits("1 0 5").collect::<Vec<_>>(), [0, 2, 128]);
    }

    /// With a controller, by hand: prints each use, for `CONTROLLER_SECONDS` (20).
    /// `cargo test -p compositor --lib uses_of_the_controllers -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a controller and a hand on it"]
    fn uses_of_the_controllers_plugged_in() {
        let seconds = std::env::var("CONTROLLER_SECONDS").ok();
        let seconds = seconds.and_then(|s| s.parse().ok()).unwrap_or(20);
        let shared = Arc::new(Shared {
            wake: eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK).unwrap(),
            active: AtomicBool::new(true),
            stop: AtomicBool::new(false),
        });
        let (sender, uses) = std::sync::mpsc::channel();
        let theirs = shared.clone();
        let thread = std::thread::spawn(move || {
            run(&theirs, "seat0", || sender.send(Instant::now()).is_ok())
        });
        let start = Instant::now();
        let mut count = 0;
        while let Some(left) = Duration::from_secs(seconds).checked_sub(start.elapsed()) {
            if let Ok(at) = uses.recv_timeout(left) {
                count += 1;
                println!("used at {:.2} s", (at - start).as_secs_f32());
            }
        }
        shared.stop.store(true, Ordering::Release);
        shared.wake();
        thread.join().unwrap().unwrap();
        println!("{count} uses in {seconds} s");
        assert!(count > 0, "no use of a controller");
    }
}
