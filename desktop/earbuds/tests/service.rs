//! The session service against fake earbuds (lot EB-03): its own `dbus-daemon` as the session bus
//! (never the machine's), candidates given by the test in place of BlueZ, and channels that are
//! pairs of Unix sockets with fake AirPods at the other end. Every device is fictitious.

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod common;

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::{Duration, Instant};

    use earbuds::bluez::Candidate;
    use earbuds::link::{Link, Received};
    use earbuds::playback::Playback;
    use earbuds::service::Wearing;
    use earbuds::{Battery, Mode, aap, bus, service};
    use futures::StreamExt;
    use futures::channel::mpsc;

    use super::common::Bus;

    fn hex(text: &str) -> Vec<u8> {
        text.split_whitespace()
            .map(|b| u8::from_str_radix(b, 16).unwrap())
            .collect()
    }

    /// Fake AirPods: the handshake, a battery and a mode once notifications are asked, a mode
    /// echoed when asked, and what the test puts in `outbox` (the wear). Records what they were
    /// sent; ends when the channel closes.
    fn airpods(link: Link, sent: Arc<Mutex<Vec<Vec<u8>>>>, outbox: Outbox) {
        thread::spawn(move || {
            loop {
                for frame in outbox.lock().unwrap().drain(..) {
                    link.send(&frame).unwrap();
                }
                match link.receive(Duration::from_millis(50)) {
                    Ok(Received::Frame(frame)) => {
                        if frame == aap::HANDSHAKE {
                            link.send(&hex("01 00 04 00 00 00")).unwrap();
                        } else if frame == aap::CAPABILITIES {
                            link.send(&hex("04 00 04 00 2b 00 00")).unwrap();
                        } else if frame == aap::NOTIFICATIONS {
                            link.send(&hex("04 00 04 00 04 00 02 04 01 52 02 01 02 01 4e 01 01"))
                                .unwrap();
                            link.send(&hex("04 00 04 00 09 00 0d 03 00 00 00")).unwrap();
                        } else if frame == aap::KEYS_REQUEST {
                            let mut keys = hex("04 00 04 00 31 00 02 01 00 10 00");
                            keys.extend([0xAA; 16]);
                            keys.extend(hex("04 00 10 00"));
                            keys.extend([0xBB; 16]);
                            link.send(&keys).unwrap();
                        } else if frame.starts_with(&hex("04 00 04 00 09 00 0d")) {
                            link.send(&frame).unwrap();
                        }
                        sent.lock().unwrap().push(frame);
                    }
                    Ok(Received::Closed) | Err(_) => {
                        sent.lock().unwrap().push(b"closed".to_vec());
                        return;
                    }
                    _ => {}
                }
            }
        });
    }

    type Outbox = Arc<Mutex<Vec<Vec<u8>>>>;

    /// What the fake playback was asked: `pause <address>` and `resume <players>`.
    #[derive(Default)]
    struct FakePlayback(Mutex<Vec<String>>);

    impl Playback for FakePlayback {
        fn pause(&self, address: &str) -> Vec<String> {
            self.0.lock().unwrap().push(format!("pause {address}"));
            vec![String::from("org.mpris.MediaPlayer2.fake")]
        }
        fn resume(&self, players: &[String]) {
            self.0
                .lock()
                .unwrap()
                .push(format!("resume {}", players.join(" ")));
        }
    }

    fn wearing(playback: Arc<FakePlayback>, settings: Option<std::path::PathBuf>) -> Wearing {
        Wearing {
            playback,
            settings,
            keys: None,
        }
    }

    fn candidate() -> Candidate {
        Candidate {
            path: "/org/bluez/hci0/dev_A0_B1_C2_D3_E4_F5".into(),
            address: "A0:B1:C2:D3:E4:F5".into(),
            product: Some(0x2027),
        }
    }

    /// Calls `Devices` until `wanted` holds, 5 s at most.
    fn wait_for(
        client: &zbus::Connection,
        wanted: impl Fn(&[bus::Entry]) -> bool,
    ) -> Vec<bus::Entry> {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            // A call that times out on a loaded machine is asked again until the deadline.
            let entries = zbus::block_on(bus::devices(client)).unwrap_or_default();
            if wanted(&entries) || Instant::now() > deadline {
                return entries;
            }
            thread::sleep(Duration::from_millis(50));
        }
    }

    #[test]
    fn earbuds_connected_are_published_and_take_a_mode() {
        let bus = Bus::start("publish");
        let server = bus.connect();
        let client = bus.connect();
        let sent = Arc::new(Mutex::new(Vec::new()));
        let fake = sent.clone();
        let open: service::Opener = Arc::new(move |c: &Candidate| {
            assert_eq!(c.address, "A0:B1:C2:D3:E4:F5");
            let (computer, other) = Link::pair()?;
            airpods(other, fake.clone(), Outbox::default());
            Ok(computer)
        });
        let (found, candidates) = mpsc::unbounded();
        thread::spawn(move || {
            let shared = bus::Shared::default();
            let wear = wearing(Arc::default(), None);
            let _ = zbus::block_on(service::serve(
                &server,
                shared,
                candidates.boxed(),
                open,
                wear,
                futures::stream::pending().boxed(),
            ));
        });
        let mut signals = zbus::block_on(bus::changes(&client)).unwrap();

        found.unbounded_send(vec![candidate()]).unwrap();
        let entries = wait_for(&client, |e| e.first().is_some_and(|e| !e.mode.is_empty()));
        assert_eq!(entries.len(), 1, "{entries:?}");
        let state = entries[0].state();
        assert_eq!(entries[0].family, bus::APPLE);
        assert_eq!(state.batteries.left, Battery::new(82, false));
        assert_eq!(state.batteries.right, Battery::new(78, true));
        assert_eq!(state.mode, Some(Mode::Transparency));
        // A signal came with it.
        assert!(zbus::block_on(signals.next()).is_some());

        // A mode offered goes to the earbuds; the entry follows their answer.
        zbus::block_on(bus::set_mode(
            &client,
            &candidate().path,
            Mode::NoiseCancellation,
        ))
        .unwrap();
        let entries = wait_for(&client, |e| e[0].mode == "noise-cancellation");
        assert_eq!(entries[0].mode, "noise-cancellation");
        // A mode not offered, or a device unknown, is refused.
        assert!(zbus::block_on(bus::set_mode(&client, &candidate().path, Mode::Adaptive)).is_err());
        assert!(zbus::block_on(bus::set_mode(&client, "/nothing", Mode::Off)).is_err());

        // The earbuds leave: the entry goes, the channel closes.
        found.unbounded_send(vec![]).unwrap();
        let entries = wait_for(&client, <[bus::Entry]>::is_empty);
        assert!(entries.is_empty());
        let deadline = Instant::now() + Duration::from_secs(3);
        while !sent.lock().unwrap().contains(&b"closed".to_vec()) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(50));
        }
        let sent = sent.lock().unwrap();
        assert_eq!(sent[0], aap::HANDSHAKE.to_vec());
        assert!(sent.contains(&aap::mode_frame(Mode::NoiseCancellation).to_vec()));
        assert!(!sent.contains(&aap::mode_frame(Mode::Adaptive).to_vec()));
        assert_eq!(sent.last(), Some(&b"closed".to_vec()));
    }

    /// Lot PH-04d: the settings the fake AirPods report are published beside their entry; one
    /// asked goes to them as its frame and is taken at once (no echo), with `Changed`; they go
    /// with the earbuds.
    #[test]
    fn airpods_settings_are_published_and_taken() {
        use earbuds::{Settings, Step};
        let bus = Bus::start("settings");
        let server = bus.connect();
        let client = bus.connect();
        let sent = Arc::new(Mutex::new(Vec::new()));
        let fake = sent.clone();
        let outbox = Outbox::default();
        let to_send = outbox.clone();
        let open: service::Opener = Arc::new(move |_: &Candidate| {
            let (computer, other) = Link::pair()?;
            airpods(other, fake.clone(), to_send.clone());
            Ok(computer)
        });
        let (found, candidates) = mpsc::unbounded();
        thread::spawn(move || {
            let wear = wearing(Arc::default(), None);
            let _ = zbus::block_on(service::serve(
                &server,
                bus::Shared::default(),
                candidates.boxed(),
                open,
                wear,
                futures::stream::pending().boxed(),
            ));
        });
        found.unbounded_send(vec![candidate()]).unwrap();
        wait_for(&client, |e| !e.is_empty());
        let device = candidate().path;
        let settings_when = |wanted: &dyn Fn(&Settings) -> bool| {
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                let all = zbus::block_on(bus::settings(&client)).unwrap_or_default();
                let mine = all.iter().find(|(d, _)| *d == device).map(|(_, s)| *s);
                if mine.as_ref().is_some_and(wanted) || Instant::now() > deadline {
                    return mine;
                }
                thread::sleep(Duration::from_millis(50));
            }
        };
        for frame in [
            "04 00 04 00 09 00 0a 01 00 00 00",
            "04 00 04 00 09 00 17 00 00 00 00",
            "04 00 04 00 09 00 28 01 00 00 00",
            // Out of bounds: refused, nothing published of it.
            "04 00 04 00 09 00 18 07 00 00 00",
        ] {
            outbox.lock().unwrap().push(hex(frame));
        }
        let reported = settings_when(&|s| s.conversation_awareness.is_some()).unwrap();
        assert_eq!(reported.ear_detection, Some(true));
        assert_eq!(reported.press_speed, Some(Step::Default));
        assert_eq!(reported.conversation_awareness, Some(true));
        assert_eq!(reported.hold_duration, None);

        let mut signals = zbus::block_on(bus::changes(&client)).unwrap();
        zbus::block_on(bus::set_setting(
            &client,
            &device,
            bus::keys::EAR_DETECTION,
            0,
        ))
        .unwrap();
        let taken = settings_when(&|s| s.ear_detection == Some(false)).unwrap();
        assert_eq!(taken.ear_detection, Some(false));
        assert!(zbus::block_on(signals.next()).is_some());
        let off = hex("04 00 04 00 09 00 0a 02 00 00 00");
        let deadline = Instant::now() + Duration::from_secs(3);
        while !sent.lock().unwrap().contains(&off) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
        assert!(sent.lock().unwrap().contains(&off));
        // Refused: nothing more sent.
        let before = sent.lock().unwrap().len();
        assert!(
            zbus::block_on(bus::set_setting(
                &client,
                &device,
                bus::keys::PRESS_SPEED,
                9
            ))
            .is_err()
        );
        thread::sleep(Duration::from_millis(300));
        assert_eq!(sent.lock().unwrap().len(), before);

        // The earbuds leave: their settings go with them.
        found.unbounded_send(vec![]).unwrap();
        wait_for(&client, <[bus::Entry]>::is_empty);
        assert!(zbus::block_on(bus::settings(&client)).unwrap().is_empty());
    }

    #[test]
    fn a_channel_that_fails_is_tried_again_later() {
        let bus = Bus::start("retry");
        let server = bus.connect();
        let client = bus.connect();
        let tries = Arc::new(AtomicUsize::new(0));
        let counted = tries.clone();
        let open: service::Opener = Arc::new(move |_: &Candidate| {
            counted.fetch_add(1, Ordering::Relaxed);
            Err(std::io::Error::from(std::io::ErrorKind::ConnectionRefused))
        });
        let (found, candidates) = mpsc::unbounded();
        thread::spawn(move || {
            let shared = bus::Shared::default();
            let wear = wearing(Arc::default(), None);
            let _ = zbus::block_on(service::serve(
                &server,
                shared,
                candidates.boxed(),
                open,
                wear,
                futures::stream::pending().boxed(),
            ));
        });
        found.unbounded_send(vec![candidate()]).unwrap();
        thread::sleep(Duration::from_millis(1000));
        assert_eq!(tries.load(Ordering::Relaxed), 1);
        thread::sleep(Duration::from_millis(1600));
        assert_eq!(tries.load(Ordering::Relaxed), 2);
        // Nothing is published for it, and the service still answers.
        assert!(zbus::block_on(bus::devices(&client)).unwrap().is_empty());
    }

    /// Waits until `asked` holds what the playback was asked, 3 s at most.
    fn asked_of(playback: &FakePlayback, wanted: &[&str]) -> Vec<String> {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let asked = playback.0.lock().unwrap().clone();
            if asked == wanted || Instant::now() > deadline {
                return asked;
            }
            thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn an_earbud_out_pauses_its_players_and_back_resumes_them() {
        let bus = Bus::start("wear");
        let server = bus.connect();
        let client = bus.connect();
        let outbox = Outbox::default();
        let to_send = outbox.clone();
        let open: service::Opener = Arc::new(move |_: &Candidate| {
            let (computer, other) = Link::pair()?;
            airpods(other, Arc::default(), to_send.clone());
            Ok(computer)
        });
        let settings = tempfile_in("wear");
        let keys = tempfile_in("keys").with_extension("d");
        let _ = std::fs::remove_dir_all(&keys);
        let playback = Arc::new(FakePlayback::default());
        let mut wear = wearing(playback.clone(), Some(settings.clone()));
        wear.keys = Some(keys.clone());
        let (found, candidates) = mpsc::unbounded();
        thread::spawn(move || {
            let shared = bus::Shared::default();
            let _ = zbus::block_on(service::serve(
                &server,
                shared,
                candidates.boxed(),
                open,
                wear,
                futures::stream::pending().boxed(),
            ));
        });
        found.unbounded_send(vec![candidate()]).unwrap();
        wait_for(&client, |e| !e.is_empty());
        let send = |frame: &str| outbox.lock().unwrap().push(hex(frame));
        // The pair's key, asked once the channel speaks, kept for the case opening (EB-07a).
        let deadline = Instant::now() + Duration::from_secs(3);
        while earbuds::keys::read(&keys, "A0:B1:C2:D3:E4:F5").is_none() && Instant::now() < deadline
        {
            thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(
            earbuds::keys::read(&keys, "A0:B1:C2:D3:E4:F5"),
            Some([0xAA; 16])
        );
        let _ = std::fs::remove_dir_all(&keys);

        // Both in: nothing. One out: its players paused. Back: resumed.
        send("04 00 04 00 06 00 00 00");
        send("04 00 04 00 06 00 00 01");
        let pause = "pause A0:B1:C2:D3:E4:F5";
        assert_eq!(asked_of(&playback, &[pause]), [pause]);
        send("04 00 04 00 06 00 00 00");
        let resume = "resume org.mpris.MediaPlayer2.fake";
        assert_eq!(asked_of(&playback, &[pause, resume]), [pause, resume]);

        // Switched off in `earbuds.conf`: an earbud out pauses nothing.
        std::fs::write(&settings, "pause-on-removal = off\n").unwrap();
        send("04 00 04 00 06 00 01 00");
        send("04 00 04 00 06 00 00 00");
        thread::sleep(Duration::from_millis(500));
        assert_eq!(playback.0.lock().unwrap().len(), 2);

        // On again; out, then both in the case: nothing resumed.
        std::fs::write(&settings, "pause-on-removal = on\n").unwrap();
        send("04 00 04 00 06 00 00 01");
        send("04 00 04 00 06 00 02 02");
        send("04 00 04 00 06 00 00 00");
        thread::sleep(Duration::from_millis(500));
        assert_eq!(*playback.0.lock().unwrap(), [pause, resume, pause]);
        let _ = std::fs::remove_file(settings);
    }

    /// A settings file of this test's own, absent at first.
    fn tempfile_in(name: &str) -> std::path::PathBuf {
        let path =
            std::env::temp_dir().join(format!("earbuds-test-{name}-{}.conf", std::process::id()));
        let _ = std::fs::remove_file(&path);
        path
    }

    #[test]
    fn without_the_service_there_are_no_earbuds() {
        let bus = Bus::start("absent");
        let client = bus.connect();
        assert!(zbus::block_on(bus::devices(&client)).unwrap().is_empty());
    }

    #[test]
    fn another_familys_reports_are_published_then_removed() {
        let bus = Bus::start("others");
        let server = bus.connect();
        let client = bus.connect();
        let open: service::Opener = Arc::new(|_: &Candidate| Err(std::io::Error::other("no AAP")));
        // Kept for the whole test: the candidates' end would end the service.
        let (_found, candidates) = mpsc::unbounded::<Vec<Candidate>>();
        let (reports, others) = mpsc::unbounded();
        thread::spawn(move || {
            let wear = wearing(Arc::default(), None);
            let _ = zbus::block_on(service::serve(
                &server,
                bus::Shared::default(),
                candidates.boxed(),
                open,
                wear,
                others.boxed(),
            ));
        });
        let mut state = earbuds::model::State::default();
        state.batteries.left = Battery::new(87, false);
        state.batteries.right = Battery::new(65, true);
        let device = String::from("/org/bluez/hci0/dev_11_22_33_44_55_66");
        reports
            .unbounded_send((device.clone(), Some(state)))
            .unwrap();
        let entries = wait_for(&client, |e| !e.is_empty());
        assert_eq!(entries.len(), 1, "{entries:?}");
        assert_eq!(entries[0].family, bus::GOOGLE);
        assert_eq!(entries[0].state().batteries.right, Battery::new(65, true));
        assert!(entries[0].modes.is_empty());
        reports.unbounded_send((device, None)).unwrap();
        assert!(wait_for(&client, |e| e.is_empty()).is_empty());
    }
}
