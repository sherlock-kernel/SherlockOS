//! What plays, against fake MPRIS players on a private bus started by the test (its own
//! `dbus-daemon`, nothing of the user's session): a player that appears, its track that changes,
//! play and pause, a jump in the track, two players and the one shown, a player that quits, and
//! its window raised (lot D-79). And players that behave as browsers do: no `Position` in their
//! signals, the track's length given after the track (lot D-79h).

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::io::{BufRead, BufReader};
    use std::path::PathBuf;
    use std::process::{Child, Command, Stdio};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc::Receiver;
    use std::time::{Duration, Instant};

    use bar::media::dbus::{self as media, Action};
    use bar::media::{Event, Players, Status};
    use iced::futures::StreamExt;
    use zbus::object_server::SignalEmitter;
    use zbus::zvariant::{ObjectPath, OwnedValue, Value};

    const PATH: &str = "/org/mpris/MediaPlayer2";

    /// A private bus: its own `dbus-daemon`, socket in a folder of its own, killed on drop.
    struct Bus {
        daemon: Child,
        address: String,
        dir: PathBuf,
    }

    impl Bus {
        fn start(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("bar-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let config = dir.join("bus.conf");
            std::fs::write(
                &config,
                format!(
                    "<busconfig><type>session</type><listen>unix:dir={}</listen>\
                     <auth>EXTERNAL</auth><policy context=\"default\">\
                     <allow send_destination=\"*\" eavesdrop=\"true\"/><allow eavesdrop=\"true\"/>\
                     <allow own=\"*\"/></policy></busconfig>",
                    dir.display()
                ),
            )
            .unwrap();
            let mut daemon = Command::new("dbus-daemon")
                .arg(format!("--config-file={}", config.display()))
                .args(["--nofork", "--print-address"])
                .stdout(Stdio::piped())
                .spawn()
                .expect("dbus-daemon (package dbus-daemon) is needed by these tests");
            let mut address = String::new();
            let stdout = daemon.stdout.take().unwrap();
            BufReader::new(stdout).read_line(&mut address).unwrap();
            Self {
                daemon,
                address: address.trim().to_owned(),
                dir,
            }
        }

        fn connect(&self) -> zbus::Connection {
            zbus::block_on(async {
                zbus::connection::Builder::address(self.address.as_str())
                    .unwrap()
                    .build()
                    .await
                    .unwrap()
            })
        }

        /// A fake player under `org.mpris.MediaPlayer2.<name>`, playing or paused.
        fn player(&self, name: &str, playing: bool, raised: Arc<AtomicUsize>) -> zbus::Connection {
            let root = Root {
                identity: format!("Lecteur {name}"),
                raised,
            };
            let player = Fake {
                playing,
                track: 1,
                title: String::from("Premier titre"),
                position: 0,
            };
            zbus::block_on(async {
                zbus::connection::Builder::address(self.address.as_str())
                    .unwrap()
                    .name(format!("org.mpris.MediaPlayer2.{name}"))
                    .unwrap()
                    .serve_at(PATH, root)
                    .unwrap()
                    .serve_at(PATH, player)
                    .unwrap()
                    .build()
                    .await
                    .unwrap()
            })
        }
    }

    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.daemon.kill();
            let _ = self.daemon.wait();
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// The application side of a fake player.
    struct Root {
        identity: String,
        raised: Arc<AtomicUsize>,
    }

    #[zbus::interface(name = "org.mpris.MediaPlayer2")]
    impl Root {
        #[zbus(property)]
        fn identity(&self) -> String {
            self.identity.clone()
        }

        #[zbus(property)]
        fn desktop_entry(&self) -> String {
            String::from("lecteur")
        }

        #[zbus(property)]
        fn can_raise(&self) -> bool {
            true
        }

        fn raise(&self) {
            self.raised.fetch_add(1, Ordering::SeqCst);
        }
    }

    /// What a fake player plays: a track of 3 minutes, numbered.
    struct Fake {
        playing: bool,
        track: u32,
        title: String,
        position: i64,
    }

    impl Fake {
        fn track_id(&self) -> String {
            format!("/org/sherlockos/track/{}", self.track)
        }
    }

    #[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
    impl Fake {
        #[zbus(property)]
        fn playback_status(&self) -> String {
            String::from(if self.playing { "Playing" } else { "Paused" })
        }

        #[zbus(property)]
        fn metadata(&self) -> HashMap<String, OwnedValue> {
            let owned = |value: Value<'_>| OwnedValue::try_from(value).unwrap();
            let id = ObjectPath::try_from(self.track_id()).unwrap();
            HashMap::from([
                (String::from("mpris:trackid"), owned(Value::from(id))),
                (
                    String::from("xesam:title"),
                    owned(Value::from(self.title.as_str())),
                ),
                (
                    String::from("xesam:artist"),
                    owned(Value::from(vec!["Une artiste"])),
                ),
                (
                    String::from("mpris:length"),
                    owned(Value::from(180_000_000i64)),
                ),
            ])
        }

        #[zbus(property)]
        fn position(&self) -> i64 {
            self.position
        }

        #[zbus(property)]
        fn rate(&self) -> f64 {
            1.0
        }

        #[zbus(property)]
        fn can_go_next(&self) -> bool {
            true
        }

        #[zbus(property)]
        fn can_go_previous(&self) -> bool {
            false
        }

        #[zbus(property)]
        fn can_play(&self) -> bool {
            true
        }

        #[zbus(property)]
        fn can_pause(&self) -> bool {
            true
        }

        #[zbus(property)]
        fn can_seek(&self) -> bool {
            true
        }

        #[zbus(property)]
        fn can_control(&self) -> bool {
            true
        }

        async fn play_pause(
            &mut self,
            #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        ) -> zbus::fdo::Result<()> {
            self.playing = !self.playing;
            self.playback_status_changed(&emitter).await?;
            Ok(())
        }

        async fn next(
            &mut self,
            #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        ) -> zbus::fdo::Result<()> {
            self.track += 1;
            self.title = format!("Titre {}", self.track);
            self.position = 0;
            self.metadata_changed(&emitter).await?;
            Ok(())
        }

        async fn set_position(
            &mut self,
            track: ObjectPath<'_>,
            position: i64,
            #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        ) -> zbus::fdo::Result<()> {
            if track.as_str() == self.track_id() {
                self.position = position;
                Self::seeked(&emitter, position).await?;
            }
            Ok(())
        }

        #[zbus(signal)]
        async fn seeked(emitter: &SignalEmitter<'_>, position: i64) -> zbus::Result<()>;
    }

    /// A player as browsers make one (Firefox, Chromium): `Position` is never in a signal, and
    /// the track's length comes after the track, with `Metadata` changed (Chromium) or without a
    /// word (Firefox).
    struct Browser {
        playing: bool,
        /// `mpris:length`, in µs, once the page gave it.
        length: Option<i64>,
        position: i64,
    }

    #[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
    impl Browser {
        #[zbus(property)]
        fn playback_status(&self) -> String {
            String::from(if self.playing { "Playing" } else { "Paused" })
        }

        #[zbus(property)]
        fn metadata(&self) -> HashMap<String, OwnedValue> {
            let owned = |value: Value<'_>| OwnedValue::try_from(value).unwrap();
            let mut metadata = HashMap::from([
                (
                    String::from("mpris:trackid"),
                    owned(Value::from(
                        ObjectPath::try_from("/org/mpris/MediaPlayer2/firefox").unwrap(),
                    )),
                ),
                (String::from("xesam:title"), owned(Value::from("Une vidéo"))),
                (
                    String::from("xesam:url"),
                    owned(Value::from("https://www.youtube.com/watch?v=exemple")),
                ),
            ]);
            if let Some(length) = self.length {
                metadata.insert(String::from("mpris:length"), owned(Value::from(length)));
            }
            metadata
        }

        #[zbus(property(emits_changed_signal = "false"))]
        fn position(&self) -> i64 {
            self.position
        }

        #[zbus(property)]
        fn rate(&self) -> f64 {
            1.0
        }

        #[zbus(property)]
        fn can_seek(&self) -> bool {
            true
        }

        #[zbus(property)]
        fn can_control(&self) -> bool {
            true
        }

        #[zbus(property)]
        fn can_play(&self) -> bool {
            true
        }

        #[zbus(property)]
        fn can_pause(&self) -> bool {
            true
        }

        /// Only `PlaybackStatus` is said: the position moved without a word.
        async fn play_pause(
            &mut self,
            #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        ) -> zbus::fdo::Result<()> {
            self.playing = !self.playing;
            self.playback_status_changed(&emitter).await?;
            Ok(())
        }
    }

    impl Bus {
        /// A browser's player under `org.mpris.MediaPlayer2.<name>`, its track without a length.
        fn browser(&self, name: &str, playing: bool, position: i64) -> zbus::Connection {
            let root = Root {
                identity: format!("Navigateur {name}"),
                raised: Arc::new(AtomicUsize::new(0)),
            };
            let player = Browser {
                playing,
                length: None,
                position,
            };
            zbus::block_on(async {
                zbus::connection::Builder::address(self.address.as_str())
                    .unwrap()
                    .name(format!("org.mpris.MediaPlayer2.{name}"))
                    .unwrap()
                    .serve_at(PATH, root)
                    .unwrap()
                    .serve_at(PATH, player)
                    .unwrap()
                    .build()
                    .await
                    .unwrap()
            })
        }
    }

    /// Runs `change` on the browser's player served by `served`.
    fn in_browser(served: &zbus::Connection, change: impl FnOnce(&mut Browser)) {
        zbus::block_on(async {
            let server = served.object_server();
            let browser = server.interface::<_, Browser>(PATH).await.unwrap();
            change(&mut *browser.get_mut().await);
        });
    }

    /// What the bar learns of the players on `client`, through a channel.
    fn events(client: &zbus::Connection) -> Receiver<Event> {
        let stream = zbus::block_on(media::follow(client.clone())).unwrap();
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            zbus::block_on(async move {
                let mut stream = stream;
                while let Some(event) = stream.next().await {
                    if sender.send(event).is_err() {
                        return;
                    }
                }
            });
        });
        receiver
    }

    /// Takes the events in until `done` holds, 5 s at most; returns those taken.
    fn until(
        events: &Receiver<Event>,
        players: &mut Players,
        done: impl Fn(&Players) -> bool,
    ) -> Vec<Event> {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut seen = Vec::new();
        while !done(players) {
            let left = deadline.saturating_duration_since(Instant::now());
            let event = events
                .recv_timeout(left)
                .unwrap_or_else(|_| panic!("nothing came; seen: {seen:?}"));
            players.apply(event.clone(), Instant::now());
            seen.push(event);
        }
        seen
    }

    fn send(client: &zbus::Connection, player: &str, action: Action) {
        zbus::block_on(media::send(client, player, action)).unwrap();
    }

    const A: &str = "org.mpris.MediaPlayer2.alpha";
    const B: &str = "org.mpris.MediaPlayer2.beta";

    #[test]
    fn players_appear_change_play_seek_and_quit() {
        let bus = Bus::start("media");
        let client = bus.connect();
        let events = events(&client);
        let mut players = Players::default();
        let raised = Arc::new(AtomicUsize::new(0));

        // A player appears, playing: all it says is read.
        let alpha = bus.player("alpha", true, raised.clone());
        until(&events, &mut players, |p| p.get(A).is_some());
        let shown = players.shown().unwrap();
        assert_eq!(shown.bus, A);
        assert_eq!(shown.name(), "Lecteur alpha");
        assert_eq!(shown.desktop_entry.as_deref(), Some("lecteur"));
        assert_eq!(shown.status, Status::Playing);
        assert_eq!(shown.track.title, "Premier titre");
        assert_eq!(shown.track.subtitle().as_deref(), Some("Une artiste"));
        assert_eq!(shown.track.length, Some(Duration::from_secs(180)));
        assert!(shown.can.next && !shown.can.previous && shown.can.raise && shown.seekable());
        assert_eq!(shown.pid, Some(std::process::id()));

        // Its track changes: told by PropertiesChanged.
        send(&client, A, Action::Next);
        until(&events, &mut players, |p| {
            p.get(A).is_some_and(|a| a.track.title == "Titre 2")
        });

        // Paused, then a jump in the track: Seeked.
        send(&client, A, Action::PlayPause);
        until(&events, &mut players, |p| {
            p.get(A).is_some_and(|a| a.status == Status::Paused)
        });
        let id = players.get(A).unwrap().track.id.clone();
        assert_eq!(id.as_deref(), Some("/org/sherlockos/track/2"));
        let to = Duration::from_secs(42);
        send(
            &client,
            A,
            Action::Seek {
                id,
                to,
                from: Duration::ZERO,
            },
        );
        let seen = until(&events, &mut players, |p| {
            p.get(A)
                .is_some_and(|a| a.position_at(Instant::now()) == to)
        });
        assert!(seen.contains(&Event::Seeked(A.into(), to)), "{seen:?}");

        // A second player, paused: the first one stays shown, paused too, being first by name.
        let beta = bus.player("beta", false, raised.clone());
        until(&events, &mut players, |p| p.get(B).is_some());
        assert_eq!(players.visible().count(), 2);
        assert_eq!(players.shown().unwrap().bus, A);
        // It starts playing: it is shown.
        send(&client, B, Action::PlayPause);
        until(&events, &mut players, |p| {
            p.shown().is_some_and(|s| s.bus == B)
        });

        // Its window is asked for.
        send(&client, B, Action::Raise);
        assert_eq!(raised.load(Ordering::SeqCst), 1);

        // It quits: the first one is shown again; then the first quits too.
        drop(beta);
        until(&events, &mut players, |p| p.get(B).is_none());
        assert_eq!(players.shown().unwrap().bus, A);
        zbus::block_on(alpha.release_name(A)).unwrap();
        until(&events, &mut players, |p| !p.any());
        drop(alpha);
    }

    #[test]
    fn players_there_before_the_bar_are_read_at_once() {
        let bus = Bus::start("media-before");
        let raised = Arc::new(AtomicUsize::new(0));
        let _alpha = bus.player("alpha", false, raised.clone());
        // `playerctld` repeats another player: never shown.
        let _proxy = bus.player("playerctld", true, raised);
        let client = bus.connect();
        let events = events(&client);
        let mut players = Players::default();
        until(&events, &mut players, |p| p.get(A).is_some());
        assert_eq!(players.visible().count(), 1);
        let alpha = players.get(A).unwrap();
        assert_eq!(alpha.status, Status::Paused);
        // The position read again, as when the card opens.
        let read = zbus::block_on(media::position(&client, A));
        assert_eq!(read, Some(Duration::ZERO));
        assert!(events.recv_timeout(Duration::from_millis(300)).is_err());
    }

    const FIREFOX: &str = "org.mpris.MediaPlayer2.firefox";
    const CHROMIUM: &str = "org.mpris.MediaPlayer2.chromium";

    /// Close enough to `want`: the position counted in the bar moves with the test's own time.
    fn near(at: Duration, want: Duration) -> bool {
        at >= want && at < want + Duration::from_secs(2)
    }

    #[test]
    fn a_browser_s_length_and_position_are_read_though_never_signalled() {
        let bus = Bus::start("media-browsers");
        let client = bus.connect();
        let events = events(&client);
        let mut players = Players::default();

        // Firefox plays a video 30 s in, its length not known yet: no progress to show.
        let firefox = bus.browser("firefox", true, 30_000_000);
        until(&events, &mut players, |p| p.get(FIREFOX).is_some());
        let shown = players.shown().unwrap();
        assert_eq!(shown.track.length, None);
        assert!(near(
            shown.position_at(Instant::now()),
            Duration::from_secs(30)
        ));
        // The page gives the length; Firefox says nothing. The card reads the player again
        // every few seconds while it plays: the length is there, the progress shows.
        in_browser(&firefox, |b| {
            b.length = Some(212_000_000);
            b.position = 33_000_000;
        });
        for event in zbus::block_on(media::resync_on(&client, vec![FIREFOX.into()])) {
            players.apply(event, Instant::now());
        }
        let shown = players.get(FIREFOX).unwrap();
        assert_eq!(shown.track.length, Some(Duration::from_secs(212)));
        assert!(near(
            shown.position_at(Instant::now()),
            Duration::from_secs(33)
        ));
        assert!(shown.seekable());

        // Chromium, paused, gives the length later with `Metadata` changed: heard at once.
        let chromium = bus.browser("chromium", false, 0);
        until(&events, &mut players, |p| p.get(CHROMIUM).is_some());
        in_browser(&chromium, |b| b.length = Some(95_000_000));
        zbus::block_on(async {
            let server = chromium.object_server();
            let browser = server.interface::<_, Browser>(PATH).await.unwrap();
            browser
                .get()
                .await
                .metadata_changed(browser.signal_emitter())
                .await
                .unwrap();
        });
        until(&events, &mut players, |p| {
            p.get(CHROMIUM).is_some_and(|c| c.track.length.is_some())
        });
        // It moved to 75 s without a word, then plays: only `PlaybackStatus` is signalled,
        // and the position is read with it.
        in_browser(&chromium, |b| b.position = 75_000_000);
        send(&client, CHROMIUM, Action::PlayPause);
        until(&events, &mut players, |p| {
            p.get(CHROMIUM).is_some_and(|c| {
                c.status == Status::Playing
                    && near(c.position_at(Instant::now()), Duration::from_secs(75))
            })
        });
        assert_eq!(players.shown().unwrap().bus, CHROMIUM);
        drop(chromium);
        drop(firefox);
    }
}
