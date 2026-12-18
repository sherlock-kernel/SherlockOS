//! The calendars' and contacts' worker (lots IC-11, IC-12) against the fake iCloud server: connecting with the
//! app-specific password, the window's events, the cache, offline, a password revoked, « Se
//! déconnecter ». The keyring is in memory; nothing here contacts Apple.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::PathBuf;
    use std::sync::Arc;

    use icloud::fake::{Fake, FakeAccount, Server};
    use icloud::fake_dav::APP_PASSWORD;
    use icloud::ical::Utc;
    use icloud::rrule::{DAY, days_from_civil};
    use icloud_agent::dav::{Ask, CACHE_FILE, Data, State, Worker};
    use icloud_agent::status::{State as Account, Status};
    use icloud_agent::vault::{Memory, Vault};
    use zeroize::Zeroizing;

    /// 18 December 2026 at noon UTC.
    fn now() -> i64 {
        days_from_civil(2026, 12, 18) * DAY + 12 * 3600
    }

    fn signed_in() -> Status {
        Status {
            state: Account::Ready,
            apple_id: "ada@example.org".to_owned(),
            ..Status::default()
        }
    }

    struct Setup {
        server: Server,
        vault: Arc<Memory>,
        cache: PathBuf,
    }

    impl Setup {
        fn new(name: &str) -> Self {
            let cache = std::env::temp_dir().join(format!(
                "icloud-agent-calendars-{name}-{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&cache);
            Self {
                server: Server::start(Fake::new(vec![FakeAccount::ada()])),
                vault: Arc::new(Memory::default()),
                cache,
            }
        }

        fn worker(&self) -> Worker<Arc<Memory>> {
            Worker::new(
                self.server.endpoints(),
                self.vault.clone(),
                "Compte Apple (calendriers et contacts iCloud)".to_owned(),
                Some(self.cache.clone()),
                Arc::new(Utc),
            )
        }
    }

    impl Drop for Setup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.cache);
        }
    }

    fn ask(worker: &mut Worker<Arc<Memory>>, ask: Ask) -> Vec<Data> {
        let mut seen = Vec::new();
        worker.handle(ask, now(), &mut |d| seen.push(d.clone()));
        seen
    }

    fn connect(worker: &mut Worker<Arc<Memory>>, password: &str) -> Vec<Data> {
        ask(worker, Ask::Connect(Zeroizing::new(password.to_owned())))
    }

    fn titles(data: &Data, from: i64, to: i64) -> Vec<String> {
        data.events_between(from, to, &Utc)
            .into_iter()
            .map(|e| e.title)
            .collect()
    }

    #[test]
    fn connecting_reads_the_calendars_and_keeps_the_password_in_the_keyring_only() {
        let setup = Setup::new("connect");
        let mut worker = setup.worker();
        // Before an account, nothing can connect.
        connect(&mut worker, APP_PASSWORD);
        assert_eq!(worker.data().state, State::Off);
        ask(&mut worker, Ask::Account(signed_in()));

        // The account's own password, or anything that is not an app-specific one: refused.
        connect(&mut worker, "correct horse battery staple");
        assert_eq!(worker.data().error, "wrong-password");
        connect(&mut worker, "zzzz-zzzz-zzzz-zzzz");
        assert_eq!(
            (worker.data().state, worker.data().error.as_str()),
            (State::Off, "wrong-password")
        );
        assert!(setup.vault.load().is_none());

        // Pasted with spaces and in capitals: forgiven.
        let seen = connect(&mut worker, " ABCD efgh-ijkl-mnop ");
        assert_eq!(seen[0].state, State::Connecting);
        let data = worker.data().clone();
        assert_eq!(data.state, State::Ready);
        assert_eq!(data.updated, now() as u64);
        let names: Vec<&str> = data.calendars.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["Maison", "Travail"]);
        assert_eq!(data.calendars[1].color, "#FF2968");
        assert_eq!(
            (data.from, data.to),
            (now() - 12 * 3600 - 31 * DAY, now() - 12 * 3600 + 92 * DAY)
        );
        assert_eq!(
            setup.vault.load().as_deref(),
            Some(format!("ada@example.org\n{APP_PASSWORD}").as_bytes())
        );

        // The day's events, then the next days'.
        let today = days_from_civil(2026, 12, 18) * DAY;
        assert_eq!(titles(&data, today, today + DAY), ["Dîner chez Léa"]);
        assert_eq!(
            titles(&data, today + DAY, today + 9 * DAY),
            [
                "Revue du budget",
                "Point d'équipe",
                "Congés",
                "Point d'équipe"
            ]
        );
        let dinner = &data.events_between(today, today + DAY, &Utc)[0];
        assert_eq!(dinner.location, "12 rue des Lilas, Lyon");
        assert_eq!(dinner.calendar, data.calendars[0].id);

        // The cache: the user's alone, without the password.
        let file = setup.cache.join(CACHE_FILE);
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("Dîner chez Léa"));
        assert!(!text.contains(APP_PASSWORD) && !text.contains("abcd"));
    }

    #[test]
    fn the_cache_shows_the_events_offline_then_apple_s_changes_come() {
        let setup = Setup::new("offline");
        {
            let mut worker = setup.worker();
            ask(&mut worker, Ask::Account(signed_in()));
            connect(&mut worker, APP_PASSWORD);
            assert_eq!(worker.data().state, State::Ready);
        }
        // The service starts again, Apple out of reach: nobody listens on the port.
        let gone = Server::start(Fake::new(Vec::new())).base().to_owned();
        let mut offline = Worker::new(
            icloud::Endpoints::local(&gone),
            setup.vault.clone(),
            String::new(),
            Some(setup.cache.clone()),
            Arc::new(Utc),
        );
        ask(&mut offline, Ask::Account(signed_in()));
        assert!(offline.connected());
        let data = offline.data().clone();
        assert_eq!(data.state, State::Offline);
        assert_eq!(data.calendars.len(), 2);
        assert!(!data.events.is_empty());

        // Back online: a new event in « Maison » comes with the calendar's new tag.
        let mut worker = setup.worker();
        ask(&mut worker, Ask::Account(signed_in()));
        assert_eq!(worker.data().state, State::Ready);
        {
            let mut state = setup.server.state();
            let home = &mut state.dav.calendars[0];
            home.ctag += 1;
            home.objects.push((
                "new.ics".to_owned(),
                "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:NEW\r\nDTSTART:20261218T170000Z\r\n\
                 DTEND:20261218T180000Z\r\nSUMMARY:Yoga\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
                    .to_owned(),
            ));
        }
        let reports = |s: &Setup| {
            s.server
                .state()
                .requests
                .iter()
                .filter(|r| r.method == "REPORT")
                .count()
        };
        let before = reports(&setup);
        ask(&mut worker, Ask::Refresh);
        // Only the calendar whose tag changed is read again.
        assert_eq!(reports(&setup), before + 1);
        let today = days_from_civil(2026, 12, 18) * DAY;
        assert_eq!(
            titles(worker.data(), today, today + DAY),
            ["Yoga", "Dîner chez Léa"]
        );
    }

    #[test]
    fn a_revoked_password_and_signing_out_forget_everything() {
        let setup = Setup::new("revoked");
        let mut worker = setup.worker();
        ask(&mut worker, Ask::Account(signed_in()));
        connect(&mut worker, APP_PASSWORD);
        let file = setup.cache.join(CACHE_FILE);
        assert!(file.exists());

        // Apple refusing for a while keeps what is shown.
        setup.server.state().dav.refuse = true;
        ask(&mut worker, Ask::Refresh);
        assert_eq!(
            (worker.data().state, worker.data().error.as_str()),
            (State::Offline, "refused")
        );
        assert!(!worker.data().events.is_empty());
        setup.server.state().dav.refuse = false;

        // Revoked on account.apple.com.
        setup.server.state().dav.password = "other-pass-word-here".to_owned();
        let mut later = setup.worker();
        ask(&mut later, Ask::Account(signed_in()));
        assert_eq!(
            (later.data().state, later.data().error.as_str()),
            (State::Off, "revoked")
        );
        assert!(setup.vault.load().is_none() && !file.exists());
        assert!(later.data().events.is_empty());

        // Connected again, then « Se déconnecter » of the account.
        setup.server.state().dav.password = APP_PASSWORD.to_owned();
        connect(&mut later, APP_PASSWORD);
        assert_eq!(later.data().state, State::Ready);
        ask(&mut later, Ask::Account(Status::default()));
        assert_eq!(*later.data(), Data::default());
        assert!(setup.vault.load().is_none() && !file.exists());
        assert!(!later.connected());

        // « Déconnecter » alone does the same.
        ask(&mut later, Ask::Account(signed_in()));
        connect(&mut later, APP_PASSWORD);
        ask(&mut later, Ask::Disconnect);
        assert!(setup.vault.load().is_none() && !file.exists());
        assert_eq!(later.data().state, State::Off);
    }

    #[test]
    fn another_account_does_not_get_the_first_one_s_password() {
        let setup = Setup::new("other");
        let mut worker = setup.worker();
        ask(&mut worker, Ask::Account(signed_in()));
        connect(&mut worker, APP_PASSWORD);
        let other = Status {
            apple_id: "grace@example.org".to_owned(),
            ..signed_in()
        };
        let mut next = setup.worker();
        ask(&mut next, Ask::Account(other));
        assert!(!next.connected());
        assert!(setup.vault.load().is_none());
        assert_eq!(next.data().state, State::Off);
    }

    #[test]
    fn the_contacts_come_with_the_calendars_and_again_when_their_tag_changes() {
        let setup = Setup::new("contacts");
        let mut worker = setup.worker();
        ask(&mut worker, Ask::Account(signed_in()));
        connect(&mut worker, APP_PASSWORD);
        let names = |w: &Worker<Arc<Memory>>| -> Vec<String> {
            w.data().contacts.iter().map(|c| c.name.clone()).collect()
        };
        // By name; Apple's group « Famille » is not a contact.
        assert_eq!(
            names(&worker),
            ["Grace Hopper", "Léa Martin", "Marc Dubois"]
        );
        assert_eq!(worker.data().contacts[1].phones, ["+33 6 12 34 56 78"]);
        let text = std::fs::read_to_string(setup.cache.join(CACHE_FILE)).unwrap();
        assert!(text.contains("lea.martin@example.org"));

        let multigets = |s: &Setup| {
            s.server
                .state()
                .requests
                .iter()
                .filter(|r| r.method == "REPORT" && r.path.contains("carddav"))
                .count()
        };
        let before = multigets(&setup);
        ask(&mut worker, Ask::Refresh);
        // The same tag: the cards are not read again.
        assert_eq!(multigets(&setup), before);
        {
            let mut state = setup.server.state();
            state.dav.cards_ctag += 1;
            state.dav.cards.push((
                "ada.vcf".to_owned(),
                "BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Ada Lovelace\r\nEMAIL:ada@example.org\r\n\
                 UID:ADA-1\r\nEND:VCARD\r\n"
                    .to_owned(),
            ));
        }
        ask(&mut worker, Ask::Refresh);
        assert_eq!(multigets(&setup), before + 1);
        assert_eq!(
            names(&worker),
            ["Ada Lovelace", "Grace Hopper", "Léa Martin", "Marc Dubois"]
        );
        // « Déconnecter » forgets them with the events.
        ask(&mut worker, Ask::Disconnect);
        assert!(worker.data().contacts.is_empty());
    }
}
