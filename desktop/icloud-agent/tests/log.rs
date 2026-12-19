//! The service's log holds no secret: the password, the code, the Apple ID, the tokens. A test
//! binary of its own: tracing's interest in a call site is cached per process, and the tests
//! running beside it without a subscriber would leave it at « never ».

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::sync::{Arc, Mutex};
    use std::time::SystemTime;

    use icloud::fake::{Fake, FakeAccount, Server};
    use icloud_agent::agent::{Agent, Command};
    use icloud_agent::vault::Memory;
    use zeroize::Zeroizing;

    const ADA: &str = "ada@example.org";
    const PASSWORD: &str = "correct horse battery staple";

    fn run(agent: &mut Agent<Arc<Memory>>, command: Command) {
        agent.handle(command, SystemTime::now(), &mut |_| {});
    }

    fn sign_in(password: &str) -> Command {
        Command::SignIn {
            apple_id: ADA.to_owned(),
            password: Zeroizing::new(password.to_owned()),
        }
    }

    /// What the log received.
    #[derive(Clone, Default)]
    struct Log(Arc<Mutex<Vec<u8>>>);

    impl Write for Log {
        fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(data);
            Ok(data.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn the_log_holds_no_secret() {
        let log = Log::default();
        let writer = log.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_writer(move || writer.clone())
            .finish();
        let server = Server::start(Fake::new(vec![FakeAccount::ada()]));
        let vault = Arc::new(Memory::default());
        tracing::subscriber::with_default(subscriber, || {
            let mut agent = Agent::new(server.endpoints(), vault, "iCloud".to_owned(), None);
            run(&mut agent, sign_in(PASSWORD));
            run(
                &mut agent,
                Command::SendCode {
                    code: Zeroizing::new("123456".to_owned()),
                    phone: 0,
                },
            );
            run(&mut agent, Command::Renew);
            run(&mut agent, sign_in("a wrong password"));
            run(&mut agent, Command::SignOut);
        });
        let written = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
        assert!(written.contains("ready"), "{written}");
        let kept = server.state();
        for secret in [PASSWORD, "a wrong password", "123456", ADA, "ada@"] {
            assert!(!written.contains(secret), "{secret} in {written}");
        }
        for request in &kept.requests {
            for (name, value) in &request.headers {
                let lower = name.to_ascii_lowercase();
                if (lower.contains("token") || lower == "cookie" || lower == "scnt")
                    && value.len() >= 8
                {
                    assert!(!written.contains(value.as_str()), "{name} in the log");
                }
            }
        }
    }

    #[test]
    fn adp_s_approval_logs_no_pcs_cookie() {
        let log = Log::default();
        let writer = log.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_writer(move || writer.clone())
            .finish();
        let server = Server::start(Fake::new(vec![FakeAccount {
            two_factor: false,
            adp: true,
            ..FakeAccount::ada()
        }]));
        tracing::subscriber::with_default(subscriber, || {
            let mut agent = Agent::new(
                server.endpoints(),
                Arc::new(Memory::default()),
                "iCloud".to_owned(),
                None,
            );
            run(&mut agent, sign_in(PASSWORD));
            run(&mut agent, Command::Approve);
            for _ in 0..10 {
                run(&mut agent, Command::Poll);
            }
            assert_eq!(agent.status().state.id(), "ready");
            server.state().consent.expire();
            run(&mut agent, Command::Renew);
            assert_eq!(agent.status().error, "adp-expired");
        });
        let written = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
        assert!(written.contains("approval was given"), "{written}");
        let kept = server.state();
        assert_eq!(kept.consent.given.len(), 0);
        // Every PCS cookie the client sent back, and every one the server gave.
        let mut secrets: Vec<String> = Vec::new();
        for request in &kept.requests {
            for pair in request.header("Cookie").unwrap_or("").split("; ") {
                if let Some((name, value)) = pair.split_once('=')
                    && name.starts_with("X-APPLE-WEBAUTH-PCS-")
                {
                    secrets.push(value.to_owned());
                }
            }
        }
        assert!(!secrets.is_empty());
        for secret in secrets.iter().map(String::as_str).chain([PASSWORD, ADA]) {
            assert!(!written.contains(secret), "{secret} in the log");
        }
        assert!(!written.contains("X-APPLE-WEBAUTH-PCS-Documents="));
    }

    #[test]
    fn the_calendars_log_no_password_and_no_event() {
        use icloud_agent::dav::{Ask, Worker};
        use icloud_agent::status::{State, Status};
        let log = Log::default();
        let writer = log.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_writer(move || writer.clone())
            .finish();
        let server = Server::start(Fake::new(vec![FakeAccount::ada()]));
        let app = icloud::fake_dav::APP_PASSWORD;
        tracing::subscriber::with_default(subscriber, || {
            let mut worker = Worker::new(
                server.endpoints(),
                Arc::new(Memory::default()),
                String::new(),
                None,
                Arc::new(icloud::ical::Utc),
            );
            let now = 1_797_595_200;
            let status = Status {
                state: State::Ready,
                apple_id: ADA.to_owned(),
                ..Status::default()
            };
            worker.handle(Ask::Account(status), now, &mut |_| {});
            for typed in ["abcd-efgh-ijkl-mnoq", app] {
                worker.handle(
                    Ask::Connect(Zeroizing::new(typed.to_owned())),
                    now,
                    &mut |_| {},
                );
            }
            server.state().dav.password = "wxyz-wxyz-wxyz-wxyz".to_owned();
            worker.handle(Ask::Refresh, now, &mut |_| {});
            worker.handle(Ask::Account(Status::default()), now, &mut |_| {});
        });
        let written = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
        assert!(written.contains("calendars connected"), "{written}");
        for secret in [
            app,
            "abcd",
            "mnoq",
            ADA,
            "Dîner",
            "Lilas",
            "Basic",
            "Martin",
            "+33",
            "example.org",
        ] {
            assert!(!written.contains(secret), "{secret} in {written}");
        }
    }
}
