//! Sending to Android devices through Quick Share (ADR 0079, lot AN-14), from the same picker as
//! AirDrop's and KDE Connect's. The devices whose Quick Share is visible are found on the
//! network by their mDNS service (`beacon::Browse`, while the BLE advertisement tells the phones
//! nearby that a device wants to share); the one picked is sent the files by
//! `quick_share::send` on a thread of its own, its four digits, its answer and its progress told
//! to the agent as `Heard`.
//!
//! A phone that does not show the computer (a Galaxy, a phone visible to its contacts only)
//! scans its QR code instead (lot AN-15): it then announces itself with a record of the code's
//! key, the agent recognizes it and sends at once, signed so the phone receives without asking.

use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use quick_share::send::{self, Host};
use quick_share::{Endpoint, Error, Kind, Peer, QrKey};

use crate::controller::Command;

/// How long the device's user is given to accept.
pub const ANSWER_WITHIN: Duration = Duration::from_secs(60);
/// The progress is told at most this often.
const PROGRESS_EVERY: Duration = Duration::from_millis(250);
/// The prefix of a Quick Share device's id in the picker: `quickshare:<mDNS name>`.
pub const PREFIX: &str = "quickshare:";
/// The picker's row that shows the QR code (lot AN-15).
pub const CODE: &str = "quickshare-code";

/// A device found on the network, ready to receive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Its mDNS instance's full name.
    pub id: String,
    /// Empty for a hidden device until the QR code it scanned gives its name.
    pub name: String,
    pub kind: Kind,
    pub address: SocketAddr,
    /// Its endpoint info, where a phone that scanned a QR code says so.
    pub info: Vec<u8>,
}

impl Found {
    /// The device a resolved service is: its name from its TXT `n`, an IPv4 address of it.
    /// None for what is not a Quick Share device that can be sent to: visible, or hidden but
    /// with a QR code's record.
    pub fn of(fullname: &str, n: Option<&str>, addresses: &[IpAddr], port: u16) -> Option<Found> {
        quick_share::endpoint::endpoint_of_service(fullname)?;
        let info = quick_share::endpoint::info_of_txt(n?)?;
        let peer = Peer::from_info(&info)?;
        // A device visible to its contacts only gives no name: only a QR code lets it in.
        let name = match &peer.name {
            Some(name) => owly_session::clean::name(name),
            None if quick_share::qr::record(&info, quick_share::qr::RECORD).is_some() => {
                String::new()
            }
            None => return None,
        };
        if (name.is_empty() && peer.name.is_some()) || port == 0 {
            return None;
        }
        let mut v4: Vec<IpAddr> = addresses.iter().copied().filter(IpAddr::is_ipv4).collect();
        v4.sort();
        let address = SocketAddr::new(*v4.first()?, port);
        Some(Found {
            id: fullname.chars().take(255).collect(),
            name,
            kind: peer.kind,
            address,
            info,
        })
    }
}

/// What a sending thread tells the agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    /// The four digits, to compare with the device's.
    Pin(String),
    Accepted,
    Progress {
        sent: u64,
        total: u64,
    },
    Ended(Outcome),
}

/// How a sending ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Delivered,
    Declined,
    Cancelled,
    Failed,
}

impl Outcome {
    fn of(result: &Result<(), Error>) -> Outcome {
        match result {
            Ok(()) => Outcome::Delivered,
            Err(Error::Declined) => Outcome::Declined,
            Err(Error::Cancelled) => Outcome::Cancelled,
            Err(_) => Outcome::Failed,
        }
    }
}

/// A sending under way: stopped by `cancel`.
#[derive(Debug)]
pub struct Sending {
    cancel: Arc<AtomicBool>,
}

