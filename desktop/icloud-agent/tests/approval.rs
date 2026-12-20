//! ADP's approval in the service (lot IC-10) against the fake iCloud server, with the vault in
//! memory: asked, awaited, approved, given up, expired and asked again; iCloud Drive's calls
//! that meet the approval's end. Nothing here contacts Apple, nor the user's keyring.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::mpsc;
    use std::time::{Duration, Instant, SystemTime};

    use icloud::drive::ROOT;
    use icloud::fake::{Answer, Fake, FakeAccount, Server};
    use icloud::{Approval, Client, Error};
    use icloud_agent::agent::{APPROVAL, Agent, Command};
    use icloud_agent::drive::remote::Remote;
    use icloud_agent::status::{State, Status};
    use icloud_agent::vault::{Memory, Vault};
    use zeroize::Zeroizing;

    const ADA: &str = "ada@example.org";
    const PASSWORD: &str = "correct horse battery staple";

    fn server() -> Server {
        Server::start(Fake::new(vec![FakeAccount {
            two_factor: false,
            adp: true,
            ..FakeAccount::ada()
        }]))
    }

    fn run_at(agent: &mut Agent<Arc<Memory>>, command: Command, now: SystemTime) -> Vec<Status> {
        let mut seen = Vec::new();
        agent.handle(command, now, &mut |s| seen.push(s.clone()));
        seen.push(agent.status().clone());
        seen
    }

    fn run(agent: &mut Agent<Arc<Memory>>, command: Command) -> Vec<Status> {
        run_at(agent, command, SystemTime::now())
    }

    /// Ada signed in, ADP on: blocked, the session kept.
    fn blocked(server: &Server, vault: Arc<Memory>) -> Agent<Arc<Memory>> {
        let mut agent = Agent::new(server.endpoints(), vault, "iCloud".to_owned(), None);
        run(
            &mut agent,
            Command::SignIn {
                apple_id: ADA.to_owned(),
                password: Zeroizing::new(PASSWORD.to_owned()),
            },
        );
        assert_eq!(agent.status().state, State::Blocked);
        assert_eq!(agent.status().error, "adp");
        agent
    }

    /// Polls until the account leaves `approving`, at most `rounds` times.
    fn poll(agent: &mut Agent<Arc<Memory>>, rounds: usize) {
        for _ in 0..rounds {
            if agent.status().state != State::Approving {
                return;
            }
            run(agent, Command::Poll);
        }
    }

    #[test]
    fn the_approval_is_asked_awaited_then_the_account_is_ready() {
        let server = server();
        let vault = Arc::new(Memory::default());
        let mut agent = blocked(&server, vault.clone());
        // Only ADP's block takes it; a poll out of an approval asks nothing.
        let asked = server.state().requests.len();
        run(&mut agent, Command::Poll);
        assert_eq!(server.state().requests.len(), asked);

        let seen = run(&mut agent, Command::Approve);
        // « Approuve la demande sur ton iPhone… » before Apple answers.
        assert_eq!(seen[0].state, State::Approving);
        assert!(seen[0].error.is_empty());
        assert_eq!(agent.status().state, State::Approving);
        assert_eq!(server.state().consent.notifications, 1);
        // A renewal meanwhile changes nothing: the polls say more.
        run(&mut agent, Command::Renew);
        assert_eq!(agent.status().state, State::Approving);
        // Asked twice, the request goes once.
        run(&mut agent, Command::Approve);
        assert_eq!(server.state().consent.notifications, 1);

        poll(&mut agent, 10);
        let status = agent.status();
        assert_eq!(status.state, State::Ready);
        assert!(status.error.is_empty() && status.drive && status.photos);
        // The cookies are kept with the session, in the vault only.
        let kept = String::from_utf8(vault.load().unwrap()).unwrap();
        assert!(kept.contains("X-APPLE-WEBAUTH-PCS-Documents"));
        assert!(kept.contains("X-APPLE-WEBAUTH-PCS-Photos"));

        // The service again: the kept session comes back without asking the iPhone.
        drop(agent);
        let mut again = Agent::new(server.endpoints(), vault, "iCloud".to_owned(), None);
        run(&mut again, Command::Renew);
        assert_eq!(again.status().state, State::Ready);
        assert_eq!(server.state().consent.notifications, 1);
    }

    #[test]
    fn no_answer_in_time_is_said_and_the_approval_can_be_asked_again() {
        for answer in [Answer::Refuse, Answer::Ignore] {
            let server = server();
            server.state().consent.answer = answer;
            let mut agent = blocked(&server, Arc::new(Memory::default()));
            let start = SystemTime::now();
            run_at(&mut agent, Command::Approve, start);
            // The user answers on the iPhone (or not) meanwhile.
            for seconds in [5, 10] {
                run_at(
                    &mut agent,
                    Command::Poll,
                    start + Duration::from_secs(seconds),
                );
                assert_eq!(agent.status().state, State::Approving);
            }
            run_at(&mut agent, Command::Poll, start + APPROVAL);
            assert_eq!(agent.status().state, State::Blocked);
            assert_eq!(agent.status().error, "adp-denied");
            // « Demander l'approbation sur l'iPhone » once more: a new request after a refusal;
            // the first one, still on the iPhone, approved meanwhile otherwise.
            server.state().consent.answer = Answer::Approve;
            run(&mut agent, Command::Approve);
            let sent = server.state().consent.notifications;
            assert_eq!(sent, if answer == Answer::Refuse { 2 } else { 1 });
            poll(&mut agent, 10);
            assert_eq!(agent.status().state, State::Ready);
        }
    }

    #[test]
    fn no_trusted_device_to_ask_is_denied_at_once() {
        let server = server();
        server.state().consent.can_notify = false;
        let mut agent = blocked(&server, Arc::new(Memory::default()));
        run(&mut agent, Command::Approve);
        assert_eq!(agent.status().state, State::Blocked);
        assert_eq!(agent.status().error, "adp-denied");
        // « Réessayer » finds ADP still on.
        run(&mut agent, Command::Retry);
        assert_eq!(agent.status().error, "adp");
    }

    #[test]
    fn an_approval_apple_ended_is_said_at_the_renewal_and_asked_again() {
        let server = server();
        let mut agent = blocked(&server, Arc::new(Memory::default()));
        run(&mut agent, Command::Approve);
        poll(&mut agent, 10);
        assert_eq!(agent.status().state, State::Ready);

        server.state().consent.expire();
        run(&mut agent, Command::Renew);
        assert_eq!(agent.status().state, State::Blocked);
        assert_eq!(agent.status().error, "adp-expired");
        assert_eq!(agent.status().apple_id, ADA);

        run(&mut agent, Command::Approve);
        assert_eq!(agent.status().state, State::Approving);
        poll(&mut agent, 10);
        assert_eq!(agent.status().state, State::Ready);
        assert_eq!(server.state().consent.notifications, 2);
    }

    #[test]
    fn adp_turned_off_meanwhile_is_ready_and_sign_out_ends_the_approval() {
        let server = server();
        let mut agent = blocked(&server, Arc::new(Memory::default()));
        run(&mut agent, Command::Approve);
        server.state().account_mut(ADA).unwrap().adp = false;
        run(&mut agent, Command::Poll);
        assert_eq!(agent.status().state, State::Ready);

        let server = self::server();
        let mut agent = blocked(&server, Arc::new(Memory::default()));
        run(&mut agent, Command::Approve);
        run(&mut agent, Command::SignOut);
        assert_eq!(*agent.status(), Status::default());
        let asked = server.state().requests.len();
        run(&mut agent, Command::Poll);
        assert_eq!(server.state().requests.len(), asked);
    }

    /// A client of Ada's, approved.
    fn approved(server: &Server) -> Client {
        let mut client = Client::new(server.endpoints(), None).unwrap();
        assert_eq!(client.sign_in(ADA, PASSWORD), Err(Error::Adp));
        let mut approval = client.ask_approval().unwrap();
        for _ in 0..10 {
            if approval == Approval::Approved {
                break;
            }
            approval = client.poll_approval().unwrap();
        }
        assert_eq!(approval, Approval::Approved);
        client.resume().unwrap();
        client
    }

    #[test]
    fn a_drive_call_without_the_cookies_asks_the_renewal() {
        let server = server();
        let client = approved(&server);
        let (hints, hinted) = mpsc::channel::<()>();
        let hints = std::sync::Mutex::new(hints);
        let remote = Remote::new(
            server.endpoints(),
            Box::new(move || {
                let _ = hints.lock().unwrap().send(());
            }),
        );
        remote.set_session(Some(client.session().clone()));
        remote.set_online(true);
        assert!(remote.call(|c| c.list(ROOT)).is_ok());

        // Apple ends the approval: the call fails at once and asks the renewal, which asks the
        // cookies again or says the approval is over.
        server.state().consent.expire();
        let start = Instant::now();
        assert_eq!(remote.call(|c| c.list(ROOT)).map(|_| ()), Err(Error::Adp));
        assert!(start.elapsed() < Duration::from_secs(10));
        hinted.recv_timeout(Duration::from_secs(1)).unwrap();

        // Approved again, the agent hands the new session over: the calls go through.
        let renewed = approved(&server);
        remote.set_session(Some(renewed.session().clone()));
        assert!(remote.call(|c| c.list(ROOT)).is_ok());
    }
}
