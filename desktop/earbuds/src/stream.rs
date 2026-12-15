//! Fast Pair's Message Stream on BlueZ (ADR 0073, lot EB-08b): an external profile
//! (`org.bluez.Profile1`, the client role on `fastpair::SERVICE_UUID`, connected by BlueZ when
//! the earbuds connect), and a thread per stream that reads its messages, bounded, and reports
//! the batteries.

use std::collections::HashMap;
use std::io::Read;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use futures::channel::mpsc::UnboundedSender;
use zbus::Connection;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

use crate::fastpair::{self, Message};
use crate::model::State;

/// Where the profile is served on the system bus.
pub const PROFILE: &str = "/org/sherlockos/earbuds/fastpair";
/// How often a stream's thread looks whether it must stop.
const TICK: Duration = Duration::from_millis(500);
/// The most bytes waiting for the end of a message: a header and `fastpair::MAX_DATA`.
const BUFFER: usize = 4 + fastpair::MAX_DATA;

/// What a stream tells the service: a device's state, or its end (`None`).
pub type Report = (String, Option<State>);

/// The profile BlueZ calls.
pub struct Profile {
    pub reports: UnboundedSender<Report>,
    pub stops: std::sync::Mutex<HashMap<String, Arc<AtomicBool>>>,
}

#[zbus::interface(name = "org.bluez.Profile1")]
impl Profile {
    fn release(&self) {
        tracing::info!("BlueZ released Fast Pair's profile");
    }

    fn new_connection(
        &self,
        device: OwnedObjectPath,
        fd: zbus::zvariant::OwnedFd,
        _properties: HashMap<String, OwnedValue>,
    ) {
        let device = device.to_string();
        tracing::info!(%device, "Fast Pair's message stream opened");
        let stop = Arc::new(AtomicBool::new(false));
        if let Ok(mut stops) = self.stops.lock()
            && let Some(old) = stops.insert(device.clone(), stop.clone())
        {
            old.store(true, Ordering::Relaxed);
        }
        let reports = self.reports.clone();
        let fd: OwnedFd = fd.into();
        let thread = std::thread::Builder::new()
            .name(String::from("earbuds-fastpair"))
            .spawn(move || read(&device, UnixStream::from(fd), &stop, &reports));
        if let Err(error) = thread {
            tracing::warn!(%error, "no thread for Fast Pair's message stream");
        }
    }

    fn request_disconnection(&self, device: OwnedObjectPath) {
        if let Ok(mut stops) = self.stops.lock()
            && let Some(stop) = stops.remove(device.as_str())
        {
            stop.store(true, Ordering::Relaxed);
        }
    }
}

/// Reads the stream of `device` until it ends or `stop` is set; each change of the batteries is
/// reported, then the end. The socket is RFCOMM: `UnixStream` only reads it and sets its timeout
/// (`SO_RCVTIMEO`, any socket's), nothing of a Unix socket is used.
pub fn read(
    device: &str,
    mut stream: UnixStream,
    stop: &AtomicBool,
    reports: &UnboundedSender<Report>,
) {
    if let Err(error) = stream.set_read_timeout(Some(TICK)) {
        tracing::warn!(%error, "Fast Pair's message stream without a timeout");
        return;
    }
    let mut buffer: Vec<u8> = Vec::with_capacity(BUFFER);
    let mut chunk = [0u8; BUFFER];
    let mut state = State::default();
    while !stop.load(Ordering::Relaxed) {
        let room = BUFFER - buffer.len();
        match stream.read(&mut chunk[..room]) {
            Ok(0) => break,
            Ok(n) => buffer.extend_from_slice(&chunk[..n]),
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock
                        | std::io::ErrorKind::TimedOut
                        | std::io::ErrorKind::Interrupted
                ) =>
            {
                continue;
            }
            Err(error) => {
                tracing::debug!(%error, "Fast Pair's message stream failed");
                break;
            }
        }
        loop {
            match fastpair::next(&buffer) {
                Ok(Some((message, used))) => {
                    buffer.drain(..used);
                    if let Message::Batteries(batteries) = message
                        && batteries != state.batteries
                    {
                        state.batteries = batteries;
                        let _ = reports.unbounded_send((device.to_owned(), Some(state.clone())));
                    }
                }
                Ok(None) => break,
                Err(reason) => {
                    // Out of step with the messages: the stream is given up.
                    tracing::debug!(?reason, "Fast Pair's message refused");
                    let _ = reports.unbounded_send((device.to_owned(), None));
                    return;
                }
            }
        }
    }
    let _ = reports.unbounded_send((device.to_owned(), None));
}

/// Serves the profile on `system` and registers it with BlueZ: the client role, connected by
/// BlueZ itself when a device offering the service connects.
pub async fn register(system: &Connection, reports: UnboundedSender<Report>) -> zbus::Result<()> {
    system
        .object_server()
        .at(
            PROFILE,
            Profile {
                reports,
                stops: std::sync::Mutex::new(HashMap::new()),
            },
        )
        .await?;
    let mut options: HashMap<&str, Value<'_>> = HashMap::new();
    options.insert("Role", Value::from("client"));
    options.insert("AutoConnect", Value::from(true));
    options.insert("Name", Value::from("Fast Pair Message Stream"));
    system
        .call_method(
            Some("org.bluez"),
            "/org/bluez",
            Some("org.bluez.ProfileManager1"),
            "RegisterProfile",
            &(
                ObjectPath::try_from(PROFILE)?,
                fastpair::SERVICE_UUID,
                options,
            ),
        )
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Battery;
    use futures::StreamExt;
    use std::io::Write;

    #[test]
    fn a_stream_reports_its_batteries_then_its_end() {
        let (computer, mut earbuds) = UnixStream::pair().unwrap();
        let (reports, mut heard) = futures::channel::mpsc::unbounded();
        let stop = Arc::new(AtomicBool::new(false));
        let reader = std::thread::spawn(move || read("/dev/1", computer, &stop, &reports));
        // A model id, then the batteries in two writes, the same batteries again, then the end.
        earbuds
            .write_all(&[0x03, 0x01, 0x00, 0x03, 0x12, 0x34, 0x56, 0x03, 0x03])
            .unwrap();
        earbuds.write_all(&[0x00, 0x03, 0x57, 0x41, 0x7F]).unwrap();
        earbuds
            .write_all(&[0x03, 0x03, 0x00, 0x03, 0x57, 0x41, 0x7F])
            .unwrap();
        drop(earbuds);
        reader.join().unwrap();
        let reports: Vec<Report> = zbus::block_on(heard.by_ref().collect());
        assert_eq!(reports.len(), 2);
        let Some(state) = &reports[0].1 else {
            panic!("no state");
        };
        assert_eq!(state.batteries.left, Battery::new(87, false));
        assert_eq!(state.batteries.case, None);
        assert_eq!(reports[1], (String::from("/dev/1"), None));
    }

    #[test]
    fn a_stream_out_of_step_is_given_up() {
        let (computer, mut earbuds) = UnixStream::pair().unwrap();
        let (reports, heard) = futures::channel::mpsc::unbounded();
        let stop = Arc::new(AtomicBool::new(false));
        let reader = std::thread::spawn(move || read("/dev/1", computer, &stop, &reports));
        earbuds.write_all(&[0x03, 0x03, 0xFF, 0xFF]).unwrap();
        reader.join().unwrap();
        let reports: Vec<Report> = zbus::block_on(heard.collect());
        assert_eq!(reports, vec![(String::from("/dev/1"), None)]);
    }
}
