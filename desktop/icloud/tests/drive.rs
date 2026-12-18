//! iCloud Drive's calls against the fake iCloud server (lot IC-03). Nothing here contacts Apple.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use icloud::drive::{MAX_ITEMS, ROOT};
    use icloud::fake::{Fake, FakeAccount, Server};
    use icloud::{Client, Error, Item, Kind, Step};

    fn signed_in() -> (Server, Client) {
        let server = Server::start(Fake::new(vec![FakeAccount {
            two_factor: false,
            ..FakeAccount::ada()
        }]));
        let mut client = Client::new(server.endpoints(), None).unwrap();
        match client
            .sign_in("ada@example.org", "correct horse battery staple")
            .unwrap()
        {
            Step::Done(account) => assert!(account.drive),
            Step::NeedsCode(_) => panic!("no second factor"),
        }
        (server, client)
    }

    fn named<'a>(items: &'a [Item], name: &str) -> &'a Item {
        items
            .iter()
            .find(|i| i.name == name)
            .unwrap_or_else(|| panic!("{name} in {items:?}"))
    }

    fn root(client: &mut Client) -> Item {
        client.list(ROOT).unwrap().folder
    }

    #[test]
    fn the_root_and_a_folder_are_listed_with_clean_names() {
        let (_server, mut client) = signed_in();
        let listing = client.list(ROOT).unwrap();
        assert_eq!(listing.folder.id, ROOT);
        assert_eq!(listing.items.len(), 2);
        let documents = named(&listing.items, "Documents");
        assert_eq!(documents.kind, Kind::Folder);
        // Apple's NFD name, composed.
        let cafe = named(&listing.items, "Caf\u{e9}.txt");
        assert_eq!(cafe.size, 3);
        assert_eq!(cafe.modified, 1_797_586_200);

        let inside = client.list(&documents.id).unwrap();
        let notes = named(&inside.items, "Notes.txt");
        assert_eq!((notes.kind, notes.size), (Kind::File, 17));
        assert_eq!(notes.parent, documents.id);
    }

    #[test]
    fn a_file_is_downloaded_within_its_size_without_cookies() {
        let (server, mut client) = signed_in();
        let documents = named(&client.list(ROOT).unwrap().items, "Documents").clone();
        let notes = named(&client.list(&documents.id).unwrap().items, "Notes.txt").clone();
        let mut out = Vec::new();
        let mut seen = 0;
        let size = client
            .download(&notes, &mut out, &mut |done| seen = done)
            .unwrap();
        assert_eq!(size, 17);
        assert_eq!(seen, 17);
        assert_eq!(out, b"Hello from iCloud");
        let state = server.state();
        let content = state
            .requests
            .iter()
            .find(|r| r.path.starts_with("/content/"))
            .unwrap();
        assert!(content.header("Cookie").is_none());
    }

    #[test]
    fn a_download_longer_than_announced_stops() {
        let (server, mut client) = signed_in();
        server.state().drive.overflow = 1_000_000;
        let cafe = named(&client.list(ROOT).unwrap().items, "Caf\u{e9}.txt").clone();
        let mut out = Vec::new();
        let error = client.download(&cafe, &mut out, &mut |_| {}).unwrap_err();
        assert!(matches!(error, Error::Unexpected(_)), "{error:?}");
        assert!(out.len() <= 3);
    }

    #[test]
    fn a_file_is_sent_kept_beside_or_replaced() {
        let (server, mut client) = signed_in();
        let root = root(&mut client);
        let sent = client
            .upload(
                &root,
                "Rapport.pdf",
                Box::new(Cursor::new(b"%PDF-1.7 fake".to_vec())),
                13,
                1_797_586_200,
                None,
            )
            .unwrap();
        assert_eq!(sent.name, "Rapport.pdf");
        assert_eq!(sent.size, 13);
        let listed = client.list(ROOT).unwrap();
        let rapport = named(&listed.items, "Rapport.pdf").clone();
        assert_eq!(rapport.size, 13);

        // The same name again: Apple keeps both.
        client
            .upload(
                &root,
                "Rapport.pdf",
                Box::new(Cursor::new(b"two".to_vec())),
                3,
                0,
                None,
            )
            .unwrap();
        let listed = client.list(ROOT).unwrap();
        assert_eq!(named(&listed.items, "Rapport 2.pdf").size, 3);

        // Written again: the same document, new bytes.
        client
            .upload(
                &root,
                "Rapport.pdf",
                Box::new(Cursor::new(b"replaced".to_vec())),
                8,
                0,
                Some(&rapport),
            )
            .unwrap();
        let listed = client.list(ROOT).unwrap();
        assert_eq!(named(&listed.items, "Rapport.pdf").size, 8);

        // An empty file has no receipt, and is sent all the same.
        client
            .upload(
                &root,
                "Vide.txt",
                Box::new(Cursor::new(Vec::new())),
                0,
                0,
                None,
            )
            .unwrap();
        assert_eq!(named(&client.list(ROOT).unwrap().items, "Vide.txt").size, 0);
        drop(server);
    }

    #[test]
    fn a_name_that_cannot_be_a_file_name_is_not_sent() {
        let (_server, mut client) = signed_in();
        let root = root(&mut client);
        for bad in ["", "..", "a/b", "x\u{0}"] {
            assert!(
                client
                    .upload(&root, bad, Box::new(Cursor::new(Vec::new())), 0, 0, None)
                    .is_err(),
                "{bad:?}"
            );
            assert!(client.create_folder(ROOT, bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn folders_are_created_and_items_renamed_moved_and_trashed() {
        let (_server, mut client) = signed_in();
        let archive = client.create_folder(ROOT, "Archives").unwrap();
        assert_eq!(
            (archive.kind, archive.name.as_str()),
            (Kind::Folder, "Archives")
        );
        let cafe = named(&client.list(ROOT).unwrap().items, "Caf\u{e9}.txt").clone();

        let renamed = client.rename(&cafe, "Menu.txt").unwrap();
        assert_eq!(renamed.name, "Menu.txt");
        // The old etag is stale now.
        assert_eq!(client.rename(&cafe, "Again.txt"), Err(Error::Conflict));

        let moved = client.move_to(&renamed, &archive.id).unwrap();
        assert_eq!(moved.parent, archive.id);
        let inside = client.list(&archive.id).unwrap();
        assert_eq!(inside.items.len(), 1);

        client.trash(&moved).unwrap();
        assert!(client.list(&archive.id).unwrap().items.is_empty());
        assert_eq!(client.trash(&moved), Err(Error::Conflict));
    }

    #[test]
    fn a_folder_gone_a_session_expired_and_adp() {
        let (server, mut client) = signed_in();
        assert_eq!(
            client.list("FOLDER::com.apple.CloudDocs::NOPE"),
            Err(Error::Gone)
        );

        server.state().expire_web_session = true;
        assert_eq!(client.list(ROOT), Err(Error::Expired));
        // The tokens make a new web session; the listing works again.
        server.state().expire_web_session = false;
        client.resume().unwrap();
        assert!(client.list(ROOT).is_ok());

        server.state().drive.pcs_missing = true;
        assert_eq!(client.list(ROOT), Err(Error::Adp));
    }

    #[test]
    fn a_hostile_listing_is_bounded() {
        let (server, mut client) = signed_in();
        server.state().drive.flood = 20;
        assert_eq!(client.list(ROOT).unwrap().items.len(), 22);
        // Past the listing's 4 MiB, nothing is parsed.
        server.state().drive.flood = MAX_ITEMS;
        assert!(matches!(client.list(ROOT), Err(Error::Unexpected(_))));
    }

    #[test]
    fn without_a_sign_in_there_is_no_drive() {
        let server = Server::start(Fake::new(vec![FakeAccount::ada()]));
        let mut client = Client::new(server.endpoints(), None).unwrap();
        assert_eq!(client.list(ROOT), Err(Error::NoService));
    }
}
