//! Advanced Data Protection's approval against the fake iCloud server (lot IC-10): asked,
//! pending, approved, refused or not answered, expired. Nothing here contacts Apple.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use icloud::drive::ROOT;
    use icloud::fake::{Answer, Fake, FakeAccount, Server};
    use icloud::{Approval, Client, Error, SessionData};

    const ADA: &str = "ada@example.org";
    const PASSWORD: &str = "correct horse battery staple";

    /// Ada, ADP on, without a second factor: signed in, blocked by ADP.
    fn blocked() -> (Server, Client) {
        let server = Server::start(Fake::new(vec![FakeAccount {
            two_factor: false,
            adp: true,
            ..FakeAccount::ada()
        }]));
        let mut client = Client::new(server.endpoints(), None).unwrap();
        assert_eq!(client.sign_in(ADA, PASSWORD), Err(Error::Adp));
        assert!(!client.has_pcs());
        (server, client)
    }

    /// Polls until the approval is no longer waiting, at most `rounds` times.
    fn poll(client: &mut Client, rounds: usize) -> Result<Approval, Error> {
        for _ in 0..rounds {
            match client.poll_approval() {
                Ok(Approval::Waiting) => continue,
                other => return other,
            }
        }
        Ok(Approval::Waiting)
    }

    #[test]
    fn asked_pending_then_approved_and_drive_and_photos_answer() {
        let (server, mut client) = blocked();
        // Without the approval, Drive and Photos refuse.
        client.resume().unwrap_err();
        assert_eq!(client.list(ROOT), Err(Error::Adp));
        assert_eq!(client.photo_albums().map(|_| ()), Err(Error::Adp));

        assert_eq!(client.ask_approval(), Ok(Approval::Waiting));
        assert_eq!(server.state().consent.notifications, 1);
        // The user unlocks the iPhone: one round more, still pending.
        assert_eq!(client.poll_approval(), Ok(Approval::Waiting));
        // Approved; the device uploads the cookies, the second round brings them.
        assert_eq!(poll(&mut client, 5), Ok(Approval::Approved));
        assert!(client.has_pcs());
        {
            let state = server.state();
            assert_eq!(state.consent.notifications, 1, "asked once");
            let asked = &state.consent.asked;
            // The first request of each app comes from the user, the next ones do not.
            assert!(asked.contains(&("iclouddrive".to_owned(), true)));
            assert!(asked.contains(&("iclouddrive".to_owned(), false)));
            assert!(asked.contains(&("photos".to_owned(), true)));
            assert_eq!(
                asked.iter().filter(|(_, user)| *user).count(),
                2,
                "{asked:?}"
            );
            assert!(
                state
                    .consent
                    .given
                    .contains_key("X-APPLE-WEBAUTH-PCS-Documents")
            );
            assert!(
                state
                    .consent
                    .given
                    .contains_key("X-APPLE-WEBAUTH-PCS-Photos")
            );
        }
        // Over: polling again is refused, nothing is asked.
        assert_eq!(client.poll_approval(), Err(Error::Adp));

        // The session comes back, with the cookies asked again silently; Drive and Photos answer.
        let account = client.resume().unwrap();
        assert!(account.drive && account.photos);
        assert!(client.list(ROOT).is_ok());
        assert!(client.photo_albums().is_ok());

        // The cookies are in the session's document (for the keyring), never in its `Debug`.
        let data = client.session();
        let document = String::from_utf8(data.to_document()).unwrap();
        assert!(document.contains("X-APPLE-WEBAUTH-PCS-Documents"));
        let value = server.state().consent.given["X-APPLE-WEBAUTH-PCS-Documents"].clone();
        assert!(!format!("{data:?}").contains(&value));
        assert!(!format!("{client:?}").contains(&value));

        // Kept and read back: another client comes back without asking the user.
        let kept = SessionData::from_document(data.to_document().as_slice()).unwrap();
        let mut again = Client::new(server.endpoints(), Some(kept)).unwrap();
        assert!(again.resume().is_ok());
        assert!(again.list(ROOT).is_ok());
        assert_eq!(server.state().consent.notifications, 1);
    }

    #[test]
    fn refused_or_not_answered_stays_pending_until_the_service_gives_up() {
        for answer in [Answer::Refuse, Answer::Ignore] {
            let (server, mut client) = blocked();
            server.state().consent.answer = answer;
            assert_eq!(client.ask_approval(), Ok(Approval::Waiting));
            // Apple says nothing of a refusal: only the service's time limit ends it.
            assert_eq!(poll(&mut client, 10), Ok(Approval::Waiting));
            client.stop_approval();
            assert_eq!(client.poll_approval(), Err(Error::Adp));
            assert!(server.state().consent.given.is_empty());
            assert_eq!(client.list(ROOT), Err(Error::Adp));
        }
    }

    #[test]
    fn no_device_to_ask_or_a_failure_apple_does_not_explain_is_denied() {
        let (server, mut client) = blocked();
        server.state().consent.can_notify = false;
        assert_eq!(client.ask_approval(), Err(Error::AdpDenied));
        assert_eq!(server.state().consent.notifications, 0);

        let (server, mut client) = blocked();
        server.state().consent.fail = true;
        assert_eq!(client.ask_approval(), Ok(Approval::Waiting));
        assert_eq!(poll(&mut client, 5), Err(Error::AdpDenied));
        assert!(!client.has_pcs());
    }

    #[test]
    fn an_approval_apple_ended_is_said_expired_then_asked_again() {
        let (server, mut client) = blocked();
        client.ask_approval().unwrap();
        assert_eq!(poll(&mut client, 5), Ok(Approval::Approved));
        client.resume().unwrap();
        assert!(client.list(ROOT).is_ok());

        server.state().consent.expire();
        // Drive answers « missing PCS cookies »; the renewal says the approval is over.
        assert_eq!(client.list(ROOT), Err(Error::Adp));
        assert_eq!(client.resume(), Err(Error::AdpExpired));
        assert!(Error::AdpExpired.adp() && !Error::AdpExpired.pause());

        assert_eq!(client.ask_approval(), Ok(Approval::Waiting));
        assert_eq!(poll(&mut client, 5), Ok(Approval::Approved));
        assert_eq!(server.state().consent.notifications, 2);
        client.resume().unwrap();
        assert!(client.list(ROOT).is_ok());
    }

    #[test]
    fn adp_turned_off_meanwhile_needs_no_approval() {
        let (server, mut client) = blocked();
        assert_eq!(client.ask_approval(), Ok(Approval::Waiting));
        server.state().account_mut(ADA).unwrap().adp = false;
        assert_eq!(client.poll_approval(), Ok(Approval::Approved));
        assert!(client.resume().is_ok());
        assert!(client.list(ROOT).is_ok());
    }

    #[test]
    fn the_web_access_turned_off_meanwhile_is_said() {
        let (server, mut client) = blocked();
        assert_eq!(client.ask_approval(), Ok(Approval::Waiting));
        server.state().account_mut(ADA).unwrap().web_access = false;
        assert_eq!(client.poll_approval(), Err(Error::WebAccessOff));
    }
}
