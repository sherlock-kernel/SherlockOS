//! The notification before the lock against a fake notification daemon on a private bus: urgent,
//! with « Annuler », its click heard, and withdrawn.

#[cfg(test)]
mod common;

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::mpsc;
    use std::sync::{Arc, Mutex, PoisonError};
    use std::time::Duration;

    use dynamic_lock::notice::{Desktop, Notifier};
    use zbus::object_server::SignalEmitter;
    use zbus::zvariant::OwnedValue;

    use crate::common::Bus;

    const PATH: &str = "/org/freedesktop/Notifications";

    /// A notification asked: summary, body, actions, urgency, replaced id.
    type Asked = (String, String, Vec<String>, Option<u8>, u32);

    #[derive(Debug, Default)]
    struct Got {
        shown: Vec<Asked>,
        closed: Vec<u32>,
    }

    struct Daemon(Arc<Mutex<Got>>);

    #[zbus::interface(name = "org.freedesktop.Notifications")]
    impl Daemon {
        #[allow(clippy::too_many_arguments)]
        fn notify(
            &self,
            _app: String,
            replaces: u32,
            _icon: String,
            summary: String,
            body: String,
            actions: Vec<String>,
            hints: HashMap<String, OwnedValue>,
            _expire: i32,
        ) -> u32 {
            let urgency = hints.get("urgency").and_then(|v| u8::try_from(v).ok());
            let mut got = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            got.shown.push((summary, body, actions, urgency, replaces));
            41
        }

        fn close_notification(&self, id: u32) {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .closed
                .push(id);
        }

        #[zbus(signal)]
        async fn action_invoked(
            emitter: &SignalEmitter<'_>,
            id: u32,
            key: &str,
        ) -> zbus::Result<()>;
    }

    #[test]
    fn urgent_with_cancel_its_click_heard_then_withdrawn() {
        sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
        let mut bus = Bus::start("notice");
        let got = Arc::new(Mutex::new(Got::default()));
        let daemon = zbus::blocking::connection::Builder::address(bus.address.as_str())
            .unwrap()
            .name("org.freedesktop.Notifications")
            .unwrap()
            .serve_at(PATH, Daemon(got.clone()))
            .unwrap()
            .build()
            .unwrap();
        bus.served.push(daemon.clone());
        let (sender, heard) = mpsc::channel();
        let mut notice = Desktop::new(bus.connect_blocking(), sender, "cancel");
        // The listener has to be there before the click.
        std::thread::sleep(Duration::from_millis(300));
        notice.show(10);
        {
            let got = got.lock().unwrap_or_else(PoisonError::into_inner);
            let (summary, body, actions, urgency, replaces) = &got.shown[0];
            assert_eq!(summary, "Ton téléphone s'est éloigné");
            assert_eq!(body, "La session se verrouille dans 10 s.");
            assert_eq!(actions, &["cancel", "Annuler"]);
            assert_eq!(*urgency, Some(2));
            assert_eq!(*replaces, 0);
        }
        let server = daemon.object_server();
        let served = server.interface::<_, Daemon>(PATH).unwrap();
        // Another notification's click, then the default action of this one: not « Annuler ».
        zbus::block_on(Daemon::action_invoked(served.signal_emitter(), 7, "cancel")).unwrap();
        zbus::block_on(Daemon::action_invoked(
            served.signal_emitter(),
            41,
            "default",
        ))
        .unwrap();
        zbus::block_on(Daemon::action_invoked(
            served.signal_emitter(),
            41,
            "cancel",
        ))
        .unwrap();
        assert_eq!(heard.recv_timeout(Duration::from_secs(5)), Ok("cancel"));
        assert!(heard.recv_timeout(Duration::from_millis(300)).is_err());
        notice.withdraw();
        notice.withdraw();
        let got = got.lock().unwrap_or_else(PoisonError::into_inner);
        assert_eq!(got.closed, [41]);
    }
}
