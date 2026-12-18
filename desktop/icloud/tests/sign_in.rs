//! The sign-in against the fake iCloud server (lot IC-02): every case the user can meet, and
//! what must never travel. Nothing here contacts Apple.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use icloud::fake::{Fake, FakeAccount, Server};
    use icloud::{Client, Error, SessionData, Step};

    const ADA: &str = "ada@example.org";
    const PASSWORD: &str = "correct horse battery staple";

    fn server(account: FakeAccount) -> Server {
        Server::start(Fake::new(vec![account]))
    }

    fn client(server: &Server, data: Option<SessionData>) -> Client {
        Client::new(server.endpoints(), data).expect("client")
    }

    fn challenge(step: Step) -> icloud::Challenge {
        match step {
            Step::NeedsCode(challenge) => challenge,
            Step::Done(_) => panic!("a code was expected"),
        }
    }

    #[test]
    fn a_sign_in_with_the_code_of_a_trusted_device() {
        let server = server(FakeAccount::ada());
        let mut client = client(&server, None);
        // The Apple ID as typed: spaces and capitals do not matter.
        let step = client
            .sign_in("  Ada@Example.org ", PASSWORD)
            .expect("sign-in");
        let challenge = challenge(step);
        assert!(challenge.device);
        assert_eq!(challenge.phones.len(), 1);
        assert_eq!(challenge.phones[0].id, 1);
        assert_eq!(challenge.phones[0].number, "•••• •• •• •• 42");
        assert_eq!(challenge.sms_sent, None);
        assert_eq!(server.state().pushes, 1);

        let account = client.send_code("123456", None).expect("code");
        assert_eq!(account.apple_id, ADA);
        assert_eq!(account.name, "Ada Lovelace");
        assert!(account.drive && account.photos);

        let data = client.session();
        assert!(!data.trust_token.is_empty());
        assert!(!data.session_token.is_empty());
        assert_eq!(data.dsid, "1234567890");
        // The address outside Apple's hosts is not kept.
        assert!(data.services.contains_key("drivews"));
        assert!(!data.services.contains_key("elsewhere"));

        // The password never travels; every sign-in step carried the frame.
        let state = server.state();
        for request in &state.requests {
            let text = String::from_utf8_lossy(&request.body);
            assert!(!text.contains(PASSWORD), "{}", request.path);
            assert!(!text.contains("correct horse"), "{}", request.path);
            if request.path.starts_with("/appleauth/auth/signin") {
                assert!(request.header("X-Apple-Frame-Id").is_some());
            }
        }
    }

    #[test]
    fn cookies_go_back_to_the_side_that_set_them_only() {
        let server = server(FakeAccount::ada());
        let mut client = client(&server, None);
        challenge(client.sign_in(ADA, PASSWORD).expect("sign-in"));
        client.send_code("123456", None).expect("code");
        let state = server.state();
        for request in &state.requests {
            let cookies = request.header("Cookie").unwrap_or("");
            if request.path.starts_with("/setup") {
                assert!(!cookies.contains("aasp"), "{}", request.path);
            } else {
                assert!(!cookies.contains("X-APPLE-WEBAUTH"), "{}", request.path);
            }
        }
        assert!(state.requests.iter().any(|r| {
            r.path.ends_with("/requestWebAccessState")
                && r.header("Cookie")
                    .unwrap_or("")
                    .contains("X-APPLE-WEBAUTH-TOKEN")
        }));
    }

    #[test]
    fn the_trust_token_spares_the_code_the_next_time() {
        let server = server(FakeAccount::ada());
        let mut first = client(&server, None);
        challenge(first.sign_in(ADA, PASSWORD).expect("sign-in"));
        first.send_code("123456", None).expect("code");
        let kept = SessionData::from_document(&first.session().to_document()).expect("kept");

        let mut second = client(&server, Some(kept));
        match second.sign_in(ADA, PASSWORD).expect("sign-in") {
            Step::Done(account) => assert_eq!(account.apple_id, ADA),
            Step::NeedsCode(_) => panic!("the computer is trusted"),
        }
        assert_eq!(server.state().pushes, 1);
    }

    #[test]
    fn an_account_without_a_second_factor_and_the_other_protocol() {
        let server = server(FakeAccount {
            two_factor: false,
            protocol: "s2k_fo",
            ..FakeAccount::ada()
        });
        let mut client = client(&server, None);
        match client.sign_in(ADA, PASSWORD).expect("sign-in") {
            Step::Done(account) => assert_eq!(account.name, "Ada Lovelace"),
            Step::NeedsCode(_) => panic!("no second factor"),
        }
    }

    #[test]
    fn a_wrong_password_or_an_unknown_account() {
        let server = server(FakeAccount::ada());
        let mut client = client(&server, None);
        assert_eq!(
            client.sign_in(ADA, "correct horse"),
            Err(Error::WrongPassword)
        );
        assert_eq!(
            client.sign_in("grace@example.org", PASSWORD),
            Err(Error::WrongPassword)
        );
        assert_eq!(client.sign_in("", PASSWORD), Err(Error::WrongPassword));
        assert_eq!(client.sign_in(ADA, ""), Err(Error::WrongPassword));
    }

    #[test]
    fn a_wrong_code_then_the_good_one() {
        let server = server(FakeAccount::ada());
        let mut client = client(&server, None);
        challenge(client.sign_in(ADA, PASSWORD).expect("sign-in"));
        assert_eq!(client.send_code("654321", None), Err(Error::WrongCode));
        assert_eq!(client.send_code("12345", None), Err(Error::WrongCode));
        assert_eq!(client.send_code("abcdef", None), Err(Error::WrongCode));
        assert!(client.send_code("123456", None).is_ok());
    }

    #[test]
    fn too_many_wrong_codes() {
        let server = server(FakeAccount::ada());
        server.state().tries = 1;
        let mut client = client(&server, None);
        challenge(client.sign_in(ADA, PASSWORD).expect("sign-in"));
        assert_eq!(client.send_code("000000", None), Err(Error::WrongCode));
        let error = client.send_code("123456", None).expect_err("locked");
        assert_eq!(error, Error::TooManyAttempts);
        assert!(error.pause());
    }

    #[test]
    fn an_expired_code() {
        let server = server(FakeAccount::ada());
        let mut client = client(&server, None);
        challenge(client.sign_in(ADA, PASSWORD).expect("sign-in"));
        server.state().code_expired = true;
        assert_eq!(client.send_code("123456", None), Err(Error::CodeExpired));
    }

    #[test]
    fn a_good_code_answered_with_a_conflict_is_taken() {
        let server = server(FakeAccount::ada());
        server.state().conflict_on_good_code = true;
        let mut client = client(&server, None);
        challenge(client.sign_in(ADA, PASSWORD).expect("sign-in"));
        assert!(client.send_code("123456", None).is_ok());
    }

    #[test]
    fn a_code_by_text_message() {
        let server = server(FakeAccount::ada());
        let mut client = client(&server, None);
        challenge(client.sign_in(ADA, PASSWORD).expect("sign-in"));
        client.send_sms(1).expect("sms");
        assert_eq!(server.state().sms, vec![1]);
        assert!(client.send_code("123456", Some(1)).is_ok());
        let state = server.state();
        assert!(
            state
                .requests
                .iter()
                .any(|r| r.path.ends_with("/verify/phone/securitycode"))
        );
    }

    #[test]
    fn an_account_without_trusted_devices_gets_its_text_message_at_once() {
        let server = server(FakeAccount {
            devices: false,
            ..FakeAccount::ada()
        });
        let mut client = client(&server, None);
        let challenge = challenge(client.sign_in(ADA, PASSWORD).expect("sign-in"));
        assert!(!challenge.device);
        assert_eq!(challenge.sms_sent, Some(1));
        assert_eq!(server.state().pushes, 0);
        assert_eq!(server.state().sms, vec![1]);
    }

    #[test]
    fn a_code_or_a_text_message_without_a_sign_in_under_way() {
        let server = server(FakeAccount::ada());
        let mut client = client(&server, None);
        assert_eq!(client.send_code("123456", None), Err(Error::NotSigningIn));
        assert_eq!(client.send_sms(1), Err(Error::NotSigningIn));
    }

    #[test]
    fn a_locked_account_and_apple_refusing() {
        let server = server(FakeAccount {
            locked: true,
            ..FakeAccount::ada()
        });
        let mut client = client(&server, None);
        let locked = client.sign_in(ADA, PASSWORD).expect_err("locked");
        assert_eq!(locked, Error::Locked);
        assert!(locked.pause());

        let refusing = server_refusing();
        let mut other = Client::new(refusing.endpoints(), None).expect("client");
        let refused = other.sign_in(ADA, PASSWORD).expect_err("refused");
        assert_eq!(refused, Error::Refused);
        assert!(refused.pause());
    }

    fn server_refusing() -> Server {
        let server = server(FakeAccount::ada());
        server.state().refuse = true;
        server
    }

    #[test]
    fn a_security_key_only() {
        let server = server(FakeAccount {
            security_key: true,
            phones: Vec::new(),
            ..FakeAccount::ada()
        });
        let mut client = client(&server, None);
        assert_eq!(client.sign_in(ADA, PASSWORD), Err(Error::SecurityKeyOnly));
    }

    #[test]
    fn advanced_data_protection_the_web_access_and_the_terms() {
        for (account, expected) in [
            (
                FakeAccount {
                    adp: true,
                    ..FakeAccount::ada()
                },
                Error::Adp,
            ),
            (
                FakeAccount {
                    web_access: false,
                    adp: true,
                    ..FakeAccount::ada()
                },
                Error::WebAccessOff,
            ),
            (
                FakeAccount {
                    terms: true,
                    ..FakeAccount::ada()
                },
                Error::Terms,
            ),
        ] {
            let server = server(account);
            let mut client = client(&server, None);
            challenge(client.sign_in(ADA, PASSWORD).expect("sign-in"));
            assert_eq!(client.send_code("123456", None), Err(expected.clone()));
            // The session is kept: once the user changed his settings, it comes back without the
            // password.
            if expected != Error::Terms {
                let name = ADA.to_owned();
                if let Some(a) = server.state().account_mut(&name) {
                    a.adp = false;
                    a.web_access = true;
                }
                assert!(client.resume().is_ok(), "{expected:?}");
            }
        }
    }

    #[test]
    fn a_kept_session_comes_back_then_asks_for_the_password() {
        let server = server(FakeAccount::ada());
        let mut first = client(&server, None);
        challenge(first.sign_in(ADA, PASSWORD).expect("sign-in"));
        first.send_code("123456", None).expect("code");
        let kept = || SessionData::from_document(&first.session().to_document()).expect("kept");

        // The web session is valid.
        let mut again = client(&server, Some(kept()));
        assert_eq!(again.resume().expect("resume").apple_id, ADA);

        // The web session expired: the tokens make a new one.
        server.state().expire_web_session = true;
        let mut again = client(&server, Some(kept()));
        assert!(again.resume().is_ok());

        // The tokens expired too: the password is needed.
        server.state().expire_tokens = true;
        let mut again = client(&server, Some(kept()));
        assert_eq!(again.resume(), Err(Error::NeedsPassword));

        // Nothing kept: the password is needed.
        let mut empty = client(&server, None);
        assert_eq!(empty.resume(), Err(Error::NeedsPassword));
    }

    #[test]
    fn signing_out_tells_icloud_and_forgets_everything() {
        let server = server(FakeAccount::ada());
        let mut client = client(&server, None);
        challenge(client.sign_in(ADA, PASSWORD).expect("sign-in"));
        client.send_code("123456", None).expect("code");
        client.sign_out();
        assert!(server.state().logged_out);
        assert_eq!(client.session(), &SessionData::default());
        assert_eq!(client.resume(), Err(Error::NeedsPassword));
    }

    #[test]
    fn without_a_server_the_client_is_offline() {
        let base = {
            let server = server(FakeAccount::ada());
            server.base().to_owned()
        };
        let mut client = Client::new(icloud::Endpoints::local(&base), None).expect("client");
        assert_eq!(client.sign_in(ADA, PASSWORD), Err(Error::Offline));
    }
}
