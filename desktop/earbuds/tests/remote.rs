//! The headphones' buttons against a fake BlueZ and a fake media player on a private bus
//! (lot EB-11): the player registered with the adapter, AVRCP's buttons as BlueZ sends them
//! reaching the session's player, its status followed, and the registration made again when
//! BlueZ comes back.

#[allow(clippy::unwrap_used, clippy::expect_used)]
mod common;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use zbus::message::Header;
    use zbus::object_server::SignalEmitter;
    use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

    use super::common::Bus;

    #[derive(Default)]
    struct Seen {
        /// Each registration: the caller, the path, the status and title given.
        registered: Vec<(String, String, String, String)>,
        /// The commands the media player got.
        commands: Vec<String>,
    }

    struct Media(Arc<Mutex<Seen>>);

    #[zbus::interface(name = "org.bluez.Media1")]
    impl Media {
        fn register_player(
            &self,
            path: OwnedObjectPath,
            properties: HashMap<String, OwnedValue>,
            #[zbus(header)] header: Header<'_>,
        ) {
            let status = String::try_from(properties["PlaybackStatus"].try_clone().unwrap())
                .unwrap_or_default();
            let metadata = HashMap::<String, OwnedValue>::try_from(
                properties["Metadata"].try_clone().unwrap(),
            )
            .unwrap();
            let title = metadata
                .get("xesam:title")
                .and_then(|v| String::try_from(v.try_clone().unwrap()).ok())
                .unwrap_or_default();
            assert_eq!(properties["CanGoNext"], OwnedValue::from(true));
            self.0.lock().unwrap().registered.push((
                header.sender().unwrap().to_string(),
                path.to_string(),
                status,
                title,
            ));
        }
    }

    struct Player {
        seen: Arc<Mutex<Seen>>,
        status: String,
    }

    #[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
    impl Player {
        fn next(&self) {
            self.seen.lock().unwrap().commands.push("Next".into());
        }
        fn previous(&self) {
            self.seen.lock().unwrap().commands.push("Previous".into());
        }
        fn play(&self) {
            self.seen.lock().unwrap().commands.push("Play".into());
        }
        fn pause(&self) {
            self.seen.lock().unwrap().commands.push("Pause".into());
        }
        fn play_pause(&self) {
            self.seen.lock().unwrap().commands.push("PlayPause".into());
        }
        #[zbus(property)]
        fn playback_status(&self) -> String {
            self.status.clone()
        }
        #[zbus(property)]
        fn metadata(&self) -> HashMap<String, OwnedValue> {
            let mut metadata = HashMap::new();
            metadata.insert(
                String::from("xesam:title"),
                OwnedValue::try_from(Value::from("Clair de lune")).unwrap(),
            );
            metadata
        }
    }

    fn wait(seen: &Arc<Mutex<Seen>>, done: impl Fn(&Seen) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !done(&seen.lock().unwrap()) {
            assert!(Instant::now() < deadline, "timed out");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn bluez(bus: &Bus, seen: &Arc<Mutex<Seen>>) -> zbus::Connection {
        let bluez = bus.connect();
        zbus::block_on(async {
            let server = bluez.object_server();
            server.at("/", zbus::fdo::ObjectManager).await.unwrap();
            server
                .at("/org/bluez/hci0", Media(seen.clone()))
                .await
                .unwrap();
            bluez.request_name("org.bluez").await.unwrap();
        });
        bluez
    }

    /// What our player says of a property, read as BlueZ reads it.
    fn property(bus: &zbus::Connection, service: &str, name: &str) -> OwnedValue {
        zbus::block_on(async {
            bus.call_method(
                Some(service),
                earbuds::remote::PATH,
                Some("org.freedesktop.DBus.Properties"),
                "Get",
                &("org.mpris.MediaPlayer2.Player", name),
            )
            .await
            .unwrap()
            .body()
            .deserialize::<OwnedValue>()
            .unwrap()
        })
    }

    #[test]
    fn the_buttons_reach_the_sessions_player() {
        let bus = Bus::start("remote");
        let seen = Arc::new(Mutex::new(Seen::default()));
        let fake_bluez = bluez(&bus, &seen);
        let app = bus.connect();
        zbus::block_on(async {
            let player = Player {
                seen: seen.clone(),
                status: String::from("Playing"),
            };
            app.object_server()
                .at("/org/mpris/MediaPlayer2", player)
                .await
                .unwrap();
            app.request_name("org.mpris.MediaPlayer2.fake")
                .await
                .unwrap();
        });
        let system = bus.connect();
        let session = bus.connect();
        std::thread::spawn(move || zbus::block_on(earbuds::remote::run(system, session)));

        // Registered with the adapter, with what plays.
        wait(&seen, |s| !s.registered.is_empty());
        let (service, path, status, title) = seen.lock().unwrap().registered[0].clone();
        assert_eq!(path, earbuds::remote::PATH);
        assert_eq!(status, "Playing");
        assert_eq!(title, "Clair de lune");

        // AirPods: a double press, a triple press, a press while it plays.
        for method in ["Next", "Previous", "Pause", "Play", "PlayPause", "Stop"] {
            zbus::block_on(async {
                fake_bluez
                    .call_method(
                        Some(service.as_str()),
                        earbuds::remote::PATH,
                        Some("org.mpris.MediaPlayer2.Player"),
                        method,
                        &(),
                    )
                    .await
                    .unwrap();
            });
        }
        wait(&seen, |s| s.commands.len() == 6);
        assert_eq!(
            seen.lock().unwrap().commands,
            ["Next", "Previous", "Pause", "Play", "PlayPause", "Pause"]
        );

        // The player pauses: BlueZ hears it, so that the earbuds send « play » next.
        zbus::block_on(async {
            let iface = app
                .object_server()
                .interface::<_, Player>("/org/mpris/MediaPlayer2")
                .await
                .unwrap();
            iface.get_mut().await.status = String::from("Paused");
            let emitter = SignalEmitter::new(&app, "/org/mpris/MediaPlayer2").unwrap();
            iface
                .get()
                .await
                .playback_status_changed(&emitter)
                .await
                .unwrap();
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let status = property(&fake_bluez, &service, "PlaybackStatus");
            if String::try_from(status).unwrap() == "Paused" {
                break;
            }
            assert!(Instant::now() < deadline, "the status was not followed");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(
            property(&fake_bluez, &service, "CanGoNext"),
            OwnedValue::from(true)
        );

        // BlueZ starts again: the player is registered with it again.
        drop(fake_bluez);
        let _again = bluez(&bus, &seen);
        wait(&seen, |s| s.registered.len() == 2);
        assert_eq!(seen.lock().unwrap().registered[1].2, "Paused");
    }

    #[test]
    fn without_a_player_a_button_does_nothing() {
        let bus = Bus::start("remote-alone");
        let seen = Arc::new(Mutex::new(Seen::default()));
        let fake_bluez = bluez(&bus, &seen);
        let system = bus.connect();
        let session = bus.connect();
        std::thread::spawn(move || zbus::block_on(earbuds::remote::run(system, session)));
        wait(&seen, |s| !s.registered.is_empty());
        let (service, _, status, _) = seen.lock().unwrap().registered[0].clone();
        assert_eq!(status, "Stopped");
        // Answered, not an error: BlueZ does not wait for it anyway.
        zbus::block_on(async {
            fake_bluez
                .call_method(
                    Some(service.as_str()),
                    earbuds::remote::PATH,
                    Some("org.mpris.MediaPlayer2.Player"),
                    "Next",
                    &(),
                )
                .await
                .unwrap();
        });
    }
}
