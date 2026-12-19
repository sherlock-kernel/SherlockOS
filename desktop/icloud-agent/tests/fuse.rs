//! iCloud Drive mounted with FUSE in a folder of the tests (lot IC-06), and iCloud Photos read
//! only (lot IC-09), against the fake iCloud server: what any program sees through the kernel. Needs `/dev/fuse` and `fusermount3`
//! (package fuse3), as SherlockOS and the CI have; says so and stops without them. Nothing here
//! contacts Apple.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt as _;
    use std::os::unix::fs::MetadataExt as _;
    use std::path::Path;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    use icloud::fake::{Fake, FakeAccount, Server};
    use icloud::fake_drive::ROOT;
    use icloud::{Client, Step};
    use icloud_agent::drive::remote::Remote;
    use icloud_agent::drive::store::Store;
    use icloud_agent::drive::{Drive, STATE, Tuning};

    fn fuse_here() -> bool {
        let helper = std::env::var_os("PATH").is_some_and(|path| {
            std::env::split_paths(&path).any(|dir| dir.join("fusermount3").exists())
        });
        Path::new("/dev/fuse").exists() && helper
    }

    /// The state attribute of `path`, through the kernel.
    fn state(path: &Path) -> String {
        attribute(path, STATE)
    }

    /// The attribute `name` of `path`, through the kernel.
    fn attribute(path: &Path, name: &str) -> String {
        let path = CString::new(path.as_os_str().as_bytes()).unwrap();
        let name = CString::new(name).unwrap();
        let mut value = [0u8; 256];
        // SAFETY: valid C strings and a buffer of the length given.
        let read = unsafe {
            libc::getxattr(
                path.as_ptr(),
                name.as_ptr(),
                value.as_mut_ptr().cast(),
                value.len(),
            )
        };
        assert!(read > 0, "{}", std::io::Error::last_os_error());
        String::from_utf8(value[..usize::try_from(read).unwrap()].to_vec()).unwrap()
    }

    fn eventually(what: &str, mut done: impl FnMut() -> bool) {
        let start = Instant::now();
        while !done() {
            assert!(start.elapsed() < Duration::from_secs(15), "{what}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    #[test]
    fn the_drive_mounted_reads_writes_and_says_each_state() {
        if !fuse_here() {
            eprintln!("skipped: /dev/fuse and fusermount3 (fuse3) are needed");
            return;
        }
        let server = Server::start(Fake::new(vec![FakeAccount {
            two_factor: false,
            ..FakeAccount::ada()
        }]));
        let mut client = Client::new(server.endpoints(), None).unwrap();
        assert!(matches!(
            client.sign_in("ada@example.org", "correct horse battery staple"),
            Ok(Step::Done(_))
        ));
        let remote = Arc::new(Remote::new(server.endpoints(), Box::new(|| {})));
        remote.set_session(Some(client.session().clone()));
        remote.set_online(true);
        let dir = std::env::temp_dir().join(format!("icloud-fuse-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let drive = Arc::new(Drive::new(
            Store::open(dir.join("cache")).unwrap(),
            remote.clone(),
            Tuning {
                settle: Duration::ZERO,
                ..Tuning::default()
            },
        ));
        let stop = Arc::new(AtomicBool::new(false));
        let worker = {
            let (drive, stop) = (drive.clone(), stop.clone());
            std::thread::spawn(move || drive.work(&stop))
        };
        let mount = dir.join("iCloud Drive");
        let mounted = icloud_agent::fuse::mount(drive.clone(), &mount).unwrap();

        let mut names: Vec<String> = std::fs::read_dir(&mount)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["Café.txt", "Documents"]);
        let meta = std::fs::metadata(&mount).unwrap();
        assert_eq!(meta.mode() & 0o777, 0o700);

        // In iCloud only: its size, no room taken, then downloaded when opened.
        let notes = mount.join("Documents/Notes.txt");
        let meta = std::fs::metadata(&notes).unwrap();
        assert_eq!((meta.len(), meta.blocks()), (17, 0));
        assert_eq!(state(&notes), "cloud");
        assert_eq!(
            std::fs::read_to_string(&notes).unwrap(),
            "Hello from iCloud"
        );
        assert_eq!(state(&notes), "local");

        // Written: sent once closed.
        std::fs::write(mount.join("Documents/Nouveau.txt"), "bonjour").unwrap();
        let documents = server.state().drive.find(ROOT, "Documents").unwrap().id();
        eventually("the new file sent", || {
            server
                .state()
                .drive
                .find(&documents, "Nouveau.txt")
                .is_some_and(|i| i.content == b"bonjour")
        });
        eventually("its state", || {
            state(&mount.join("Documents/Nouveau.txt")) == "local"
        });
        std::fs::create_dir(mount.join("Projets")).unwrap();
        std::fs::rename(mount.join("Café.txt"), mount.join("Projets/Café.txt")).unwrap();
        assert!(mount.join("Projets/Café.txt").exists());

        // Offline: what is here opens, the rest fails at once with the reason.
        remote.set_online(false);
        assert_eq!(
            std::fs::read_to_string(&notes).unwrap(),
            "Hello from iCloud"
        );
        let error = std::fs::read(mount.join("Projets/Café.txt")).unwrap_err();
        assert_eq!(error.raw_os_error(), Some(libc::ENETUNREACH));
        let error = std::fs::create_dir(mount.join("Hors ligne")).unwrap_err();
        assert_eq!(error.raw_os_error(), Some(libc::ENETUNREACH));

        drop(mounted);
        stop.store(true, Ordering::SeqCst);
        worker.join().unwrap();
        assert!(std::fs::read_dir(&mount).unwrap().next().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_photo_library_mounted_read_only_shows_its_months_and_renderings() {
        use icloud_agent::photos::store::Store as PhotoStore;
        use icloud_agent::photos::{LIBRARY, Library, Names, PREVIEW, THUMBNAIL};
        if !fuse_here() {
            eprintln!("skipped: /dev/fuse and fusermount3 (fuse3) are needed");
            return;
        }
        let server = Server::start(Fake::new(vec![FakeAccount {
            two_factor: false,
            ..FakeAccount::ada()
        }]));
        let mut client = Client::new(server.endpoints(), None).unwrap();
        assert!(matches!(
            client.sign_in("ada@example.org", "correct horse battery staple"),
            Ok(Step::Done(_))
        ));
        let remote = Arc::new(Remote::new(server.endpoints(), Box::new(|| {})));
        remote.set_session(Some(client.session().clone()));
        remote.set_online(true);
        let dir = std::env::temp_dir().join(format!("icloud-fuse-photos-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let library = Arc::new(Library::new(
            PhotoStore::open(dir.join("cache")).unwrap(),
            remote.clone(),
            Names::from_texts(),
            None,
        ));
        library.settle_now();
        let mount = dir.join("Photos iCloud");
        let mounted = icloud_agent::photos::fuse::mount(library.clone(), &mount).unwrap();

        let mut names: Vec<String> = std::fs::read_dir(&mount)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "Albums",
                "Captures d'écran",
                "Favoris",
                "Live Photos",
                "Photothèque",
                "Vidéos"
            ]
        );
        assert_eq!(attribute(&mount, LIBRARY), "ready");
        assert_eq!(std::fs::metadata(&mount).unwrap().mode() & 0o777, 0o500);
        let heic = mount.join("Photothèque/2026/2026-12 décembre/IMG_0042.HEIC");
        let meta = std::fs::metadata(&heic).unwrap();
        assert_eq!(
            (meta.len(), meta.blocks(), meta.mode() & 0o777),
            (14, 0, 0o400)
        );
        assert_eq!(state(&heic), "cloud");
        // The renderings, without the original.
        let thumb = mount.join(attribute(&heic, THUMBNAIL));
        assert_eq!(std::fs::read(&thumb).unwrap(), b"thumb of 42");
        assert!(attribute(&heic, PREVIEW).ends_with("-medium.jpg"));
        assert_eq!(state(&heic), "cloud");
        assert_eq!(std::fs::read(&heic).unwrap(), b"original of 42");
        assert_eq!(state(&heic), "local");

        // Nothing is written.
        let error = std::fs::OpenOptions::new()
            .write(true)
            .open(&heic)
            .unwrap_err();
        assert_eq!(error.raw_os_error(), Some(libc::EROFS));
        let error = std::fs::write(mount.join("Favoris/nouveau.txt"), "x").unwrap_err();
        assert_eq!(error.raw_os_error(), Some(libc::EROFS));
        let error = std::fs::remove_file(&heic).unwrap_err();
        assert_eq!(error.raw_os_error(), Some(libc::EROFS));

        // Offline: what is here opens, the rest fails at once with the reason.
        remote.set_online(false);
        assert_eq!(std::fs::read(&heic).unwrap(), b"original of 42");
        let error = std::fs::read(mount.join("Vidéos/IMG_0043.MOV")).unwrap_err();
        assert_eq!(error.raw_os_error(), Some(libc::ENETUNREACH));

        drop(mounted);
        assert!(std::fs::read_dir(&mount).unwrap().next().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
