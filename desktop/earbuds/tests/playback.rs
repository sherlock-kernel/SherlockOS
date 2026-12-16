//! The pause of wear detection on the path the service takes (lot EB-09): MPRIS on a bus
//! through a blocking connection, PipeWire through `pactl` (a stand-in script here). A player
//! whose stream names no process of its own (a browser in a sandbox) is still paused when the
//! earbuds are the default output, and resumed after.

#[cfg(target_os = "linux")]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod common;

#[cfg(target_os = "linux")]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::sync::{Arc, Mutex};

    use earbuds::playback::{Mpris, Playback};
    use system_services::audio::Pactl;

    use super::common::Bus;

    const NAME: &str = "org.mpris.MediaPlayer2.browser";
    const ADDRESS: &str = "74:77:86:0D:A3:6C";

    struct Player(Arc<Mutex<String>>);

    #[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
    impl Player {
        fn pause(&self) {
            *self.0.lock().unwrap() = String::from("Paused");
        }

        fn play(&self) {
            *self.0.lock().unwrap() = String::from("Playing");
        }

        #[zbus(property)]
        fn playback_status(&self) -> String {
            self.0.lock().unwrap().clone()
        }
    }

    /// `pactl` as PipeWire answers with WirePlumber's names in colons: the earbuds' sink is
    /// the default output, and the browser's stream names a pid of its sandbox.
    fn pactl(dir: &std::path::Path) -> Pactl {
        let script = dir.join("pactl");
        std::fs::write(
            &script,
            "#!/bin/sh\n\
             case \"$*\" in\n\
             'list short sinks') printf '56\\talsa_output.pci.analog-stereo\\tPipeWire\\ts32le\\tIDLE\\n\
             57\\tbluez_output.74:77:86:0D:A3:6C.1\\tPipeWire\\tfloat32le\\tRUNNING\\n' ;;\n\
             'get-default-sink') echo bluez_output.74:77:86:0D:A3:6C.1 ;;\n\
             'list sink-inputs') printf 'Sink Input #70\\n\\tSink: 57\\n\\tProperties:\\n\
             \\t\\tapplication.process.id = \"2\"\\n' ;;\n\
             esac\n",
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
        Pactl {
            program: script.into_os_string(),
        }
    }

    #[test]
    fn a_browser_on_the_default_earbuds_is_paused_then_resumed() {
        let bus = Bus::start("playback");
        let status = Arc::new(Mutex::new(String::from("Playing")));
        let player = bus.connect();
        zbus::block_on(async {
            player
                .object_server()
                .at("/org/mpris/MediaPlayer2", Player(status.clone()))
                .await
                .unwrap();
            system_services::bus::objects_listening(&player)
                .await
                .unwrap();
            player.request_name(NAME).await.unwrap();
        });
        let dir = std::env::temp_dir().join(format!("earbuds-pactl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mpris = Mpris {
            session: zbus::blocking::Connection::from(bus.connect()),
            pactl: pactl(&dir),
        };
        assert_eq!(mpris.pause(ADDRESS), vec![String::from(NAME)]);
        assert_eq!(*status.lock().unwrap(), "Paused");
        mpris.resume(&[String::from(NAME)]);
        assert_eq!(*status.lock().unwrap(), "Playing");
        // Paused by the user meanwhile: not resumed.
        *status.lock().unwrap() = String::from("Stopped");
        mpris.resume(&[String::from(NAME)]);
        assert_eq!(*status.lock().unwrap(), "Stopped");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
