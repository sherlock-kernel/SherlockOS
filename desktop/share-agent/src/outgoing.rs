//! Sending to an Apple device (ADR 0072, lot AD-06): the radio held for `SEND_BOUND`, the
//! devices nearby found by `owly browse`, the one the user picks sent the files with
//! `owly send`, its progress shown, then the radio given back.
//!
//! The paired Android phones linked now are in the same picker, first (ADR 0079, lot AN-10):
//! picked, the files go to `sherlockos-android`, which sends them over the Wi-Fi and shows the
//! progress itself. When looking for Apple devices would cut the Wi-Fi (a card that cannot do
//! both), the phones, which need it, are shown alone, and « Chercher les appareils Apple » asks
//! for the radio.
//!
//! Android devices whose Quick Share is visible are listed too (ADR 0079, lot AN-14): found on
//! the network while the picker looks, picked, the files go by `nearby_send`, the four digits
//! shown while the device's user answers, then the progress.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use owly_session::card::SEND_BOUND;
use owly_session::event::{Device, Event};
use owly_session::process::{Item, Outcome, Owly, Running, Sending, Step};

use crate::nearby::Beacons;
use crate::nearby_send::{self, Found};

/// How long devices are looked for.
pub const BROWSE: Duration = Duration::from_secs(45);
/// How long `owly send` looks for the device picked before it gives up.
pub const FIND: u64 = 30;
/// `radio up` must be ready within this.
pub const RADIO_READY: Duration = Duration::from_secs(30);
/// The files sent at once, at most.
pub const FILES_MAX: usize = 100;
/// The devices listed, at most.
pub const DEVICES_MAX: usize = 32;
/// How long `owly send` is given to stop.
const SEND_STOP: Duration = Duration::from_secs(2);
const BROWSE_STOP: Duration = Duration::from_secs(2);
const RADIO_STOP: Duration = Duration::from_secs(10);

/// The files that may be sent: absolute paths of regular files, `FILES_MAX` at most, each once.
/// `None` when nothing is left.
pub fn files(given: &[PathBuf]) -> Option<Vec<PathBuf>> {
    let mut kept: Vec<PathBuf> = Vec::new();
    for path in given {
        if kept.len() == FILES_MAX {
            break;
        }
        if path.is_absolute() && path.is_file() && !kept.contains(path) {
            kept.push(path.clone());
        }
    }
    (!kept.is_empty()).then_some(kept)
}

/// The prefix of a phone's id in the picker: `android:<device id>`.
pub const PHONE: &str = "android:";

/// What the sending sheet shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shown {
    /// Looking for devices: the Android phones linked, the Apple devices found, whether it
    /// still looks; `apple`: whether Apple devices can be looked for without the radio yet (the
    /// Wi-Fi would be cut, or there is no card).
    Picker {
        count: usize,
        wifi_cut: bool,
        phones: Vec<Device>,
        devices: Vec<Device>,
        searching: bool,
        apple: Apple,
        /// The Quick Share devices found (lot AN-14), their ids `quickshare:<name>`, and
        /// whether they are looked for at all.
        nearby: Vec<Device>,
        quick: bool,
    },
    /// The QR code a phone scans to receive (lot AN-15), while it looks for the phone.
    Code { count: usize, url: String },
    /// Sending to `name`: whether it accepted, the bytes sent; the four digits a Quick Share
    /// device shows too.
    Progress {
        name: String,
        accepted: bool,
        sent: u64,
        total: u64,
        pin: Option<String>,
    },
}

/// Apple devices in the picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Apple {
    /// Looked for, or looked for already.
    Looked,
    /// Not yet: looking cuts the Wi-Fi the phones need. « Chercher les appareils Apple ».
    Waiting,
    /// No card that can.
    None,
}

/// How a sending ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ended {
    Delivered(String),
    Declined(String),
    Failed,
    /// Cancelled by the user, or the radio never got ready: nothing to say but the Wi-Fi.
    Cancelled,
    /// Handed to `sherlockos-android`, which tells how it goes (lot AN-10).
    Handed,
}

