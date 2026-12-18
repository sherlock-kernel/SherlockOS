//! The account's state machine against the fake iCloud server, with the vault in memory.
//! Nothing here contacts Apple, nor the user's keyring.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::{Duration, SystemTime};

    use icloud::fake::{Fake, FakeAccount, Server};
    use icloud_agent::agent::{Agent, Command, Effect, PAUSE};
    use icloud_agent::status::{State, Status};
    use icloud_agent::vault::{Memory, Vault};
    use zeroize::Zeroizing;

    const ADA: &str = "ada@example.org";
    const PASSWORD: &str = "correct horse battery staple";

    fn agent(server: &Server, vault: Arc<Memory>) -> Agent<Arc<Memory>> {
        Agent::new(server.endpoints(), vault, "iCloud".to_owned(), None)
    }

    fn run(agent: &mut Agent<Arc<Memory>>, command: Command) -> (Vec<Status>, Vec<Effect>) {
        let mut seen = Vec::new();
        let effects = agent.handle(command, SystemTime::now(), &mut |s| seen.push(s.clone()));
        seen.push(agent.status().clone());
        (seen, effects)
    }

    fn sign_in(apple_id: &str, password: &str) -> Command {
        Command::SignIn {
            apple_id: apple_id.to_owned(),
            password: Zeroizing::new(password.to_owned()),
        }
    }

    fn code(code: &str) -> Command {
        Command::SendCode {
            code: Zeroizing::new(code.to_owned()),
            phone: 0,
        }
    }

    /// Ada signed in with her iPhone's code.
    fn signed_in(server: &Server, vault: Arc<Memory>) -> Agent<Arc<Memory>> {
        let mut agent = agent(server, vault);
        let (seen, _) = run(&mut agent, sign_in("Ada@Example.org ", PASSWORD));
        assert_eq!(seen[0].state, State::SigningIn);
        let status = agent.status();
        assert_eq!(status.state, State::NeedsCode);
        assert_eq!(status.code_sent, "device");
        assert_eq!(status.phones.len(), 1);
        run(&mut agent, code("123456"));
        agent
    }

    #[test]
    fn a_sign_in_with_a_code_keeps_the_session_and_comes_back_without_one() {
        let server = Server::start(Fake::new(vec![FakeAccount::ada()]));
        let vault = Arc::new(Memory::default());
        let ready = signed_in(&server, vault.clone());
        let status = ready.status();
        assert_eq!(status.state, State::Ready);
        assert_eq!(status.apple_id, ADA);
        assert!(status.drive && status.photos && status.kept);
        assert!(status.phones.is_empty() && status.error.is_empty());
        let kept = String::from_utf8(vault.load().unwrap()).unwrap();
        assert!(!kept.contains(PASSWORD));
        drop(ready);

        // The service again: the kept session, renewed without a password nor a code.
        let pushes = server.state().pushes;
        let mut again = agent(&server, vault.clone());
        assert_eq!(again.status().state, State::Offline);
        assert!(again.has_session());
        let (_, effects) = run(&mut again, Command::Renew);
        assert!(effects.is_empty());
        assert_eq!(again.status().state, State::Ready);
        assert_eq!(server.state().pushes, pushes);
    }

    #[test]
    fn a_wrong_code_then_the_good_one() {
        let server = Server::start(Fake::new(vec![FakeAccount::ada()]));
        let mut agent = agent(&server, Arc::new(Memory::default()));
        run(&mut agent, sign_in(ADA, PASSWORD));
        run(&mut agent, code("000000"));
        assert_eq!(agent.status().state, State::NeedsCode);
        assert_eq!(agent.status().error, "wrong-code");
        run(&mut agent, code("123456"));
        assert_eq!(agent.status().state, State::Ready);
    }

    #[test]
    fn a_text_message_then_its_code() {
        let server = Server::start(Fake::new(vec![FakeAccount::ada()]));
        let mut agent = agent(&server, Arc::new(Memory::default()));
        run(&mut agent, sign_in(ADA, PASSWORD));
        let phone = agent.status().phones[0].0;
        run(&mut agent, Command::SendSms(phone));
        assert_eq!(agent.status().code_sent, format!("sms:{phone}"));
        assert_eq!(server.state().sms.len(), 1);
        agent.handle(
            Command::SendCode {
                code: Zeroizing::new("123456".to_owned()),
                phone,
            },
            SystemTime::now(),
            &mut |_| {},
        );
        assert_eq!(agent.status().state, State::Ready);
    }

    #[test]
    fn a_wrong_password_leaves_the_account_signed_out() {
        let server = Server::start(Fake::new(vec![FakeAccount::ada()]));
        let vault = Arc::new(Memory::default());
        let mut agent = agent(&server, vault.clone());
        run(&mut agent, sign_in(ADA, "wrong"));
        assert_eq!(agent.status().state, State::SignedOut);
        assert_eq!(agent.status().error, "wrong-password");
        assert!(vault.load().is_none());
        // A code without a sign-in under way.
        run(&mut agent, code("123456"));
        assert_eq!(agent.status().error, "not-signing-in");
    }

    #[test]
    fn apple_refusing_pauses_every_call_for_fifteen_minutes() {
        let server = Server::start(Fake::new(vec![FakeAccount::ada()]));
        server.state().refuse = true;
        let mut agent = agent(&server, Arc::new(Memory::default()));
        let now = SystemTime::now();
        agent.handle(sign_in(ADA, PASSWORD), now, &mut |_| {});
        assert_eq!(agent.status().error, "refused");
        let until = agent.status().paused_until;
        let expected = (now + PAUSE)
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        assert_eq!(until, expected);
        // Apple is not asked again before the pause ends.
        server.state().refuse = false;
        let asked = server.state().requests.len();
        agent.handle(
            sign_in(ADA, PASSWORD),
            now + Duration::from_secs(60),
            &mut |_| {},
        );
        assert_eq!(server.state().requests.len(), asked);
        assert_eq!(agent.status().state, State::SignedOut);
        agent.handle(
            sign_in(ADA, PASSWORD),
            now + PAUSE + Duration::from_secs(1),
            &mut |_| {},
        );
        assert_eq!(agent.status().state, State::NeedsCode);
    }

    #[test]
    fn adp_keeps_the_session_and_retry_comes_back_without_the_password() {
        let mut ada = FakeAccount::ada();
        ada.two_factor = false;
        ada.adp = true;
        let server = Server::start(Fake::new(vec![ada]));
        let vault = Arc::new(Memory::default());
        let mut agent = agent(&server, vault.clone());
        run(&mut agent, sign_in(ADA, PASSWORD));
        assert_eq!(agent.status().state, State::Blocked);
        assert_eq!(agent.status().error, "adp");
        assert_eq!(agent.status().apple_id, ADA);
        assert!(vault.load().is_some());

        server.state().account_mut(ADA).unwrap().adp = false;
        run(&mut agent, Command::Retry);
        assert_eq!(agent.status().state, State::Ready);
    }

    #[test]
    fn web_access_off_is_said() {
        let mut ada = FakeAccount::ada();
        ada.two_factor = false;
        ada.web_access = false;
        let server = Server::start(Fake::new(vec![ada]));
        let mut agent = agent(&server, Arc::new(Memory::default()));
        run(&mut agent, sign_in(ADA, PASSWORD));
        assert_eq!(agent.status().state, State::Blocked);
        assert_eq!(agent.status().error, "web-access-off");
    }

    #[test]
    fn a_session_apple_ended_asks_the_password_again_once() {
        let server = Server::start(Fake::new(vec![FakeAccount::ada()]));
        let vault = Arc::new(Memory::default());
        let mut agent = signed_in(&server, vault.clone());
        {
            let mut fake = server.state();
            fake.expire_web_session = true;
            fake.expire_tokens = true;
        }
        let (_, effects) = run(&mut agent, Command::Renew);
        assert_eq!(effects, vec![Effect::NeedsPassword]);
        assert_eq!(agent.status().state, State::NeedsPassword);
        assert_eq!(agent.status().apple_id, ADA);
        // Nothing more is asked until the password comes.
        let (_, effects) = run(&mut agent, Command::Renew);
        assert!(effects.is_empty());

        // The password alone: the trust token spares the code.
        {
            let mut fake = server.state();
            fake.expire_web_session = false;
            fake.expire_tokens = false;
        }
        let pushes = server.state().pushes;
        run(&mut agent, sign_in(ADA, PASSWORD));
        assert_eq!(agent.status().state, State::Ready);
        assert_eq!(server.state().pushes, pushes);
    }

    #[test]
    fn offline_keeps_the_account_and_comes_back() {
        let server = Server::start(Fake::new(vec![FakeAccount::ada()]));
        let vault = Arc::new(Memory::default());
        let ready = signed_in(&server, vault.clone());
        drop(ready);
        drop(server);
        // The address answers nothing now.
        let gone = Server::start(Fake::new(vec![FakeAccount::ada()]));
        let endpoints = gone.endpoints();
        drop(gone);
        let mut agent = Agent::new(endpoints, vault, "iCloud".to_owned(), None);
        run(&mut agent, Command::Renew);
        assert_eq!(agent.status().state, State::Offline);
        assert_eq!(agent.status().apple_id, ADA);
    }

    #[test]
    fn signing_out_forgets_everything() {
        let server = Server::start(Fake::new(vec![FakeAccount::ada()]));
        let vault = Arc::new(Memory::default());
        let cache = std::env::temp_dir().join(format!("icloud-agent-cache-{}", std::process::id()));
        std::fs::create_dir_all(cache.join("ada")).unwrap();
        std::fs::write(cache.join("ada/Notes.txt"), "kept").unwrap();
        let mut agent = Agent::new(
            server.endpoints(),
            vault.clone(),
            "iCloud".to_owned(),
            Some(cache.clone()),
        );
        run(&mut agent, sign_in(ADA, PASSWORD));
        run(&mut agent, code("123456"));
        assert!(vault.load().is_some());

        run(&mut agent, Command::SignOut);
        assert_eq!(*agent.status(), Status::default());
        assert!(vault.load().is_none());
        assert!(!cache.exists());
        assert!(server.state().logged_out);
        // A new sign-in asks the code again: the trust token went with the rest.
        run(&mut agent, sign_in(ADA, PASSWORD));
        assert_eq!(agent.status().state, State::NeedsCode);
    }

    #[test]
    fn a_locked_keyring_keeps_the_session_in_memory() {
        let server = Server::start(Fake::new(vec![FakeAccount::ada()]));
        let vault = Arc::new(Memory::locked());
        let agent = signed_in(&server, vault.clone());
        assert_eq!(agent.status().state, State::Ready);
        assert!(!agent.status().kept);
        assert!(vault.load().is_none());
    }
}
