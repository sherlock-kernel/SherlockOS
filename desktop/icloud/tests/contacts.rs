//! iCloud's contacts over CardDAV against the fake server (lot IC-12): the address book found
//! from the principal, its cards read in batches, Apple's groups left out, the password
//! refused. Nothing here contacts Apple.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use icloud::fake::{Fake, FakeAccount, Server};
    use icloud::fake_dav::APP_PASSWORD;
    use icloud::{Dav, Error};

    fn server() -> Server {
        Server::start(Fake::new(vec![FakeAccount::ada()]))
    }

    #[test]
    fn the_contacts_of_the_address_book_without_its_groups() {
        let server = server();
        let dav = Dav::new(server.endpoints(), "ada@example.org", APP_PASSWORD).unwrap();
        let books = dav.address_books().unwrap();
        assert_eq!(books.len(), 1);
        assert!(
            books[0]
                .id
                .ends_with("/carddav-p42/1234567890/carddavhome/card/")
        );
        assert_eq!(books[0].ctag, "CARDS-1");
        let mut contacts = dav.contacts(&books[0].id).unwrap();
        contacts.sort_by(|a, b| a.name.cmp(&b.name));
        let names: Vec<&str> = contacts.iter().map(|c| c.name.as_str()).collect();
        // « Famille » is a group of Apple's, not a contact.
        assert_eq!(names, ["Grace Hopper", "Léa Martin", "Marc Dubois"]);
        assert_eq!(contacts[1].emails, ["lea.martin@example.org"]);
        assert_eq!(contacts[1].phones, ["+33 6 12 34 56 78"]);
        assert_eq!(contacts[1].organization, "Atelier Martin");
        assert_eq!(contacts[2].emails, Vec::<String>::new());
        let state = server.state();
        assert!(state.requests.iter().all(|r| state.dav.opens(r)));
        assert!(
            state
                .requests
                .iter()
                .any(|r| r.method == "REPORT" && r.path.ends_with("/card/"))
        );
    }

    #[test]
    fn a_wrong_password_and_apple_refusing() {
        let server = server();
        let dav = Dav::new(server.endpoints(), "ada@example.org", "zzzz-zzzz-zzzz-zzzz").unwrap();
        assert!(matches!(dav.address_books(), Err(Error::WrongPassword)));
        server.state().dav.refuse = true;
        let dav = Dav::new(server.endpoints(), "ada@example.org", APP_PASSWORD).unwrap();
        assert!(matches!(dav.address_books(), Err(Error::Refused)));
    }
}