/// A sending under way.
pub struct Outgoing {
    files: Vec<PathBuf>,
    phones: Vec<Device>,
    apple: Apple,
    radio: Option<Running>,
    radio_ready: bool,
    since: Instant,
    browse: Option<Running>,
    browsing_since: Option<Instant>,
    devices: Vec<Device>,
    sending: Option<(Sending, Device)>,
    accepted: bool,
    sent: u64,
    total: u64,
    pub wifi_cut: bool,
    /// Quick Share (lot AN-14): whether it looks, since when, what announces it, the devices
    /// found, the sending to one of them and its four digits.
    quick: bool,
    quick_since: Option<Instant>,
    beacons: Beacons,
    found: Vec<Found>,
    quick_sending: Option<(nearby_send::Sending, Device)>,
    pin: Option<String>,
    /// The QR code shown (lot AN-15), and what it says.
    code: Option<(quick_share::QrKey, String)>,
}

impl Outgoing {
    /// Holds the radio for `SEND_BOUND` when `owly` is given, the phones listed at once.
    pub fn start(
        owly: Option<&Owly>,
        files: Vec<PathBuf>,
        wifi_cut: bool,
        phones: Vec<Device>,
        now: Instant,
    ) -> std::io::Result<Outgoing> {
        let radio = owly.map(|owly| owly.radio(SEND_BOUND)).transpose()?;
        let apple = if radio.is_some() {
            Apple::Looked
        } else {
            Apple::None
        };
        Ok(Outgoing {
            files,
            phones: phones.into_iter().take(DEVICES_MAX).collect(),
            apple,
            radio,
            radio_ready: false,
            since: now,
            browse: None,
            browsing_since: None,
            devices: Vec::new(),
            sending: None,
            accepted: false,
            sent: 0,
            total: 0,
            wifi_cut: wifi_cut && owly.is_some(),
            quick: false,
            quick_since: None,
            beacons: Beacons::default(),
            found: Vec::new(),
            quick_sending: None,
            pin: None,
            code: None,
        })
    }

    /// Shows a QR code for a phone to scan: a new key each time. True when the Quick Share
    /// looking must start again for it.
    pub fn show_code(&mut self) -> bool {
        if self.quick_sending.is_some() || self.sending.is_some() {
            return false;
        }
        match quick_share::QrKey::new() {
            Ok(key) => {
                let url = key.url();
                self.code = Some((key, url));
            }
            Err(_) => {
                tracing::warn!("Quick Share: no key for a QR code");
                return false;
            }
        }
        self.quick_since.is_none()
    }

    /// Back to the list.
    pub fn hide_code(&mut self) {
        self.code = None;
    }

    /// Looks for Quick Share devices for `BROWSE`: the beacons that look and announce go in
    /// what this returns.
    pub fn look_nearby(&mut self, now: Instant) -> Beacons {
        self.beacons.stop();
        self.beacons = Beacons::default();
        self.quick = true;
        self.quick_since = Some(now);
        self.beacons.clone()
    }

    /// Quick Share looked, and is looking no more: « Chercher de nouveau » looks again.
    pub fn quick_ended(&self) -> bool {
        self.quick && self.quick_since.is_none() && self.quick_sending.is_none()
    }

    /// Whether Quick Share devices are looked for now.
    pub fn looking_nearby(&self) -> bool {
        self.quick_since.is_some()
    }

    /// A Quick Share device found, or found again with a new address. `Some` when it is the
    /// phone that scanned the QR code shown: the files go to it at once, its name read.
    pub fn found(&mut self, mut found: Found) -> Option<Found> {
        if self.quick_sending.is_some() || self.sending.is_some() {
            return None;
        }
        if let Some((key, _)) = &self.code {
            match key.scanned(&found.info) {
                Some(quick_share::qr::Scanned::Visible) if !found.name.is_empty() => {
                    return Some(found);
                }
                Some(quick_share::qr::Scanned::Hidden(name)) => {
                    found.name = owly_session::clean::name(&name);
                    return Some(found).filter(|found| !found.name.is_empty());
                }
                _ => {}
            }
        }
        if found.name.is_empty() {
            return None;
        }
        if let Some(kept) = self.found.iter_mut().find(|f| f.id == found.id) {
            *kept = found;
        } else if self.found.len() < DEVICES_MAX {
            self.found.push(found);
        }
        None
    }

