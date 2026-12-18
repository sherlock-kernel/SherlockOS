//! iCloud Photos' calls against the fake iCloud server (lot IC-08). Nothing here contacts Apple.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use icloud::fake::{Fake, FakeAccount, Server};
    use icloud::{Album, AlbumKind, Client, Error, Photo, PhotoKind, Step};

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
            Step::Done(account) => assert!(account.photos),
            Step::NeedsCode(_) => panic!("no second factor"),
        }
        (server, client)
    }

    fn album(albums: &[Album], kind: AlbumKind) -> Album {
        albums
            .iter()
            .find(|a| a.kind == kind)
            .cloned()
            .unwrap_or_else(|| panic!("{kind:?} in {albums:?}"))
    }

    fn names(photos: &[Photo]) -> Vec<&str> {
        photos.iter().map(|p| p.name.as_str()).collect()
    }

    fn library(client: &mut Client) -> Album {
        album(&client.photo_albums().unwrap(), AlbumKind::Library)
    }

    fn every_photo(client: &mut Client, album: &Album) -> Vec<Photo> {
        let page = client.photos(album, 0, 100).unwrap();
        assert_eq!(page.next, None);
        page.photos
    }

    #[test]
    fn the_albums_are_the_smart_ones_then_the_users_counted() {
        let (_server, mut client) = signed_in();
        let albums = client.photo_albums().unwrap();
        let kinds: Vec<AlbumKind> = albums.iter().map(|a| a.kind).collect();
        let mut expected = AlbumKind::SMART.to_vec();
        expected.extend([AlbumKind::User, AlbumKind::User]);
        assert_eq!(kinds, expected);
        assert_eq!(album(&albums, AlbumKind::Library).count, Some(5));
        assert_eq!(album(&albums, AlbumKind::Favorites).count, Some(1));
        assert_eq!(album(&albums, AlbumKind::Videos).count, Some(1));
        assert_eq!(album(&albums, AlbumKind::LivePhotos).count, Some(1));
        assert_eq!(album(&albums, AlbumKind::Screenshots).count, Some(1));
        assert_eq!(album(&albums, AlbumKind::Panoramas).count, Some(0));
        // The album of the folder « Voyages », its NFD name composed, and « Famille »; neither
        // the folder, nor the root, nor the deleted album.
        let users: Vec<(&str, &str, Option<u64>)> = albums
            .iter()
            .filter(|a| a.kind == AlbumKind::User)
            .map(|a| (a.id.as_str(), a.name.as_str(), a.count))
            .collect();
        assert_eq!(
            users,
            [
                ("ALBUM-2", "Famille", Some(1)),
                ("ALBUM-1", "\u{c9}t\u{e9} 2026", Some(2))
            ]
        );
    }

    #[test]
    fn the_library_comes_by_pages_newest_first() {
        let (server, mut client) = signed_in();
        let library = library(&mut client);
        let first = client.photos(&library, 0, 2).unwrap();
        assert_eq!((first.total, first.next), (5, Some(2)));
        assert_eq!(names(&first.photos), ["IMG_0044.PNG", "IMG_0043.MOV"]);
        let second = client.photos(&library, 2, 2).unwrap();
        assert_eq!(second.next, Some(4));
        // The NFD name composed, its `/` shown as « ∕ ».
        assert_eq!(
            names(&second.photos),
            ["IMG_0042.HEIC", "Caf\u{e9}\u{2215}Plage.JPG"]
        );
        // The last page holds one; the photo without a name is named after its identifier.
        let last = client.photos(&library, 4, 2).unwrap();
        assert_eq!(last.next, None);
        assert_eq!(names(&last.photos), ["MASTER_0046.JPG"]);
        let past = client.photos(&library, 5, 2).unwrap();
        assert!(past.photos.is_empty());

        // Each page asked Apple's ranks from the oldest, ascending.
        let state = server.state();
        let ranks: Vec<u64> = state
            .requests
            .iter()
            .filter(|r| r.path.ends_with("/records/query"))
            .filter_map(|r| {
                let body: serde_json::Value = serde_json::from_slice(&r.body).ok()?;
                (body["query"]["recordType"]
                    == "CPLAssetAndMasterByAssetDateWithoutHiddenOrDeleted")
                    .then(|| body["query"]["filterBy"][0]["fieldValue"]["value"].as_u64())?
            })
            .collect();
        assert_eq!(ranks, [3, 1, 0]);
    }

    #[test]
    fn an_album_not_counted_yet_is_counted_first() {
        let (_server, mut client) = signed_in();
        let library = Album::smart(AlbumKind::Library).unwrap();
        assert_eq!(library.count, None);
        assert_eq!(client.photo_count(&library).unwrap(), 5);
        let page = client.photos(&library, 0, 1).unwrap();
        assert_eq!((page.total, names(&page.photos)), (5, vec!["IMG_0044.PNG"]));
    }

    #[test]
    fn a_live_photo_has_its_heic_its_mov_and_apples_renderings() {
        let (_server, mut client) = signed_in();
        let live = album(&client.photo_albums().unwrap(), AlbumKind::LivePhotos);
        let photos = every_photo(&mut client, &live);
        assert_eq!(photos.len(), 1);
        let photo = &photos[0];
        assert_eq!(
            (photo.id.as_str(), photo.asset.as_str()),
            ("MASTER-0042", "ASSET-0042")
        );
        assert_eq!(photo.kind, PhotoKind::Photo);
        assert!(photo.favorite);
        assert_eq!((photo.width, photo.height), (4032, 3024));
        // 2026-12-10T10:00:00Z, added a minute later.
        assert_eq!((photo.created, photo.added), (1_796_896_800, 1_796_896_860));
        assert_eq!(photo.original.name, "IMG_0042.HEIC");
        assert_eq!(photo.original.uti, "public.heic");
        let video = photo.live.as_ref().unwrap();
        assert_eq!(video.name, "IMG_0042.MOV");
        assert_eq!(video.uti, "com.apple.quicktime-movie");
        assert_eq!(photo.medium.as_ref().unwrap().name, "IMG_0042.JPG");
        assert_eq!(photo.thumb.as_ref().unwrap().uti, "public.jpeg");
        assert_eq!(photo.edited, None);

        let mut out = Vec::new();
        let mut seen = 0;
        let size = client
            .download_resource(video, &mut out, &mut |done| seen = done)
            .unwrap();
        assert_eq!((size, seen), (22, 22));
        assert_eq!(out, b"the Live Photo's video");
        let mut original = Vec::new();
        client
            .download_resource(&photo.original, &mut original, &mut |_| {})
            .unwrap();
        assert_eq!(original, b"original of 42");
        let mut thumb = Vec::new();
        client
            .download_resource(photo.thumb.as_ref().unwrap(), &mut thumb, &mut |_| {})
            .unwrap();
        assert_eq!(thumb, b"thumb of 42");
    }

    #[test]
    fn each_smart_album_and_each_users_album_holds_its_photos() {
        let (_server, mut client) = signed_in();
        let albums = client.photo_albums().unwrap();
        let videos = every_photo(&mut client, &album(&albums, AlbumKind::Videos));
        assert_eq!(names(&videos), ["IMG_0043.MOV"]);
        assert_eq!(videos[0].kind, PhotoKind::Video);
        assert_eq!(videos[0].live, None);
        let screenshots = every_photo(&mut client, &album(&albums, AlbumKind::Screenshots));
        assert_eq!(names(&screenshots), ["IMG_0044.PNG"]);
        assert_eq!((screenshots[0].width, screenshots[0].height), (1179, 2556));
        let favorites = every_photo(&mut client, &album(&albums, AlbumKind::Favorites));
        assert_eq!(names(&favorites), ["IMG_0042.HEIC"]);
        assert!(every_photo(&mut client, &album(&albums, AlbumKind::Bursts)).is_empty());

        let summer = albums.iter().find(|a| a.id == "ALBUM-1").unwrap();
        let photos = every_photo(&mut client, summer);
        assert_eq!(
            names(&photos),
            ["IMG_0042.HEIC", "Caf\u{e9}\u{2215}Plage.JPG"]
        );
        // The edited photo has its rendering, from the asset.
        let edited = photos[1].edited.as_ref().unwrap();
        assert_eq!(edited.name, "Caf\u{e9}\u{2215}Plage.JPG");
        let mut out = Vec::new();
        client
            .download_resource(edited, &mut out, &mut |_| {})
            .unwrap();
        assert_eq!(out, b"the edited rendering");
    }

    #[test]
    fn the_albums_list_comes_by_pages() {
        let (server, mut client) = signed_in();
        server.state().photos.album_page = 1;
        let users = client
            .photo_albums()
            .unwrap()
            .into_iter()
            .filter(|a| a.kind == AlbumKind::User)
            .count();
        assert_eq!(users, 2);
        let state = server.state();
        let markers = state
            .requests
            .iter()
            .filter(|r| String::from_utf8_lossy(&r.body).contains("continuationMarker"))
            .count();
        // Four records at the top, one at a time; one album in the folder.
        assert_eq!(markers, 3);
    }

    #[test]
    fn an_expired_address_is_gone_and_the_photo_read_again_has_fresh_ones() {
        let (server, mut client) = signed_in();
        let library = library(&mut client);
        let photo = client.photos(&library, 2, 1).unwrap().photos.remove(0);
        assert_eq!(photo.name, "IMG_0042.HEIC");
        server.state().photos.expire_urls();
        let mut out = Vec::new();
        assert_eq!(
            client.download_resource(&photo.original, &mut out, &mut |_| {}),
            Err(Error::Gone)
        );
        assert!(out.is_empty());

        let fresh = client.photo(&photo.id, &photo.asset).unwrap();
        assert_eq!(fresh.name, photo.name);
        assert_ne!(fresh.original.url, photo.original.url);
        client
            .download_resource(&fresh.original, &mut out, &mut |_| {})
            .unwrap();
        assert_eq!(out, b"original of 42");

        // Deleted meanwhile: gone for good.
        server.state().photos.delete("MASTER-0042");
        assert_eq!(client.photo(&photo.id, &photo.asset), Err(Error::Gone));
        assert!(client.photo("a/b", &photo.asset).is_err());
    }

    #[test]
    fn the_downloads_carry_no_cookie() {
        let (server, mut client) = signed_in();
        let library = library(&mut client);
        let photo = client.photos(&library, 0, 1).unwrap().photos.remove(0);
        let mut out = Vec::new();
        client
            .download_resource(&photo.original, &mut out, &mut |_| {})
            .unwrap();
        let state = server.state();
        let download = state
            .requests
            .iter()
            .find(|r| r.path.starts_with("/photos-content/"))
            .unwrap();
        assert!(download.header("Cookie").is_none());
        // The database's calls carry the session.
        let query = state
            .requests
            .iter()
            .find(|r| r.path.ends_with("/records/query"))
            .unwrap();
        assert!(query.header("Cookie").is_some());
    }

    #[test]
    fn a_library_still_indexing_says_so() {
        let (server, mut client) = signed_in();
        server.state().photos.indexing = true;
        assert_eq!(client.photo_albums(), Err(Error::Indexing));
        assert_eq!(client.photos_ready(), Err(Error::Indexing));
        server.state().photos.indexing = false;
        assert!(client.photo_albums().is_ok());
    }

    #[test]
    fn adp_and_an_expired_session() {
        let (server, mut client) = signed_in();
        server.state().photos.adp = true;
        assert_eq!(client.photo_albums(), Err(Error::Adp));
        server.state().photos.adp = false;

        server.state().expire_web_session = true;
        assert_eq!(client.photo_albums(), Err(Error::Expired));
        server.state().expire_web_session = false;
        client.resume().unwrap();
        assert!(client.photo_albums().is_ok());
    }

    #[test]
    fn without_a_sign_in_there_are_no_photos() {
        let server = Server::start(Fake::new(vec![FakeAccount::ada()]));
        let mut client = Client::new(server.endpoints(), None).unwrap();
        assert_eq!(client.photo_albums(), Err(Error::NoService));
    }
}
