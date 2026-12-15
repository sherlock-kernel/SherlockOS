//! Whether a host answers, and what it says it runs (lot T-16): a TCP connection to its port,
//! and for SSH the first line the server sends (`SSH-2.0-OpenSSH_9.2p1 Debian-2+deb12u3`),
//! which often names the system. Nothing is sent but the connection itself, closed at once;
//! no login is tried. Blocking: off any interface thread.

use std::io::Read as _;
use std::net::{TcpStream, ToSocketAddrs as _};
use std::time::Duration;

use crate::store::Host;
use crate::vault::Os;

/// What a host's port did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reach {
    /// It took the connection; an SSH server's banner when it sent one.
    Up { banner: Option<String> },
    /// The name is unknown, or nothing answered in time, or the port is closed.
    Down,
    /// Reached through another host (`ProxyJump`): not tried from here.
    Behind(String),
}

impl Reach {
    /// The system the banner names.
    pub fn os(&self) -> Option<Os> {
        match self {
            Self::Up {
                banner: Some(banner),
            } => Os::of_banner(banner),
            _ => None,
        }
    }
}

/// Most bytes of the banner read: RFC 4253 says 255.
const MAX_BANNER: usize = 255;

/// Tries `host` within `timeout`, for the connection and again for the banner.
pub fn probe(host: &Host, timeout: Duration) -> Reach {
    if let Some(jump) = &host.jump {
        return Reach::Behind(jump.clone());
    }
    let port = host.port_of_protocol();
    let Ok(addresses) = (host.hostname.as_str(), port).to_socket_addrs() else {
        return Reach::Down;
    };
    for address in addresses {
        let Ok(mut stream) = TcpStream::connect_timeout(&address, timeout) else {
            continue;
        };
        if !host.protocol.has_shell() {
            return Reach::Up { banner: None };
        }
        let _ = stream.set_read_timeout(Some(timeout));
        let mut bytes = Vec::new();
        let mut chunk = [0u8; 64];
        while bytes.len() < MAX_BANNER && !bytes.contains(&b'\n') {
            match stream.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => bytes.extend_from_slice(&chunk[..n]),
            }
        }
        let line = String::from_utf8_lossy(&bytes);
        let banner = line
            .lines()
            .next()
            .map(str::trim)
            .filter(|l| l.starts_with("SSH-"))
            .map(str::to_owned);
        return Reach::Up { banner };
    }
    Reach::Down
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;
    use std::net::TcpListener;

    fn local(port: u16) -> Host {
        let mut host = Host::new("127.0.0.1");
        host.port = Some(port);
        host
    }

    #[test]
    fn a_server_that_answers_says_its_system_and_a_closed_port_is_down() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .write_all(b"SSH-2.0-OpenSSH_9.2p1 Debian-2+deb12u3\r\n")
                .unwrap();
        });
        let reach = probe(&local(port), Duration::from_secs(5));
        server.join().unwrap();
        assert_eq!(reach.os(), Some(Os::Debian));
        // A closed port: 1, which no test of this machine may open (the listener's own
        // port, once free, could be taken by another program at once).
        assert_eq!(probe(&local(1), Duration::from_secs(2)), Reach::Down);
        let mut behind = local(port);
        behind.jump = Some("bastion".into());
        assert_eq!(
            probe(&behind, Duration::from_secs(1)),
            Reach::Behind("bastion".into())
        );
    }
}