    /// The QR code's key, for the sending to the phone that scanned it.
    pub fn take_code(&mut self) -> Option<quick_share::QrKey> {
        self.code.take().map(|(key, _)| key)
    }

    /// A Quick Share device gone from the network.
    pub fn lost(&mut self, id: &str) {
        self.found.retain(|f| f.id != id);
    }

    /// The Quick Share device `id` of the picker (`quickshare:<name>`).
    pub fn nearby(&self, id: &str) -> Option<Found> {
        let id = id.strip_prefix(nearby_send::PREFIX)?;
        self.found.iter().find(|f| f.id == id).cloned()
    }

    /// The files go to `found` through `sending`: the looking stops.
    pub fn sending_nearby(&mut self, sending: nearby_send::Sending, found: &Found) {
        if let Some(browse) = self.browse.take() {
            browse.stop(BROWSE_STOP);
        }
        self.beacons.stop();
        self.quick_since = None;
        self.quick_sending = Some((
            sending,
            Device {
                id: found.id.clone(),
                name: found.name.clone(),
            },
        ));
    }

    /// What the Quick Share sending said; `Some` once it is over.
    pub fn heard(&mut self, heard: nearby_send::Heard) -> Option<Ended> {
        use nearby_send::{Heard, Outcome as Sent};
        let name = self.quick_sending.as_ref()?.1.name.clone();
        match heard {
            Heard::Pin(pin) => self.pin = Some(pin),
            Heard::Accepted => self.accepted = true,
            Heard::Progress { sent, total } => {
                self.accepted = true;
                self.sent = sent;
                self.total = total;
            }
            Heard::Ended(outcome) => {
                return Some(match outcome {
                    Sent::Delivered => Ended::Delivered(name),
                    Sent::Declined => Ended::Declined(name),
                    Sent::Cancelled => Ended::Cancelled,
                    Sent::Failed => Ended::Failed,
                });
            }
        }
        None
    }

    /// Apple devices are not looked for yet: the radio would cut the Wi-Fi the phones need.
    pub fn wait_for_apple(&mut self) {
        if self.radio.is_none() {
            self.apple = Apple::Waiting;
        }
    }

    /// « Chercher les appareils Apple »: the radio held now, the Wi-Fi cut if it must be.
    pub fn look_for_apple(
        &mut self,
        owly: &Owly,
        wifi_cut: bool,
        now: Instant,
    ) -> std::io::Result<()> {
        if self.apple != Apple::Waiting {
            return Ok(());
        }
        self.radio = Some(owly.radio(SEND_BOUND)?);
        self.radio_ready = false;
        self.since = now;
        self.apple = Apple::Looked;
        self.wifi_cut = wifi_cut;
        Ok(())
    }

    /// The phone `id` of the picker (`android:<device id>`): its device id and name.
    pub fn phone(&self, id: &str) -> Option<(String, String)> {
        let device = id.strip_prefix(PHONE)?;
        self.phones
            .iter()
            .find(|p| p.id == device)
            .map(|p| (p.id.clone(), p.name.clone()))
    }

    pub fn shown(&self) -> Shown {
        let sending = self
            .sending
            .as_ref()
            .map(|(_, device)| device)
            .or(self.quick_sending.as_ref().map(|(_, device)| device));
        if let (None, Some((_, url))) = (sending, &self.code) {
            return Shown::Code {
                count: self.files.len(),
                url: url.clone(),
            };
        }
        match sending {
            Some(device) => Shown::Progress {
                name: device.name.clone(),
                accepted: self.accepted,
                sent: self.sent,
                total: self.total,
                pin: self.pin.clone().filter(|_| self.quick_sending.is_some()),
            },
            None => Shown::Picker {
                count: self.files.len(),
                wifi_cut: self.wifi_cut,
                phones: self.phones.clone(),
                devices: self.devices.clone(),
                searching: (self.radio.is_some() && !self.radio_ready)
                    || self.browse.is_some()
                    || self.quick_since.is_some(),
                apple: self.apple,
                nearby: self
                    .found
                    .iter()
                    .map(|f| Device {
                        id: format!("{}{}", nearby_send::PREFIX, f.id),
                        name: f.name.clone(),
                    })
                    .collect(),
                quick: self.quick,
            },
        }
    }

