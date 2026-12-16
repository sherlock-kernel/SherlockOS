//! owly-session against a fake `owly` (`tests/fixtures/fake-owly`): no radio, no network. What
//! only a real card and an Apple device can confirm is in `docs/apple-devices.md`.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    use owly_session::process::{Failure, Stopped};
    use owly_session::{Availability, Event, Item, Mode, Outcome, Owly, Step, Unable};

    const SOON: Duration = Duration::from_secs(5);

    /// A folder of its own for each test, and the fake command reading it.
    struct Fake {
        dir: PathBuf,
        owly: Owly,
    }

    impl Fake {
        fn new() -> Fake {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
                "fake-owly-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            // A wrapper that gives the fake this test's folder: the tests run side by side.
            let script = dir.join("owly");
            fs::write(
                &script,
                format!(
                    "#!/bin/sh\nFAKE_OWLY_DIR='{}' exec '{}' \"$@\"\n",
                    dir.display(),
                    Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("tests/fixtures/fake-owly")
                        .display()
                ),
            )
            .unwrap();
            let mut permissions = fs::metadata(&script).unwrap().permissions();
            std::os::unix::fs::PermissionsExt::set_mode(&mut permissions, 0o755);
            fs::set_permissions(&script, permissions).unwrap();
            Fake {
                owly: Owly::new(&script),
                dir,
            }
        }

        fn write(&self, name: &str, text: &str) {
            // Every line ends: `read` in the fake skips a last line without its end.
            fs::write(self.dir.join(name), format!("{text}\n")).unwrap();
        }

        fn log(&self) -> String {
            fs::read_to_string(self.dir.join("log")).unwrap_or_default()
        }

        /// Waits until the log holds `text`.
        fn logged(&self, text: &str) -> bool {
            let until = Instant::now() + SOON;
            while Instant::now() < until {
                if self.log().contains(text) {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            false
        }
    }

    #[test]
    fn the_doctor_says_whether_the_card_can() {
        let fake = Fake::new();
        fake.write(
            "doctor.json",
            r#"{"station":"wlan0","driver":"mt7921e","device":"14c3:7961","mode":"exclusive","channel":44,"hardware":true,"missing":[]}"#,
        );
        let report = fake.owly.doctor(SOON);
        assert_eq!(report.availability, Availability::Ready(Mode::Exclusive));
        assert_eq!(report.device.as_deref(), Some("14c3:7961"));

        // A report with something missing comes with a failing status: it is read all the same.
        fake.write(
            "doctor.json",
            r#"{"hardware":true,"mode":"shared","missing":[{"id":"radio","say":"Wi-Fi is turned off on this computer."}]}"#,
        );
        fake.write("doctor.status", "1");
        let report = fake.owly.doctor(SOON);
        assert_eq!(report.availability, Availability::Unable(Unable::WifiOff));
    }

    #[test]
    fn a_doctor_that_hangs_or_is_missing_means_no_feature() {
        let fake = Fake::new();
        fake.write("doctor.json", "{}");
        fake.write("doctor.hang", "");
        let started = Instant::now();
        let report = fake.owly.doctor(Duration::from_millis(500));
        assert_eq!(report.availability, Availability::Unable(Unable::Service));
        assert!(started.elapsed() < Duration::from_secs(3), "bounded wait");

        let missing = Owly::new("/nonexistent/owly").doctor(SOON);
        assert_eq!(missing.availability, Availability::Unable(Unable::Service));
    }

    #[test]
    fn the_radio_is_held_then_given_back_on_stop() {
        let fake = Fake::new();
        let radio = fake.owly.radio(Duration::from_secs(360)).unwrap();
        radio.ready(SOON).unwrap();
        assert!(fake.log().contains("radio up --json --for 360"));
        assert_eq!(radio.stop(SOON), Stopped::Exited);
        assert!(fake.logged("restored"), "SIGTERM runs the restoration");
    }

    #[test]
    fn each_line_wakes_the_reader_at_once() {
        let fake = Fake::new();
        let woken = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = woken.clone();
        let owly = fake.owly.clone().with_wake(move || {
            count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        });
        let radio = owly.radio(Duration::from_secs(360)).unwrap();
        radio.ready(SOON).unwrap();
        // The wake comes right after the item is handed over.
        let until = Instant::now() + SOON;
        while woken.load(std::sync::atomic::Ordering::SeqCst) == 0 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(
            woken.load(std::sync::atomic::Ordering::SeqCst) >= 1,
            "« ready » woke it"
        );
        assert_eq!(radio.stop(SOON), Stopped::Exited);
    }

    #[test]
    fn a_radio_that_never_gets_ready_fails_in_time_and_is_stopped() {
        let fake = Fake::new();
        fake.write("radio.late", "");
        let radio = fake.owly.radio(Duration::from_secs(60)).unwrap();
        let started = Instant::now();
        assert!(matches!(
            radio.ready(Duration::from_millis(300)),
            Err(Failure::Late("radio"))
        ));
        assert!(started.elapsed() < Duration::from_secs(2));
        drop(radio);
        assert!(fake.logged("restored"), "a dropped radio is stopped");
    }

    #[test]
    fn the_radio_dies_with_the_thread_that_started_it() {
        let fake = Fake::new();
        let owly = fake.owly.clone();
        std::thread::spawn(move || {
            let radio = owly.radio(Duration::from_secs(60)).unwrap();
            radio.ready(SOON).unwrap();
            // As if the agent were killed: nothing stops it but the kernel.
            std::mem::forget(radio);
        })
        .join()
        .unwrap();
        assert!(fake.logged("restored"), "PR_SET_PDEATHSIG sent SIGTERM");
    }

    #[test]
    fn a_receiver_reports_requests_and_takes_answers() {
        let fake = Fake::new();
        fake.write(
            "receive.jsonl",
            &[
                r#"{"event":"request","id":7,"sender":"Example iPhone","items":["photo.jpg"],"timeout":15,"icon":"Zm9v"}"#,
                "answer",
                "not json",
                r#"{"event":"discovered","id":1}"#,
                r#"{"event":"received","id":7,"paths":["/tmp/photo.jpg"]}"#,
                r#"{"event":"request","id":9,"sender":"Mac","items":["a.pdf"],"timeout":15}"#,
                r#"{"event":"withdrawn","id":9}"#,
                r#"{"event":"failed","id":10,"reason":"connection reset"}"#,
            ]
            .join("\n"),
        );
        let mut receiver = fake
            .owly
            .receive(Path::new("/tmp/Téléchargements"), "-Ordinateur de test")
            .unwrap();
        receiver.ready(SOON).unwrap();
        let log = fake.log();
        assert!(log.contains("--dir=/tmp/Téléchargements"), "{log}");
        assert!(
            log.contains("--name=-Ordinateur de test"),
            "a name is one argument: {log}"
        );

        let Some(Item::Event(Event::Request(request))) = receiver.next(SOON) else {
            panic!("no request");
        };
        assert_eq!((request.id, request.sender.as_str()), (7, "Example iPhone"));
        assert_eq!(request.icon.as_deref(), Some(&b"foo"[..]));
        receiver.answer(7, true).unwrap();
        assert!(fake.logged(r#"answer {"id":7,"accept":true}"#));

        assert_eq!(receiver.next(SOON), Some(Item::Malformed), "not JSON");
        assert_eq!(
            receiver.next(SOON),
            Some(Item::Event(Event::Received {
                id: 7,
                paths: vec![PathBuf::from("/tmp/photo.jpg")]
            }))
        );
        assert!(matches!(
            receiver.next(SOON),
            Some(Item::Event(Event::Request(_)))
        ));
        assert_eq!(
            receiver.next(SOON),
            Some(Item::Event(Event::Withdrawn { id: 9 }))
        );
        assert!(matches!(
            receiver.next(SOON),
            Some(Item::Event(Event::Failed { id: 10, .. }))
        ));

        receiver.answer(9, false).unwrap();
        receiver.close_input();
        assert!(fake.logged(r#"answer {"id":9,"accept":false}"#));
        assert!(
            fake.logged("receive input closed"),
            "the end of its input stops it"
        );
        assert_eq!(receiver.next(SOON), Some(Item::Ended));
    }

    #[test]
    fn a_receiver_whose_output_stays_open_is_stopped_in_time() {
        let fake = Fake::new();
        fake.write("receive.jsonl", "hold\nsleep 20\n");
        let receiver = fake.owly.receive(Path::new("/tmp"), "test").unwrap();
        receiver.ready(SOON).unwrap();
        let started = Instant::now();
        let stopped = receiver.stop(Duration::from_millis(500));
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "never waits on its output"
        );
        assert!(matches!(stopped, Stopped::Exited | Stopped::Killed));
    }

    #[test]
    fn browse_lists_the_devices_that_answer() {
        let fake = Fake::new();
        fake.write(
            "browse.jsonl",
            &[
                r#"{"event":"receiver","id":"0123456789ab","name":"Example iPhone","address":"[fe80::1%4]:8770"}"#,
                r#"{"event":"receiver","id":"","name":"odd"}"#,
                r#"{"event":"receiver","id":"ba9876543210","name":"Example\u202eMac"}"#,
            ]
            .join("\n"),
        );
        let browse = fake.owly.browse(45).unwrap();
        let mut names = Vec::new();
        while let Some(item) = browse.next(SOON) {
            match item {
                Item::Event(Event::Receiver(device)) => names.push((device.id, device.name)),
                Item::Ended => break,
                _ => {}
            }
        }
        assert!(fake.log().contains("browse --json --seconds 45"));
        assert_eq!(
            names,
            [
                ("0123456789ab".to_owned(), "Example iPhone".to_owned()),
                ("ba9876543210".to_owned(), "ExampleMac".to_owned())
            ]
        );
    }

    fn send(fake: &Fake, err: &str, out: &str) -> Vec<Step> {
        fake.write("send.err", err);
        fake.write("send.out", out);
        let files = [PathBuf::from("/tmp/a b.png"), PathBuf::from("-c.png")];
        let sending = fake.owly.send("0123456789ab", 30, &files).unwrap();
        let mut steps = Vec::new();
        while let Some(step) = sending.next(SOON) {
            let done = matches!(step, Step::Done(_));
            steps.push(step);
            if done {
                break;
            }
        }
        steps
    }

    #[test]
    fn sending_reports_its_progress_and_outcome() {
        let fake = Fake::new();
        let steps = send(
            &fake,
            "looking for a receiver for 30 s...\\nsending to x\\naccepted\\n\\r100 / 400 bytes\\r400 / 400 bytes\\n",
            "delivered\n",
        );
        assert_eq!(
            steps,
            [
                Step::Accepted,
                Step::Progress {
                    sent: 100,
                    total: 400
                },
                Step::Progress {
                    sent: 400,
                    total: 400
                },
                Step::Done(Outcome::Delivered)
            ]
        );
        let log = fake.log();
        assert!(
            log.contains("send --seconds 30 --to=0123456789ab -- /tmp/a b.png -c.png"),
            "files after --: {log}"
        );
    }

    #[test]
    fn a_refused_or_failed_send_says_so() {
        let fake = Fake::new();
        assert_eq!(
            send(&fake, "", "declined\n").last(),
            Some(&Step::Done(Outcome::Declined))
        );
        assert_eq!(
            send(&fake, "", "failed: no receiver answered\n").last(),
            Some(&Step::Done(Outcome::Failed("no receiver answered".into())))
        );
        assert_eq!(
            send(&fake, "", "").last(),
            Some(&Step::Done(Outcome::Failed(String::new()))),
            "no outcome is a failure"
        );
    }
}
