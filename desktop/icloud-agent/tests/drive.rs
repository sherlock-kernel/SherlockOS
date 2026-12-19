//! iCloud Drive's file system (lot IC-06) against the fake iCloud server: the calls the kernel's
//! requests become, without mounting. Nothing here contacts Apple.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use icloud::Client;
    use icloud::Step;
    use icloud::fake::{Fake, FakeAccount, Server};
    use icloud::fake_drive::ROOT;
    use icloud_agent::drive::remote::Remote;
    use icloud_agent::drive::store::Store;
    use icloud_agent::drive::{self, Drive, Failure, FileState, Tuning};

    static COUNT: AtomicUsize = AtomicUsize::new(0);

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
        /// Ada signed in on the fake server, her drive's cache empty.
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
                "icloud-drive-{}-{}",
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

        fn drive(&self, tuning: Tuning) -> Drive {
            Drive::new(
                Store::open(self.cache.clone()).unwrap(),
                self.remote.clone(),
                tuning,
            )
        }

        fn now(&self) -> Drive {
            self.drive(Tuning {
                settle: Duration::ZERO,
                fresh: Duration::ZERO,
                ..Tuning::default()
            })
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

        /// The content of the fake drive's live file `name` in the folder `parent`.
        fn content(&self, parent: &str, name: &str) -> Option<Vec<u8>> {
            self.server
                .state()
                .drive
                .find(parent, name)
                .map(|i| i.content.clone())
        }

        fn documents(&self) -> String {
            self.server
                .state()
                .drive
                .find(ROOT, "Documents")
                .unwrap()
                .id()
        }
    }

    fn ino(drive: &Drive, path: &str) -> u64 {
        drive.resolve(Path::new(path)).unwrap()
    }

    fn names(drive: &Drive, folder: u64) -> Vec<String> {
        drive
            .list(folder)
            .unwrap()
            .into_iter()
            .map(|e| e.name)
            .collect()
    }

    fn read_all(drive: &Drive, ino: u64) -> Vec<u8> {
        let handle = drive.open(ino, false, false).unwrap();
        let bytes = drive.read(handle, 0, 1 << 20).unwrap();
        drive.release(handle);
        bytes
    }

    fn write_all(drive: &Drive, ino: u64, bytes: &[u8]) {
        let handle = drive.open(ino, true, true).unwrap();
        drive.write(handle, 0, bytes).unwrap();
        drive.release(handle);
    }

    #[test]
    fn the_tree_comes_from_apple_then_from_the_cache_offline() {
        let setup = Setup::new();
        let drive = setup.now();
        assert_eq!(names(&drive, drive::ROOT), ["Café.txt", "Documents"]);
        let documents = ino(&drive, "Documents");
        let notes = drive.lookup(documents, "Notes.txt").unwrap();
        assert_eq!(
            (notes.size, notes.folder, notes.present),
            (17, false, false)
        );
        assert_eq!(drive.state(notes.ino).unwrap(), FileState::Cloud);
        assert_eq!(drive.state(documents).unwrap(), FileState::Cloud);
        drop(drive);

        // The service again, offline: the same tree, from the cache.
        setup.remote.set_online(false);
        let asked = setup.asked("/drivews/");
        let offline = setup.now();
        assert_eq!(names(&offline, drive::ROOT), ["Café.txt", "Documents"]);
        let notes = ino(&offline, "Documents/Notes.txt");
        assert_eq!(offline.attr(notes).unwrap().size, 17);
        assert_eq!(setup.asked("/drivews/"), asked);
        // A file in iCloud only fails at once, with the reason.
        assert_eq!(offline.open(notes, false, false), Err(Failure::Offline));
        assert_eq!(Failure::Offline.errno(), libc::ENETUNREACH);
        assert_eq!(
            offline.lookup(drive::ROOT, "Ailleurs"),
            Err(Failure::NotFound)
        );
    }

    #[test]
    fn a_file_is_downloaded_once_when_opened_then_read_from_the_cache() {
        let setup = Setup::new();
        let drive = setup.now();
        let notes = ino(&drive, "Documents/Notes.txt");
        assert_eq!(read_all(&drive, notes), b"Hello from iCloud");
        assert_eq!(drive.state(notes).unwrap(), FileState::Local);
        assert!(drive.attr(notes).unwrap().present);
        assert_eq!(read_all(&drive, notes), b"Hello from iCloud");
        assert_eq!(setup.asked("/content/"), 1);

        // Kept in the cache under a name of ours, not Apple's.
        let path = drive.content_path(notes).unwrap();
        assert!(path.starts_with(&setup.cache));
        assert!(!path.to_string_lossy().contains("Notes"));

        // Offline, the downloaded file opens.
        setup.remote.set_online(false);
        assert_eq!(read_all(&drive, notes), b"Hello from iCloud");
    }

    #[test]
    fn a_newer_content_on_icloud_is_downloaded_again() {
        let setup = Setup::new();
        let drive = setup.now();
        let notes = ino(&drive, "Documents/Notes.txt");
        read_all(&drive, notes);
        let documents = setup.documents();
        {
            let mut fake = setup.server.state();
            let id = fake.drive.find(&documents, "Notes.txt").unwrap().id();
            let item = fake.drive.items.get_mut(&id).unwrap();
            item.content = b"Changed on the iPhone".to_vec();
            item.etag += 1;
        }
        // The folder listed again shows the new size, and the old content is not served.
        let documents = ino(&drive, "Documents");
        assert_eq!(drive.lookup(documents, "Notes.txt").unwrap().size, 21);
        assert_eq!(drive.state(notes).unwrap(), FileState::Cloud);
        assert_eq!(read_all(&drive, notes), b"Changed on the iPhone");
    }

    #[test]
    fn a_file_written_is_sent_once_closed_and_settled() {
        let setup = Setup::new();
        let drive = setup.drive(Tuning {
            settle: Duration::from_secs(3600),
            fresh: Duration::ZERO,
            ..Tuning::default()
        });
        let notes = ino(&drive, "Documents/Notes.txt");
        write_all(&drive, notes, b"Written on SherlockOS");
        assert_eq!(drive.state(notes).unwrap(), FileState::WaitingUpload);
        assert_eq!(drive.pending(), 1);
        assert_eq!(drive.attr(notes).unwrap().size, 21);
        // Not sent before it settled: the worker waits.
        assert_eq!(setup.asked("/upload/"), 0);
        drive.settle_now();
        let documents = setup.documents();
        assert_eq!(
            setup.content(&documents, "Notes.txt").unwrap(),
            b"Written on SherlockOS"
        );
        // The same document, written again: no « Notes 2.txt ».
        assert!(setup.content(&documents, "Notes 2.txt").is_none());
        assert_eq!(drive.state(notes).unwrap(), FileState::Local);
        assert_eq!(drive.pending(), 0);
    }

    #[test]
    fn a_new_file_is_sent_and_an_editors_save_replaces_the_content() {
        let setup = Setup::new();
        let drive = setup.now();
        let documents = ino(&drive, "Documents");
        let (attr, handle) = drive.create(documents, "Rapport.txt").unwrap();
        drive.write(handle, 0, b"v1").unwrap();
        drive.release(handle);
        assert_eq!(drive.state(attr.ino).unwrap(), FileState::WaitingUpload);
        drive.settle_now();
        let folder = setup.documents();
        assert_eq!(setup.content(&folder, "Rapport.txt").unwrap(), b"v1");
        assert_eq!(drive.state(attr.ino).unwrap(), FileState::Local);

        // An editor writes a copy and renames it over the file.
        let (copy, handle) = drive.create(documents, ".goutputstream-ABC").unwrap();
        drive.write(handle, 0, b"version 2").unwrap();
        drive.release(handle);
        drive
            .rename(documents, ".goutputstream-ABC", documents, "Rapport.txt")
            .unwrap();
        assert_eq!(drive.attr(copy.ino), Err(Failure::NotFound));
        let rapport = drive.lookup(documents, "Rapport.txt").unwrap();
        assert_eq!(rapport.ino, attr.ino);
        assert_eq!(read_all(&drive, rapport.ino), b"version 2");
        drive.settle_now();
        assert_eq!(setup.content(&folder, "Rapport.txt").unwrap(), b"version 2");
        assert!(setup.content(&folder, ".goutputstream-ABC").is_none());
        assert!(setup.content(&folder, "Rapport 2.txt").is_none());
        assert_eq!(names(&drive, documents), ["Notes.txt", "Rapport.txt"]);
    }

    #[test]
    fn folders_are_made_items_renamed_moved_and_trashed_with_the_network_only() {
        let setup = Setup::new();
        let drive = setup.now();
        let projets = drive.mkdir(drive::ROOT, "Projets").unwrap();
        assert!(projets.folder);
        assert_eq!(drive.mkdir(drive::ROOT, "Projets"), Err(Failure::Exists));
        drive
            .rename(drive::ROOT, "Café.txt", drive::ROOT, "Coffee.txt")
            .unwrap();
        drive
            .rename(drive::ROOT, "Coffee.txt", projets.ino, "Coffee.txt")
            .unwrap();
        let projets_id = setup
            .server
            .state()
            .drive
            .find(ROOT, "Projets")
            .unwrap()
            .id();
        assert_eq!(setup.content(&projets_id, "Coffee.txt").unwrap(), b"NFD");
        assert_eq!(names(&drive, projets.ino), ["Coffee.txt"]);
        assert_eq!(names(&drive, drive::ROOT), ["Documents", "Projets"]);

        // A folder with something in it is not removed; a file goes to iCloud's trash.
        assert_eq!(
            drive.remove(drive::ROOT, "Projets", true),
            Err(Failure::NotEmpty)
        );
        assert_eq!(
            drive.remove(drive::ROOT, "Projets", false),
            Err(Failure::IsFolder)
        );
        drive.remove(projets.ino, "Coffee.txt", false).unwrap();
        assert!(setup.content(&projets_id, "Coffee.txt").is_none());
        assert!(
            setup
                .server
                .state()
                .drive
                .items
                .values()
                .any(|i| i.name == "Coffee" && i.trashed)
        );
        drive.remove(drive::ROOT, "Projets", true).unwrap();

        // Offline: refused with the reason, nothing changed.
        setup.remote.set_online(false);
        assert_eq!(
            drive.mkdir(drive::ROOT, "Hors ligne"),
            Err(Failure::Offline)
        );
        assert_eq!(
            drive.rename(drive::ROOT, "Documents", drive::ROOT, "Docs"),
            Err(Failure::Offline)
        );
        assert_eq!(
            drive.remove(ino(&drive, "Documents"), "Notes.txt", false),
            Err(Failure::Offline)
        );
        assert_eq!(names(&drive, drive::ROOT), ["Documents"]);
    }

    #[test]
    fn what_is_written_offline_waits_and_is_sent_when_the_network_is_back() {
        let setup = Setup::new();
        let drive = setup.now();
        let notes = ino(&drive, "Documents/Notes.txt");
        read_all(&drive, notes);
        let documents = ino(&drive, "Documents");
        setup.remote.set_online(false);
        write_all(&drive, notes, b"Offline edit");
        let (new, handle) = drive.create(documents, "Brouillon.txt").unwrap();
        drive.write(handle, 0, b"draft").unwrap();
        drive.release(handle);
        drive.settle_now();
        assert_eq!(drive.pending(), 2);
        assert_eq!(drive.state(new.ino).unwrap(), FileState::WaitingUpload);
        drop(drive);

        // Even after the service stopped: the index keeps what waits.
        setup.remote.set_online(true);
        let again = setup.now();
        assert_eq!(again.pending(), 2);
        let documents = ino(&again, "Documents");
        assert_eq!(names(&again, documents), ["Brouillon.txt", "Notes.txt"]);
        again.settle_now();
        let folder = setup.documents();
        assert_eq!(
            setup.content(&folder, "Notes.txt").unwrap(),
            b"Offline edit"
        );
        assert_eq!(setup.content(&folder, "Brouillon.txt").unwrap(), b"draft");
        assert_eq!(again.pending(), 0);
    }

    #[test]
    fn keep_downloads_a_folder_and_free_up_gives_the_room_back() {
        let setup = Setup::new();
        let drive = setup.drive(Tuning {
            room: Some(1),
            settle: Duration::ZERO,
            fresh: Duration::ZERO,
        });
        let documents = ino(&drive, "Documents");
        drive.keep(documents, true).unwrap();
        drive.settle_now();
        let notes = ino(&drive, "Documents/Notes.txt");
        assert_eq!(drive.state(documents).unwrap(), FileState::Kept);
        assert_eq!(drive.state(notes).unwrap(), FileState::Kept);
        // Past the room, a kept file stays.
        drive.free_room(None);
        assert!(drive.attr(notes).unwrap().present);

        drive.free_up(documents).unwrap();
        assert_eq!(drive.state(documents).unwrap(), FileState::Cloud);
        assert_eq!(drive.state(notes).unwrap(), FileState::Cloud);
        assert!(drive.content_path(notes).is_none());

        // A new file in a kept folder is downloaded when the folder is listed.
        drive.keep(documents, true).unwrap();
        let folder = setup.documents();
        setup
            .server
            .state()
            .drive
            .add(&folder, "Nouveau", "txt", false, b"new".to_vec());
        drive.list(documents).unwrap();
        drive.settle_now();
        let new = ino(&drive, "Documents/Nouveau.txt");
        assert_eq!(drive.state(new).unwrap(), FileState::Kept);
    }

    #[test]
    fn the_oldest_files_are_freed_past_the_room_but_never_what_waits() {
        let setup = Setup::new();
        let drive = setup.drive(Tuning {
            room: Some(18),
            settle: Duration::from_secs(3600),
            fresh: Duration::ZERO,
        });
        let notes = ino(&drive, "Documents/Notes.txt");
        let cafe = ino(&drive, "Café.txt");
        read_all(&drive, notes);
        std::thread::sleep(Duration::from_millis(5));
        read_all(&drive, cafe);
        // 17 + 3 bytes past 18: the oldest goes.
        assert_eq!(drive.state(notes).unwrap(), FileState::Cloud);
        assert_eq!(drive.state(cafe).unwrap(), FileState::Local);

        // A file waiting to be sent is never freed.
        write_all(&drive, cafe, b"twenty bytes written");
        read_all(&drive, notes);
        assert_eq!(drive.state(cafe).unwrap(), FileState::WaitingUpload);
        assert_eq!(drive.state(notes).unwrap(), FileState::Local);
        drive.free_up(cafe).unwrap();
        assert_eq!(drive.state(cafe).unwrap(), FileState::WaitingUpload);
    }

    #[test]
    fn a_failed_upload_is_an_error_and_names_apple_refuses_are_refused() {
        let setup = Setup::new();
        let drive = setup.now();
        let documents = ino(&drive, "Documents");
        for bad in ["..", "a\u{7}b", ""] {
            assert_eq!(
                drive.create(documents, bad).map(|_| ()),
                Err(Failure::Invalid)
            );
        }
        let notes = ino(&drive, "Documents/Notes.txt");
        read_all(&drive, notes);
        // Apple refuses the upload (ADP's approval missing): the file stays to be sent, in error.
        write_all(&drive, notes, b"x");
        setup.server.state().drive.pcs_missing = true;
        drive.settle_now();
        assert_eq!(drive.state(notes).unwrap(), FileState::Error);
        assert_eq!(drive.pending(), 1);
    }

    #[test]
    fn a_file_deleted_on_icloud_leaves_the_tree_and_the_cache() {
        let setup = Setup::new();
        let drive = setup.now();
        let notes = ino(&drive, "Documents/Notes.txt");
        read_all(&drive, notes);
        let path = drive.content_path(notes).unwrap();
        let documents = setup.documents();
        {
            let mut fake = setup.server.state();
            let id = fake.drive.find(&documents, "Notes.txt").unwrap().id();
            fake.drive.items.get_mut(&id).unwrap().trashed = true;
        }
        assert!(names(&drive, ino(&drive, "Documents")).is_empty());
        assert_eq!(drive.attr(notes), Err(Failure::NotFound));
        assert!(!path.exists());
    }
}