    /// Looks for devices again, once the last look ended.
    pub fn search_again(&mut self, owly: &Owly, now: Instant) {
        if self.radio_ready && self.browse.is_none() && self.sending.is_none() {
            self.start_browse(owly, now);
        }
    }

    fn start_browse(&mut self, owly: &Owly, now: Instant) {
        match owly.browse(BROWSE.as_secs()) {
            Ok(browse) => {
                self.browse = Some(browse);
                self.browsing_since = Some(now);
            }
            Err(error) => tracing::warn!(%error, "owly browse did not start"),
        }
    }

    /// The user picked device `id`: the looking stops, the sending starts.
    pub fn pick(&mut self, owly: &Owly, id: &str) -> Option<Ended> {
        let device = self.devices.iter().find(|d| d.id == id)?.clone();
        if let Some(browse) = self.browse.take() {
            browse.stop(BROWSE_STOP);
        }
        self.beacons.stop();
        self.quick_since = None;
        match owly.send(&device.id, FIND, &self.files) {
            Ok(sending) => {
                self.sending = Some((sending, device));
                None
            }
            Err(error) => {
                tracing::warn!(%error, "owly send did not start");
                Some(Ended::Failed)
            }
        }
    }

    /// Reads the processes; `Some` once it is over.
    pub fn step(&mut self, owly: &Owly, now: Instant) -> Option<Ended> {
        // The phone that scans the code is looked for as long as it is shown.
        if self.code.is_none()
            && self
                .quick_since
                .is_some_and(|since| now.saturating_duration_since(since) >= BROWSE)
        {
            self.beacons.stop();
            self.quick_since = None;
        }
        if let Some(radio) = &self.radio {
            let mut ready = false;
            while let Some(item) = radio.next(Duration::ZERO) {
                match item {
                    Item::Event(Event::Ready) if !self.radio_ready => ready = true,
                    Item::Ended => return Some(Ended::Failed),
                    _ => {}
                }
            }
            if ready {
                self.radio_ready = true;
                self.start_browse(owly, now);
            }
            if !self.radio_ready && now.saturating_duration_since(self.since) >= RADIO_READY {
                return Some(Ended::Failed);
            }
        }
        if let Some(browse) = &self.browse {
            let mut ended = false;
            while let Some(item) = browse.next(Duration::ZERO) {
                match item {
                    Item::Event(Event::Receiver(device)) => {
                        if !self.devices.iter().any(|d| d.id == device.id)
                            && self.devices.len() < DEVICES_MAX
                        {
                            self.devices.push(device);
                        }
                    }
                    Item::Ended => {
                        ended = true;
                        break;
                    }
                    _ => {}
                }
            }
            let late = self.browsing_since.is_some_and(|at| {
                now.saturating_duration_since(at) > BROWSE + Duration::from_secs(5)
            });
            if (ended || late)
                && let Some(browse) = self.browse.take()
            {
                browse.stop(BROWSE_STOP);
            }
        }
        if let Some((sending, device)) = &self.sending {
            while let Some(step) = sending.next(Duration::ZERO) {
                match step {
                    Step::Accepted => self.accepted = true,
                    Step::Progress { sent, total } => {
                        self.accepted = true;
                        self.sent = sent;
                        self.total = total;
                    }
                    Step::Done(outcome) => {
                        let name = device.name.clone();
                        return Some(match outcome {
                            Outcome::Delivered => Ended::Delivered(name),
                            Outcome::Declined => Ended::Declined(name),
                            Outcome::Failed(_) => Ended::Failed,
                        });
                    }
                }
            }
        }
        None
    }

    /// Stops everything: the sending, the looking, then the radio.
    pub fn stop(mut self) {
        if let Some((sending, _)) = self.quick_sending.take() {
            sending.cancel();
        }
        self.beacons.stop();
        if let Some((sending, _)) = self.sending.take() {
            sending.stop(SEND_STOP);
        }
        if let Some(browse) = self.browse.take() {
            browse.stop(BROWSE_STOP);
        }
        if let Some(radio) = self.radio.take() {
            radio.stop(RADIO_STOP);
        }
    }

    pub fn files(&self) -> &[PathBuf] {
        &self.files
    }
}

/// Whether `path` is a file that may be sent.
pub fn sendable(path: &Path) -> bool {
    path.is_absolute() && path.is_file()
}
