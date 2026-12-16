//! Evidence's servers by address against throwaway servers on the loopback (lots E-33, E-34,
//! E-36): `rclone serve sftp` and `rclone serve webdav` and `pyftpdlib`, each with a name and a
//! password, a private D-Bus session where gvfs starts, and gvfs's FUSE folder in a temporary
//! folder. Nothing leaves the machine.
//!
//! The tools are those of the CI (`docs/ci.md`): gvfs with its FUSE folder, rclone, Python's
//! pyftpdlib, dbus-daemon. Without one of them the test says which and stops, unless
//! `EVIDENCE_SERVER_TESTS=required`, set by the CI, which makes it fail instead.
//!
//! One test runs everything in order: the environment of the process is set once, before any
//! thread starts, and gvfs is shared.

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::{BufRead, BufReader};
    use std::net::{TcpListener, TcpStream};
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use evidence::remote::{self, Address, Answers, Error};
    use evidence::transfer_job::{self, Progress, Taken};

    const USER: &str = "ada";
    const PASSWORD: &str = "s3cret-de-test";

    /// Where the tools are, or which one is missing.
    fn missing_tool() -> Option<String> {
        let found = |program: &str| {
            Command::new("sh")
                .args(["-c", &format!("command -v {program}")])
                .stdout(Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
        };
        for program in ["gio", "rclone", "python3", "dbus-daemon"] {
            if !found(program) {
                return Some(program.to_owned());
            }
        }
        let gvfsd = [
            "/usr/libexec/gvfsd",
            "/usr/lib/gvfsd",
            "/usr/lib/gvfs/gvfsd",
        ];
        if !gvfsd.iter().any(|p| Path::new(p).exists()) {
            return Some("gvfsd".into());
        }
        if !Path::new("/dev/fuse").exists() {
            return Some("/dev/fuse".into());
        }
        let pyftpdlib = Command::new("python3")
            .args(["-c", "import pyftpdlib"])
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        (!pyftpdlib).then(|| "pyftpdlib".into())
    }

    /// A free port on the loopback.
    fn free_port() -> u16 {
        TcpListener::bind("127.0.0.1:0")
            .and_then(|l| l.local_addr())
            .map(|a| a.port())
            .expect("a free port")
    }

    /// Waits until something listens on `port`.
    fn wait_for(port: u16, what: &str) {
        let start = Instant::now();
        while TcpStream::connect(("127.0.0.1", port)).is_err() {
            assert!(
                start.elapsed() < Duration::from_secs(30),
                "{what} does not listen on {port}"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// The programs started for the test, stopped at its end, and the temporary folder removed.
    struct Session {
        dir: PathBuf,
        children: Vec<Child>,
    }

    impl Session {
        fn spawn(&mut self, command: &mut Command) {
            let child = command
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .expect("the program starts");
            self.children.push(child);
        }
    }

    impl Drop for Session {
        fn drop(&mut self) {
            // gvfs lets its mounts go, its FUSE folder last, then the servers and the bus stop.
            for scheme in ["sftp", "ftp", "dav"] {
                let _ = Command::new("gio")
                    .args(["mount", "--unmount-scheme", scheme])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
            let fuse = self.dir.join("run/gvfs");
            for program in ["fusermount3", "fusermount"] {
                let _ = Command::new(program)
                    .args(["-u", "-z"])
                    .arg(&fuse)
                    .stderr(Stdio::null())
                    .status();
            }
            for child in self.children.iter_mut().rev() {
                let _ = child.kill();
                let _ = child.wait();
            }
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    /// Checks that the server holds `expected` at `path`, waiting for it a little: gvfs's FUSE
    /// folder sends the end of a write after the program closed its file.
    fn server_holds(path: &Path, expected: &str) {
        let start = Instant::now();
        loop {
            let text = fs::read_to_string(path);
            if text.as_deref().ok() == Some(expected) {
                return;
            }
            if start.elapsed() > Duration::from_secs(10) {
                panic!("{} holds {text:?}, not {expected:?}", path.display());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Waits until `path` is there on the server, or not.
    fn settles(path: &Path, there: bool) -> bool {
        let start = Instant::now();
        while path.exists() != there && start.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(100));
        }
        path.exists() == there
    }

    fn address(text: &str) -> Address {
        Address::parse(text).expect("an address").0
    }

    fn with_password(password: &str) -> Answers {
        Answers {
            password: Some(password.into()),
            accepted: None,
        }
    }

    #[test]
    fn servers_are_reached_browsed_and_left() {
        if let Some(tool) = missing_tool() {
            assert!(
                std::env::var("EVIDENCE_SERVER_TESTS").as_deref() != Ok("required"),
                "{tool} is missing, and the CI requires these tests"
            );
            eprintln!("skipped: {tool} is not installed");
            return;
        }
        let dir = std::env::temp_dir().join(format!("evidence-servers-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let (run, served, home) = (dir.join("run"), dir.join("served"), dir.join("home"));
        for folder in [&run, &served, &home] {
            fs::create_dir_all(folder).expect("a folder");
        }
        fs::set_permissions(&run, fs::Permissions::from_mode(0o700)).expect("mode");
        fs::create_dir_all(served.join("data")).expect("a folder");
        fs::write(served.join("data/hello.txt"), "bonjour").expect("a file");
        let mut session = Session {
            dir: dir.clone(),
            children: Vec::new(),
        };

        // A bus of our own: gvfs starts on it, its FUSE folder goes under `run`.
        let mut bus = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address=1"])
            .arg(format!("--address=unix:path={}", dir.join("bus").display()))
            .env("XDG_RUNTIME_DIR", &run)
            .env("HOME", &home)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("dbus-daemon starts");
        let mut line = String::new();
        BufReader::new(bus.stdout.take().expect("its output"))
            .read_line(&mut line)
            .expect("its address");
        session.children.push(bus);
        // SAFETY: the only test of this program sets these before it starts any thread; every
        // program it starts afterwards (gio, and gvfs through the bus) reads them.
        unsafe {
            std::env::set_var("DBUS_SESSION_BUS_ADDRESS", line.trim());
            std::env::set_var("XDG_RUNTIME_DIR", &run);
            std::env::set_var("HOME", &home);
            std::env::set_var("XDG_CONFIG_HOME", home.join(".config"));
            std::env::set_var("XDG_CACHE_HOME", home.join(".cache"));
        }

        // The servers, each with a name and a password.
        let (sftp, ftp, dav) = (free_port(), free_port(), free_port());
        let auth = ["--user", USER, "--pass", PASSWORD];
        session.spawn(
            Command::new("rclone")
                .args(["serve", "sftp"])
                .arg(&served)
                .args(["--addr", &format!("127.0.0.1:{sftp}")])
                .args(auth),
        );
        session.spawn(
            Command::new("rclone")
                .args(["serve", "webdav"])
                .arg(&served)
                .args(["--addr", &format!("127.0.0.1:{dav}")])
                .args(auth),
        );
        session.spawn(
            Command::new("python3")
                .args(["-m", "pyftpdlib", "-i", "127.0.0.1", "-w"])
                .args(["-p", &ftp.to_string(), "-u", USER, "-P", PASSWORD, "-d"])
                .arg(&served),
        );
        wait_for(sftp, "rclone serve sftp");
        wait_for(dav, "rclone serve webdav");
        wait_for(ftp, "pyftpdlib");

        sftp_is_reached_browsed_and_left(sftp, &served);
        ftp_is_reached_and_read(ftp, &served, &home);
        webdav_is_reached(dav);
        drop(session);
    }

    fn sftp_is_reached_browsed_and_left(port: u16, served: &Path) {
        let server = address(&format!("sftp://{USER}@127.0.0.1:{port}/data"));
        // Without a password, then with a wrong one: the sheet would ask.
        assert_eq!(
            remote::mount(&server, &Answers::default()),
            Err(Error::Credentials)
        );
        assert_eq!(
            remote::mount(&server, &with_password("faux")),
            Err(Error::Credentials)
        );
        let mounted = remote::mount(&server, &with_password(PASSWORD)).expect("connected");
        assert!(remote::is_remote(&mounted.root), "{:?}", mounted.root);
        assert_eq!(mounted.folder, mounted.root.join("data"));
        // The folder gvfs shows names the server back, and lists what it serves.
        let (named, mount) = remote::mount_of(&mounted.folder).expect("a server's folder");
        assert!(named.same_server(&server) && mount == mounted.root);
        assert!(
            remote::mounted()
                .iter()
                .any(|(a, _)| a.same_server(&server))
        );
        let names: Vec<String> = evidence::listing::read_dir(&mounted.folder, false)
            .expect("listed")
            .into_iter()
            .map(|e| e.name)
            .collect();
        assert_eq!(names, ["hello.txt"]);
        // Counting a folder's items would cost a trip each: not done there.
        let root = evidence::listing::read_dir(&mounted.root, false).expect("listed");
        assert_eq!(root[0].children, None);

        // A copy up, with its progress; a copy down; a rename; a new folder; a move into it;
        // the permissions; deleting for good.
        let local = served.parent().expect("the test's folder").join("local");
        fs::create_dir_all(&local).expect("a folder");
        fs::write(local.join("rapport.txt"), "un rapport").expect("a file");
        let progress = Arc::new(Progress::default());
        transfer_job::copy(
            &[local.join("rapport.txt")],
            &mounted.folder,
            Taken::KeepBoth,
            None,
            progress.clone(),
        )
        .expect("copied up");
        server_holds(&served.join("data/rapport.txt"), "un rapport");
        assert_eq!(progress.fraction(), 1.0);
        // The same name again, replaced: on a server the old one is deleted, not trashed.
        fs::write(local.join("rapport.txt"), "un rapport, corrigé").expect("a file");
        transfer_job::copy(
            &[local.join("rapport.txt")],
            &mounted.folder,
            Taken::Replace,
            None,
            Arc::new(Progress::default()),
        )
        .expect("replaced");
        server_holds(&served.join("data/rapport.txt"), "un rapport, corrigé");
        transfer_job::copy(
            &[mounted.folder.join("hello.txt")],
            &local,
            Taken::KeepBoth,
            None,
            Arc::new(Progress::default()),
        )
        .expect("copied down");
        assert_eq!(
            fs::read_to_string(local.join("hello.txt")).expect("here"),
            "bonjour"
        );
        let renamed = evidence::ops::rename(&mounted.folder.join("rapport.txt"), "bilan.txt")
            .expect("renamed");
        assert!(settles(&served.join("data/bilan.txt"), true));
        assert!(settles(&served.join("data/rapport.txt"), false));
        let folder = evidence::ops::new_folder(&mounted.folder).expect("a new folder");
        transfer_job::move_(
            &[renamed],
            &folder,
            Taken::KeepBoth,
            None,
            Arc::new(Progress::default()),
        )
        .expect("moved");
        assert!(folder.join("bilan.txt").exists());
        evidence::ops::delete_for_good(std::slice::from_ref(&folder)).expect("deleted");
        assert!(!folder.exists());

        // A terminal there opens ssh on the server, in the same folder.
        let folder = remote::server_path(&named, &mount, &mounted.folder);
        assert_eq!(folder, "/data");
        let command = remote::ssh_command(&named, None, &folder);
        assert!(command.contains(&port.to_string()) && command.contains(&"127.0.0.1".to_owned()));

        // Connected again: gvfs says it already is, the folder is the same.
        let again = remote::mount(&server, &with_password(PASSWORD)).expect("connected");
        assert_eq!(again.root, mounted.root);
        remote::unmount(&server).expect("disconnected");
        assert!(
            !remote::mounted()
                .iter()
                .any(|(a, _)| a.same_server(&server))
        );
    }

    fn ftp_is_reached_and_read(port: u16, served: &Path, home: &Path) {
        let server = address(&format!("ftp://{USER}@127.0.0.1:{port}/"));
        assert_eq!(
            remote::mount(&server, &with_password("faux")),
            Err(Error::Credentials)
        );
        let mounted = remote::mount(&server, &with_password(PASSWORD)).expect("connected");
        let text = fs::read_to_string(mounted.root.join("data/hello.txt")).expect("read");
        assert_eq!(text, "bonjour");
        fs::write(mounted.root.join("data/envoi.txt"), "par ftp").expect("written");
        server_holds(&served.join("data/envoi.txt"), "par ftp");
        // « Propriétés »'s permissions reach the server (pyftpdlib's SITE CHMOD).
        evidence::properties::set_mode(&mounted.root.join("data/envoi.txt"), 0o600)
            .expect("permissions");
        let start = Instant::now();
        let mode = || {
            fs::metadata(served.join("data/envoi.txt"))
                .map(|m| m.permissions().mode() & 0o777)
                .unwrap_or_default()
        };
        while mode() != 0o600 && start.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(100));
        }
        assert_eq!(mode(), 0o600);
        let progress = Arc::new(Progress::default());
        transfer_job::copy(
            &[mounted.root.join("data")],
            home,
            Taken::KeepBoth,
            None,
            progress,
        )
        .expect("a folder copied down");
        assert!(home.join("data/envoi.txt").exists());
        remote::unmount(&server).expect("disconnected");
    }

    fn webdav_is_reached(port: u16) {
        let server = address(&format!("dav://{USER}@127.0.0.1:{port}/data"));
        assert_eq!(
            remote::mount(&server, &Answers::default()),
            Err(Error::Credentials)
        );
        let mounted = remote::mount(&server, &with_password(PASSWORD)).expect("connected");
        assert!(mounted.folder.join("hello.txt").exists());
        remote::unmount(&server).expect("disconnected");
    }
}
