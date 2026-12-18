//! Sending to an Apple device (ADR 0072, lot AD-06): the radio held for `SEND_BOUND`, the
//! devices nearby found by `owly browse`, the one the user picks sent the files with
//! `owly send`, its progress shown, then the radio given back.
//!
//! The paired Android phones linked now are in the same picker, first (ADR 0079, lot AN-10):
//! picked, the files go to `sherlockos-android`, which sends them over the Wi-Fi and shows the
//! progress itself. When looking for Apple devices would cut the Wi-Fi (a card that cannot do
//! both), the phones, which need it, are shown alone, and « Chercher les appareils Apple » asks
//! for the radio.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use owly_session::card::SEND_BOUND;
use owly_session::event::{Device, Event};
use owly_session::process::{Item, Outcome, Owly, Running, Sending, Step};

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
    },
    /// Sending to `name`: whether it accepted, the bytes sent.
    Progress {
        name: String,
        accepted: bool,
        sent: u64,
        total: u64,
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
        })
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
        match &self.sending {
            Some((_, device)) => Shown::Progress {
                name: device.name.clone(),
                accepted: self.accepted,
                sent: self.sent,
                total: self.total,
            },
            None => Shown::Picker {
                count: self.files.len(),
                wifi_cut: self.wifi_cut,
                phones: self.phones.clone(),
                devices: self.devices.clone(),
                searching: (self.radio.is_some() && !self.radio_ready) || self.browse.is_some(),
                apple: self.apple,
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