impl Sending {
    /// Sends `files` to `address` as `own`, on a thread, signed with `code` when the device
    /// scanned it; what it says goes to `commands`.
    pub fn start(
        address: SocketAddr,
        own: Endpoint,
        files: Vec<PathBuf>,
        code: Option<QrKey>,
        commands: Sender<Command>,
    ) -> std::io::Result<Sending> {
        let cancel = Arc::new(AtomicBool::new(false));
        let mut link = Link {
            commands,
            cancel: cancel.clone(),
            told: None,
        };
        std::thread::Builder::new()
            .name(String::from("share-nearby-out"))
            .spawn(move || {
                let result = send::send_signed(
                    address,
                    &own,
                    &files,
                    ANSWER_WITHIN,
                    code.as_ref(),
                    &mut link,
                );
                if let Err(error) = &result {
                    tracing::info!(%error, "Quick Share: the sending ended");
                }
                let _ = link
                    .commands
                    .send(Command::NearbySent(Heard::Ended(Outcome::of(&result))));
            })?;
        Ok(Sending { cancel })
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// What the sending thread asks of the agent.
struct Link {
    commands: Sender<Command>,
    cancel: Arc<AtomicBool>,
    told: Option<Instant>,
}

impl Host for Link {
    fn pin(&mut self, pin: &str) {
        let _ = self
            .commands
            .send(Command::NearbySent(Heard::Pin(pin.to_owned())));
    }

    fn accepted(&mut self) {
        let _ = self.commands.send(Command::NearbySent(Heard::Accepted));
    }

    fn progress(&mut self, sent: u64, total: u64) {
        let now = Instant::now();
        if sent < total
            && self
                .told
                .is_some_and(|at| now.saturating_duration_since(at) < PROGRESS_EVERY)
        {
            return;
        }
        self.told = Some(now);
        let _ = self
            .commands
            .send(Command::NearbySent(Heard::Progress { sent, total }));
    }

    fn cancelled(&mut self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_visible_device_is_found_and_a_hidden_one_is_not() {
        let phone = Endpoint::new("Galaxy S24", Kind::Phone);
        let fullname = format!(
            "{}.{}",
            phone.service_name(),
            quick_share::endpoint::SERVICE_TYPE
        );
        let v6: IpAddr = "fe80::1".parse().expect("an address");
        let v4: IpAddr = "192.168.1.20".parse().expect("an address");
        let found = Found::of(&fullname, Some(&phone.txt()), &[v6, v4], 4242).expect("found");
        assert_eq!(found.name, "Galaxy S24");
        assert_eq!(found.kind, Kind::Phone);
        assert_eq!(found.address, SocketAddr::new(v4, 4242));
        // No IPv4, no TXT, another service: nothing.
        assert!(Found::of(&fullname, Some(&phone.txt()), &[v6], 4242).is_none());
        assert!(Found::of(&fullname, None, &[v4], 4242).is_none());
        assert!(Found::of("printer._ipp._tcp.local.", Some(&phone.txt()), &[v4], 631).is_none());
        // Visible to its contacts only: its name hidden, it is not listed.
        let mut hidden = phone.info();
        hidden[0] |= 0x10;
        hidden.truncate(17);
        let n = base64_url(&hidden);
        assert!(Found::of(&fullname, Some(&n), &[v4], 4242).is_none());
        // Unless it scanned a QR code (lot AN-15): kept, its name to come from the code.
        let code = QrKey::new().expect("a code");
        hidden.extend(
            quick_share::qr::record_of_scan(&code.url(), Some("Galaxy")).expect("a record"),
        );
        let found = Found::of(&fullname, Some(&base64_url(&hidden)), &[v4], 4242).expect("kept");
        assert!(found.name.is_empty());
        assert!(code.scanned(&found.info).is_some());
    }

    fn base64_url(bytes: &[u8]) -> String {
        const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        let mut out = String::new();
        for chunk in bytes.chunks(3) {
            let b = [
                chunk[0],
                chunk.get(1).copied().unwrap_or(0),
                chunk.get(2).copied().unwrap_or(0),
            ];
            let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
            for i in 0..=chunk.len() {
                out.push(char::from(ALPHABET[(n >> (18 - 6 * i)) as usize & 63]));
            }
        }
        out
    }
}
