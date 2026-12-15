//! `remote_hosts::sftp` against a real OpenSSH server on the loopback (lot T-21): `sshd` run as
//! the user on a free port, with its own host key, its own configuration and one key allowed;
//! `ssh` and `sftp` read their own configuration (`-F`), not `~/.ssh`. Nothing leaves the
//! machine, nothing of the user's `~/.ssh` is read or written.
//!
//! Needs `sshd`, `sftp-server`, `ssh`, `sftp` and `ssh-keygen`. Without one of them the test
//! says which and stops, unless `INQUIRY_SERVER_TESTS=required`, set by the CI, which makes it
//! fail instead.

#[cfg(test)]
mod tests {
    use std::net::{TcpListener, TcpStream};
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    use remote_hosts::sftp::{self, Error, Target};

    fn first(paths: &[&str]) -> Option<PathBuf> {
        paths.iter().map(PathBuf::from).find(|p| p.exists())
    }

    fn found(program: &str) -> bool {
        Command::new("sh")
            .args(["-c", &format!("command -v {program}")])
            .stdout(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    /// `sshd` and `sftp-server`, where Debian, Ubuntu, Arch and Fedora put them.
    fn tools() -> Result<(PathBuf, PathBuf), String> {
        let sshd = first(&["/usr/sbin/sshd", "/usr/bin/sshd"]).ok_or("sshd")?;
        let server = first(&[
            "/usr/lib/openssh/sftp-server",
            "/usr/lib/ssh/sftp-server",
            "/usr/libexec/openssh/sftp-server",
            "/usr/libexec/sftp-server",
        ])
        .ok_or("sftp-server")?;
        for program in ["ssh", "sftp", "ssh-keygen"] {
            if !found(program) {
                return Err(program.into());
            }
        }
        Ok((sshd, server))
    }

    fn keygen(path: &Path) {
        let status = Command::new("ssh-keygen")
            .args(["-q", "-t", "ed25519", "-N", "", "-C", "test", "-f"])
            .arg(path)
            .status()
            .unwrap();
        assert!(status.success());
    }

    /// The server and the master started, stopped at the end; the folder removed.
    struct Server {
        dir: PathBuf,
        children: Vec<Child>,
    }

    impl Drop for Server {
        fn drop(&mut self) {
            for child in &mut self.children {
                let _ = child.kill();
                let _ = child.wait();
            }
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn wait_for(what: &str, ready: impl Fn() -> bool) {
        let start = Instant::now();
        while !ready() {
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "{what} is not ready"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    #[test]
    fn a_host_s_files_listed_sent_and_fetched_through_a_master() {
        let (sshd, sftp_server) = match tools() {
            Ok(tools) => tools,
            Err(missing) => {
                let required = std::env::var("INQUIRY_SERVER_TESTS").is_ok_and(|v| v == "required");
                assert!(
                    !required,
                    "INQUIRY_SERVER_TESTS=required but {missing} is missing"
                );
                eprintln!("skipped: {missing} is missing");
                return;
            }
        };
        let dir = std::env::temp_dir().join(format!("inquiry-sftp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut server = Server {
            dir: dir.clone(),
            children: Vec::new(),
        };
        keygen(&dir.join("host_key"));
        keygen(&dir.join("id"));
        std::fs::copy(dir.join("id.pub"), dir.join("authorized_keys")).unwrap();
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let user = std::env::var("USER").unwrap_or_else(|_| "root".into());
        std::fs::write(
            dir.join("sshd_config"),
            format!(
                "Port {port}\nListenAddress 127.0.0.1\nHostKey {d}/host_key\n\
                 PidFile {d}/sshd.pid\nAuthorizedKeysFile {d}/authorized_keys\n\
                 UsePAM no\nStrictModes no\nPasswordAuthentication no\n\
                 KbdInteractiveAuthentication no\nSubsystem sftp {server}\n",
                d = dir.display(),
                server = sftp_server.display()
            ),
        )
        .unwrap();
        server.children.push(
            Command::new(&sshd)
                .args(["-D", "-e", "-f"])
                .arg(dir.join("sshd_config"))
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap(),
        );
        wait_for("sshd", || TcpStream::connect(("127.0.0.1", port)).is_ok());
        std::fs::write(
            dir.join("ssh_config"),
            format!(
                "Host test\n    HostName 127.0.0.1\n    Port {port}\n    User {user}\n\
                 \x20   IdentityFile {d}/id\n    IdentitiesOnly yes\n    IdentityAgent none\n\
                 \x20   UserKnownHostsFile {d}/known_hosts\n    GlobalKnownHostsFile /dev/null\n\
                 \x20   StrictHostKeyChecking no\n",
                d = dir.display()
            ),
        )
        .unwrap();
        let config = vec![
            "-F".to_owned(),
            dir.join("ssh_config").display().to_string(),
        ];
        let alone = Target {
            alias: "test".into(),
            options: config.clone(),
        };
        // The remote side: a folder of the test, with names sftp must be given carefully.
        let remote = dir.join("remote");
        std::fs::create_dir_all(remote.join("www")).unwrap();
        std::fs::write(remote.join("notes de \"travail\".txt"), "bonjour").unwrap();
        std::fs::write(remote.join("*.log"), "étoile").unwrap();
        let remote_path = remote.display().to_string();
        let listing = sftp::list(&alone, Some(&remote_path)).unwrap();
        assert_eq!(listing.path, remote_path);
        let names: Vec<&str> = listing.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["www", "*.log", "notes de \"travail\".txt"]);
        assert_eq!(listing.entries[2].size, 7);
        assert_eq!(
            sftp::list(&alone, Some(&format!("{remote_path}/nowhere"))),
            Err(Error::NotFound)
        );
        // Through a master: once it is open, the key is no longer needed.
        let sockets = dir.join("cm");
        std::fs::create_dir_all(&sockets).unwrap();
        server.children.push(
            Command::new("ssh")
                .args(&config)
                .args(["-M", "-N", "-o"])
                .arg(format!("ControlPath={}", sockets.join("%C").display()))
                .arg("test")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap(),
        );
        wait_for("the master", || {
            std::fs::read_dir(&sockets).is_ok_and(|mut d| d.next().is_some())
        });
        std::fs::rename(dir.join("id"), dir.join("id.away")).unwrap();
        let mut through = Target::of("test", Some(&sockets));
        through.options.splice(0..0, config.clone());
        assert_eq!(sftp::list(&alone, Some(&remote_path)), Err(Error::Login));
        // Sent: a file and a folder; fetched: a file whose name sftp would expand.
        let local = dir.join("local");
        std::fs::create_dir_all(local.join("site/css")).unwrap();
        std::fs::write(local.join("site/css/a.css"), "body{}").unwrap();
        std::fs::write(local.join("rapport final.pdf"), "pdf").unwrap();
        sftp::upload(&through, &local.join("rapport final.pdf"), &remote_path).unwrap();
        sftp::upload(&through, &local.join("site"), &remote_path).unwrap();
        assert_eq!(
            std::fs::read_to_string(remote.join("site/css/a.css")).unwrap(),
            "body{}"
        );
        assert!(remote.join("rapport final.pdf").is_file());
        sftp::mkdir(&through, &sftp::join(&remote_path, "nouveau dossier")).unwrap();
        assert!(remote.join("nouveau dossier").is_dir());
        let fetched = dir.join("fetched");
        std::fs::create_dir_all(&fetched).unwrap();
        sftp::download(&through, &sftp::join(&remote_path, "*.log"), &fetched).unwrap();
        sftp::download(&through, &sftp::join(&remote_path, "www"), &fetched).unwrap();
        assert_eq!(
            std::fs::read_to_string(fetched.join("*.log")).unwrap(),
            "étoile"
        );
        assert!(fetched.join("www").is_dir());
        // Only the file named `*.log`: the glob was not expanded.
        assert_eq!(std::fs::read_dir(&fetched).unwrap().count(), 2);
        drop(server);
    }
}
