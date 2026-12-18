//! iCloud's calendars over CalDAV against the fake server (lot IC-11): the discovery, the
//! events of a window, the app-specific password refused, Apple refusing. Nothing here contacts
//! Apple.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use icloud::fake::{Fake, FakeAccount, Server};
    use icloud::fake_dav::APP_PASSWORD;
    use icloud::ical::{Object, Utc};
    use icloud::rrule::{DAY, days_from_civil};
    use icloud::{Dav, Error};

    fn server() -> Server {
        Server::start(Fake::new(vec![FakeAccount::ada()]))
    }

    fn day(year: i64, month: u32, day: u32) -> i64 {
        days_from_civil(year, month, day) * DAY
    }

    #[test]
    fn the_calendars_are_found_from_the_principal_with_their_colours() {
        let server = server();
        let dav = Dav::new(server.endpoints(), "ada@example.org", APP_PASSWORD).unwrap();
        let calendars = dav.calendars().unwrap();
        let names: Vec<&str> = calendars.iter().map(|c| c.name.as_str()).collect();
        // The inbox, the outbox, the notifications and the reminders are not calendars.
        assert_eq!(names, ["Maison", "Travail"]);
        assert_eq!(calendars[0].color, "#34AADC");
        assert_eq!(calendars[1].color, "#FF2968");
        // The home is on the shard's host Apple named.
        assert!(calendars[0].id.ends_with("/caldav-p42/1234567890/calendars/home/"));
        // Every request carried the app-specific password, and nothing else of the account.
        let state = server.state();
        assert!(state.requests.iter().all(|r| state.dav.opens(r)));
        assert!(
            state
                .requests
                .iter()
                .all(|r| r.header("Cookie").is_none())
        );
    }

    #[test]
    fn the_events_of_a_window_and_their_occurrences() {
        let server = server();
        let dav = Dav::new(server.endpoints(), "ada@example.org", APP_PASSWORD).unwrap();
        let calendars = dav.calendars().unwrap();
        let (from, to) = (day(2026, 12, 14), day(2026, 12, 28));
        let work = dav.calendar_objects(&calendars[1].id, from, to).unwrap();
        assert_eq!(work.len(), 2);
        let occurrences: Vec<_> = work
            .iter()
            .flat_map(|text| Object::parse(text).occurrences(from, to, &Utc))
            .collect();
        // The stand-up on Mondays and Thursdays, at 09:30 in Paris (the object's own zone,
        // which the computer's zones are not asked here): 08:30 UTC.
        let standups: Vec<i64> = occurrences
            .iter()
            .filter(|o| o.summary == "Point d'équipe")
            .map(|o| o.start)
            .collect();
        assert_eq!(
            standups,
            [
                day(2026, 12, 14) + 8 * 3600 + 1800,
                day(2026, 12, 17) + 8 * 3600 + 1800,
                day(2026, 12, 21) + 8 * 3600 + 1800,
                day(2026, 12, 24) + 8 * 3600 + 1800,
            ]
        );
        let request = server
            .state()
            .requests
            .iter()
            .rev()
            .find(|r| r.method == "REPORT")
            .cloned()
            .unwrap();
        let body = String::from_utf8(request.body.clone()).unwrap();
        assert!(body.contains("start=\"20261214T000000Z\" end=\"20261228T000000Z\""));
        assert_eq!(request.header("Depth"), Some("1"));
    }

    #[test]
    fn a_wrong_password_and_apple_refusing() {
        let server = server();
        // The account's own password is not an app-specific one.
        let dav = Dav::new(
            server.endpoints(),
            "ada@example.org",
            "correct horse battery staple",
        )
        .unwrap();
        assert_eq!(dav.calendars(), Err(Error::WrongPassword));
        server.state().dav.refuse = true;
        let dav = Dav::new(server.endpoints(), "ada@example.org", APP_PASSWORD).unwrap();
        assert_eq!(dav.calendars(), Err(Error::Refused));
    }

    #[test]
    fn nobody_listening_is_offline() {
        let base = {
            let server = server();
            server.base().to_owned()
        };
        let dav = Dav::new(
            icloud::Endpoints::local(&base),
            "ada@example.org",
            APP_PASSWORD,
        )
        .unwrap();
        assert_eq!(dav.calendars(), Err(Error::Offline));
    }
}
