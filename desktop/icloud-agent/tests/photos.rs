//! iCloud Photos' file system (lot IC-09) against the fake iCloud server: the calls the kernel's
//! requests become, without mounting. Nothing here contacts Apple.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use icloud::fake::{Fake, FakeAccount, Server};
    use icloud::{Client, Step};
    use icloud_agent::drive::remote::Remote;
    use icloud_agent::drive::{Failure, FileState};
    use icloud_agent::photos::store::Store;
    use icloud_agent::photos::{Library, LibraryState, Names, PREVIEW, ROOT, THUMBNAIL};

    static COUNT: AtomicUsize = AtomicUsize::new(0);

    const DECEMBER: &str = "Photothèque/2026/2026-12 décembre";

    struct Setup {
        server: Server,
        cache: PathBuf,
        remote: Arc<Remote>,
    }

    impl Drop for Setup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.cache);
        }
    }

    impl Setup {
        /// Ada signed in on the fake server, her library's cache empty.
        fn new() -> Self {
            let server = Server::start(Fake::new(vec![FakeAccount {
                two_factor: false,
                ..FakeAccount::ada()
            }]));
            let mut client = Client::new(server.endpoints(), None).unwrap();
            match client
                .sign_in("ada@example.org", "correct horse battery staple")
                .unwrap()
            {
                Step::Done(_) => {}
                Step::NeedsCode(_) => panic!("no second factor"),
            }
            let remote = Arc::new(Remote::new(server.endpoints(), Box::new(|| {})));
            remote.set_session(Some(client.session().clone()));
            remote.set_online(true);
            let cache = std::env::temp_dir().join(format!(
                "icloud-photos-{}-{}",
                std::process::id(),
                COUNT.fetch_add(1, Ordering::SeqCst)
            ));
            let _ = std::fs::remove_dir_all(&cache);
            Self {
                server,
                cache,
                remote,
            }
        }

        fn library_with(&self, room: Option<u64>) -> Library {
            Library::new(
                Store::open(self.cache.clone()).unwrap(),
                self.remote.clone(),
                Names::from_texts(),
                room,
            )
        }

        /// The library, walked.
        fn library(&self) -> Library {
            let library = self.library_with(None);
            library.settle_now();
            library
        }

        /// The requests made to `path`'s beginning.
        fn asked(&self, path: &str) -> usize {
            self.server
                .state()
                .requests
                .iter()
                .filter(|r| r.path.starts_with(path))
                .count()
        }
    }

    fn ino(library: &Library, path: &str) -> u64 {
        library.resolve(Path::new(path)).unwrap()
    }

    fn names(library: &Library, path: &str) -> Vec<String> {
        library
            .list(ino(library, path))
            .unwrap()
            .into_iter()
            .map(|e| e.name)
            .collect()
    }

    fn read_all(library: &Library, ino: u64) -> Vec<u8> {
        let handle = library.open(ino, false).unwrap();
        let bytes = library.read(handle, 0, 1 << 20).unwrap();
        library.release(handle);
        bytes
    }

    #[test]
    fn the_tree_is_the_library_by_month_the_smart_albums_and_the_albums() {
        let setup = Setup::new();
        let library = setup.library();
        assert_eq!(library.state_of_library(), LibraryState::Ready);
        // The media types that hold something, « Favoris » always; nothing of the renderings.
        assert_eq!(
            names(&library, ""),
            [
                "Albums",
                "Captures d'écran",
                "Favoris",
                "Live Photos",
                "Photothèque",
                "Vidéos"
            ]
        );
        assert_eq!(names(&library, "Photothèque"), ["2026"]);
        assert_eq!(
            names(&library, "Photothèque/2026"),
            ["2026-11 novembre", "2026-12 décembre"]
        );
        // The Live Photo's video beside it; a `/` of Apple's shown as « ∕ ».
        assert_eq!(
            names(&library, DECEMBER),
            [
                "Café\u{2215}Plage.JPG",
                "IMG_0042.HEIC",
                "IMG_0042.MOV",
                "IMG_0043.MOV",
                "IMG_0044.PNG"
            ]
        );
        assert_eq!(
            names(&library, "Photothèque/2026/2026-11 novembre"),
            ["MASTER_0046.JPG"]
        );
        assert_eq!(
            names(&library, "Favoris"),
            ["IMG_0042.HEIC", "IMG_0042.MOV"]
        );
        assert_eq!(names(&library, "Vidéos"), ["IMG_0043.MOV"]);
        assert_eq!(names(&library, "Captures d'écran"), ["IMG_0044.PNG"]);
        assert_eq!(names(&library, "Albums"), ["Famille", "Été 2026"]);
        assert_eq!(
            names(&library, "Albums/Été 2026"),
            ["Café\u{2215}Plage.JPG", "IMG_0042.HEIC", "IMG_0042.MOV"]
        );
        // A photo: its original's size, the day it was taken, in iCloud only.
        let heic = ino(&library, &format!("{DECEMBER}/IMG_0042.HEIC"));
        let attr = library.attr(heic).unwrap();
        assert!(!attr.folder && !attr.present);
        assert_eq!(attr.size, "original of 42".len() as u64);
        assert_eq!(attr.modified, 1_796_119_200 + 9 * 86_400);
        assert_eq!(library.state(heic).unwrap(), FileState::Cloud);
        // The same photo in another folder is the same file.
        assert_eq!(ino(&library, "Favoris/IMG_0042.HEIC"), heic);
        assert_eq!(
            library.resolve(Path::new("Photothèque/2025")),
            Err(Failure::NotFound)
        );
    }

    #[test]
    fn an_original_is_downloaded_when_opened_then_read_from_the_cache() {
        let setup = Setup::new();
        let library = setup.library();
        let heic = ino(&library, &format!("{DECEMBER}/IMG_0042.HEIC"));
        assert_eq!(read_all(&library, heic), b"original of 42");
        assert_eq!(library.state(heic).unwrap(), FileState::Local);
        assert!(library.attr(heic).unwrap().present);
        let before = setup.asked("/photos-content/MASTER-0042/original");
        assert_eq!(read_all(&library, heic), b"original of 42");
        assert_eq!(setup.asked("/photos-content/MASTER-0042/original"), before);
        let mov = ino(&library, &format!("{DECEMBER}/IMG_0042.MOV"));
        assert_eq!(read_all(&library, mov), b"the Live Photo's video");
        // Nothing is written there.
        assert_eq!(library.open(heic, true), Err(Failure::ReadOnly));
        assert_eq!(Failure::ReadOnly.errno(), libc::EROFS);
        // A folder is not a file.
        assert_eq!(
            library.open(ino(&library, DECEMBER), false),
            Err(Failure::IsFolder)
        );
    }

    #[test]
    fn apples_renderings_are_hidden_files_the_attributes_name() {
        let setup = Setup::new();
        let library = setup.library();
        let heic = ino(&library, &format!("{DECEMBER}/IMG_0042.HEIC"));
        let thumb = library.rendering(heic, THUMBNAIL).unwrap();
        let medium = library.rendering(heic, PREVIEW).unwrap();
        assert!(thumb.starts_with(".renderings/") && thumb.ends_with("-thumb.jpg"));
        assert!(medium.ends_with("-medium.jpg"));
        // The Live Photo's video shows the same picture.
        let mov = ino(&library, &format!("{DECEMBER}/IMG_0042.MOV"));
        assert_eq!(library.rendering(mov, THUMBNAIL).as_ref(), Some(&thumb));
        assert_eq!(read_all(&library, ino(&library, &thumb)), b"thumb of 42");
        assert_eq!(read_all(&library, ino(&library, &medium)), b"medium of 42");
        // Without downloading the original.
        assert_eq!(library.state(heic).unwrap(), FileState::Cloud);
        assert_eq!(setup.asked("/photos-content/MASTER-0042/original"), 0);
        // A folder has none; an unknown rendering is not there.
        assert_eq!(library.rendering(ROOT, THUMBNAIL), None);
        assert_eq!(
            library.resolve(Path::new(".renderings/0000-thumb.jpg")),
            Err(Failure::NotFound)
        );
        assert!(library.attributes(heic).contains(&THUMBNAIL));
    }

    #[test]
    fn the_thumbnails_of_a_folder_opened_come_in_the_background() {
        let setup = Setup::new();
        let library = setup.library();
        assert_eq!(setup.asked("/photos-content/"), 0);
        names(&library, "Albums/Famille");
        library.settle_now();
        assert_eq!(setup.asked("/photos-content/MASTER-0043/thumb"), 1);
        assert_eq!(setup.asked("/photos-content/MASTER-0043/original"), 0);
    }

    #[test]
    fn offline_the_tree_comes_from_the_cache_and_only_what_is_here_opens() {
        let setup = Setup::new();
        {
            let library = setup.library();
            names(&library, "Albums/Famille");
            let video = ino(&library, "Albums/Famille/IMG_0043.MOV");
            assert_eq!(read_all(&library, video), b"original of 43");
        }
        // The service starts again offline: the tree is the cache's.
        setup.remote.set_online(false);
        let library = setup.library_with(None);
        library.settle_now();
        assert_eq!(
            names(&library, "Photothèque/2026"),
            ["2026-11 novembre", "2026-12 décembre"]
        );
        assert_eq!(names(&library, "Albums"), ["Famille", "Été 2026"]);
        assert_eq!(names(&library, "Albums/Famille"), ["IMG_0043.MOV"]);
        let video = ino(&library, "Albums/Famille/IMG_0043.MOV");
        assert_eq!(read_all(&library, video), b"original of 43");
        let heic = ino(&library, &format!("{DECEMBER}/IMG_0042.HEIC"));
        assert_eq!(library.open(heic, false), Err(Failure::Offline));
        // An album never opened has nothing to show.
        assert_eq!(
            library.list(ino(&library, "Albums/Été 2026")),
            Err(Failure::Offline)
        );
        // Back online: the download addresses, never kept on disk, are asked again.
        setup.remote.set_online(true);
        assert_eq!(read_all(&library, heic), b"original of 42");
        let cached: String = std::fs::read_dir(setup.cache.join("lists"))
            .unwrap()
            .map(|e| std::fs::read_to_string(e.unwrap().path()).unwrap())
            .collect();
        assert!(cached.contains("IMG_0042.HEIC") && !cached.contains("photos-content"));
    }

    #[test]
    fn an_expired_address_is_asked_again_and_a_deleted_photo_leaves() {
        let setup = Setup::new();
        let library = setup.library();
        let heic = ino(&library, &format!("{DECEMBER}/IMG_0042.HEIC"));
        setup.server.state().photos.expire_urls();
        assert_eq!(read_all(&library, heic), b"original of 42");
        setup.server.state().photos.delete("MASTER-0044");
        library.check_now();
        library.settle_now();
        assert!(!names(&library, DECEMBER).contains(&"IMG_0044.PNG".to_owned()));
        // Nor « Captures d'écran », now empty.
        assert!(!names(&library, "").contains(&"Captures d'écran".to_owned()));
        // A photo deleted while it was shown: gone when it is opened.
        let cafe = ino(&library, &format!("{DECEMBER}/Café\u{2215}Plage.JPG"));
        setup.server.state().photos.delete("MASTER-0045");
        setup.server.state().photos.expire_urls();
        assert_eq!(library.open(cafe, false), Err(Failure::NotFound));
        assert_eq!(library.state(cafe).unwrap(), FileState::Error);
    }

    #[test]
    fn new_photos_come_from_the_newest_page_named_apart() {
        let setup = Setup::new();
        let library = setup.library();
        {
            let mut state = setup.server.state();
            let mut copy = state.photos.photos[0].clone();
            copy.master = "MASTER-0047".to_owned();
            copy.asset = "ASSET-0047".to_owned();
            copy.live = None;
            copy.favorite = false;
            copy.smart.clear();
            // Same name as the Live Photo, taken later.
            copy.created += 3_600_000;
            state.photos.photos.push(copy);
        }
        library.check_now();
        library.settle_now();
        // The photo already there keeps its name.
        assert_eq!(
            names(&library, DECEMBER),
            [
                "Café\u{2215}Plage.JPG",
                "IMG_0042 (2).HEIC",
                "IMG_0042.HEIC",
                "IMG_0042.MOV",
                "IMG_0043.MOV",
                "IMG_0044.PNG"
            ]
        );
        let new = ino(&library, &format!("{DECEMBER}/IMG_0042 (2).HEIC"));
        assert_eq!(read_all(&library, new), b"original of 42");
    }

    #[test]
    fn a_library_still_indexing_says_so_and_comes_once_ready() {
        let setup = Setup::new();
        setup.server.state().photos.indexing = true;
        let library = setup.library();
        assert_eq!(library.state_of_library(), LibraryState::Indexing);
        assert_eq!(LibraryState::Indexing.id(), "indexing");
        assert_eq!(names(&library, ""), ["Albums", "Favoris", "Photothèque"]);
        assert!(names(&library, "Photothèque").is_empty());
        setup.server.state().photos.indexing = false;
        library.check_now();
        library.settle_now();
        assert_eq!(library.state_of_library(), LibraryState::Ready);
        assert_eq!(names(&library, "Photothèque"), ["2026"]);
    }

    #[test]
    fn download_now_takes_a_folder_and_free_up_gives_the_room_back() {
        let setup = Setup::new();
        let library = setup.library();
        let album = ino(&library, "Albums/Été 2026");
        library.fetch(album);
        library.settle_now();
        for name in ["Café\u{2215}Plage.JPG", "IMG_0042.HEIC", "IMG_0042.MOV"] {
            let file = ino(&library, &format!("Albums/Été 2026/{name}"));
            assert_eq!(library.state(file).unwrap(), FileState::Local, "{name}");
        }
        let heic = ino(&library, "Albums/Été 2026/IMG_0042.HEIC");
        let path = library.content_path(heic).unwrap();
        library.free_up(album).unwrap();
        assert_eq!(library.state(heic).unwrap(), FileState::Cloud);
        assert!(!path.exists());
        // The renderings stay.
        let thumb = library.rendering(heic, THUMBNAIL).unwrap();
        assert_eq!(
            library.state(ino(&library, &thumb)).unwrap(),
            FileState::Local
        );
    }

    #[test]
    fn the_oldest_contents_are_freed_past_the_room() {
        let setup = Setup::new();
        // Room for two originals of 14 bytes.
        let library = setup.library_with(Some(30));
        library.settle_now();
        let first = ino(&library, "Vidéos/IMG_0043.MOV");
        let second = ino(&library, "Captures d'écran/IMG_0044.PNG");
        let third = ino(&library, &format!("{DECEMBER}/IMG_0042.HEIC"));
        for file in [first, second, third] {
            read_all(&library, file);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(library.state(first).unwrap(), FileState::Cloud);
        assert_eq!(library.state(second).unwrap(), FileState::Local);
        assert_eq!(library.state(third).unwrap(), FileState::Local);
    }
}
