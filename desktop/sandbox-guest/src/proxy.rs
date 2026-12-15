//! The allow-list proxy of a sandbox whose network is « Liste autorisée » (ADR 0069). It runs in
//! a container of its own, on the sandbox's internal network (which has no route out) and on
//! Podman's outbound one; the sandbox is given `HTTP_PROXY` and `HTTPS_PROXY` pointing at it.
//!
//! It lets through the domains listed and their subdomains, nothing else: `CONNECT host:port`
//! for HTTPS (the bytes passed as they are, never read), and plain HTTP requests in absolute
//! form, sent on with `Connection: close`. A refusal answers 403 and is written to the
//! container's log (« denied host »), which the Lab shows.

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

/// The request's head read at most.
const MAX_HEAD: usize = 16 * 1024;
/// How long a client has to send its request, and a server to accept the connection.
const HEAD_TIMEOUT: Duration = Duration::from_secs(30);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// The ports a request may reach: the web's.
pub const PORTS: [u16; 3] = [80, 443, 8443];

/// The domains a sandbox may reach.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Allow(Vec<String>);

impl Allow {
    /// From a list separated by commas or spaces; `*.` before a domain is the same as the
    /// domain (its subdomains are always in). An entry that is not a host name is left out.
    pub fn parse(list: &str) -> Self {
        let mut domains: Vec<String> = list
            .split([',', ' ', '\n'])
            .map(|d| d.trim().trim_start_matches("*.").trim_end_matches('.'))
            .filter(|d| valid_domain(d))
            .map(str::to_ascii_lowercase)
            .collect();
        domains.sort();
        domains.dedup();
        Self(domains)
    }

    pub fn domains(&self) -> &[String] {
        &self.0
    }

    /// The host is listed, or is under a listed domain. An address is let through only when
    /// listed as it is.
    pub fn allows(&self, host: &str) -> bool {
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        if host.is_empty() {
            return false;
        }
        self.0.iter().any(|domain| {
            host == *domain
                || (host.len() > domain.len()
                    && host.ends_with(domain.as_str())
                    && host.as_bytes()[host.len() - domain.len() - 1] == b'.'
                    && !is_address(domain))
        })
    }
}

/// A host name or an IPv4 address, as a list may hold: letters, digits, `-` and `.`.
pub fn valid_domain(domain: &str) -> bool {
    !domain.is_empty()
        && domain.len() <= 253
        && domain
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
        && domain
            .split('.')
            .all(|label| !label.is_empty() && label.len() <= 63 && !label.starts_with('-'))
}

fn is_address(host: &str) -> bool {
    host.parse::<std::net::IpAddr>().is_ok()
}

/// Serves on `listener` until it closes, toward `ports` only (`PORTS`); `log` is told each
/// refusal.
pub fn serve(listener: TcpListener, allow: Allow, ports: &'static [u16], log: fn(&str)) {
    let allow = Arc::new(allow);
    for client in listener.incoming() {
        let Ok(client) = client else { continue };
        let allow = Arc::clone(&allow);
        thread::spawn(move || {
            if let Err(e) = handle(client, &allow, ports, log) {
                log(&format!("proxy: {e}"));
            }
        });
    }
}

/// What a request asks.
#[derive(Debug, PartialEq, Eq)]
pub enum Asked {
    /// `CONNECT host:port`.
    Tunnel {
        host: String,
        port: u16,
    },
    /// A plain HTTP request: where, and its head rewritten for the server.
    Forward {
        host: String,
        port: u16,
        head: Vec<u8>,
    },
    Bad,
}

/// Reads a request's head: its line and headers, up to the blank line.
pub fn parse(head: &[u8]) -> Asked {
    let Ok(text) = std::str::from_utf8(head) else {
        return Asked::Bad;
    };
    let mut lines = text.split("\r\n");
    let Some(first) = lines.next() else {
        return Asked::Bad;
    };
    let mut parts = first.split(' ');
    let (Some(method), Some(target), Some(version), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Asked::Bad;
    };
    if !version.starts_with("HTTP/1.") {
        return Asked::Bad;
    }
    if method == "CONNECT" {
        return match split_host_port(target) {
            Some((host, port)) => Asked::Tunnel { host, port },
            None => Asked::Bad,
        };
    }
    let Some(rest) = target.strip_prefix("http://") else {
        return Asked::Bad;
    };
    let (authority, path) = match rest.find('/') {
        Some(at) => (&rest[..at], &rest[at..]),
        None => (rest, "/"),
    };
    let (host, port) = match authority.contains(':') {
        true => match split_host_port(authority) {
            Some(found) => found,
            None => return Asked::Bad,
        },
        false => (authority.to_ascii_lowercase(), 80),
    };
    if !valid_domain(&host) {
        return Asked::Bad;
    }
    let mut out = format!("{method} {path} {version}\r\n");
    for line in lines {
        if line.is_empty() {
            break;
        }
        let name = line.split(':').next().unwrap_or("").to_ascii_lowercase();
        if name.starts_with("proxy-") || name == "connection" || name == "keep-alive" {
            continue;
        }
        out.push_str(line);
        out.push_str("\r\n");
    }
    out.push_str("Connection: close\r\n\r\n");
    Asked::Forward {
        host,
        port,
        head: out.into_bytes(),
    }
}

fn split_host_port(target: &str) -> Option<(String, u16)> {
    let (host, port) = target.rsplit_once(':')?;
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let port = port.parse::<u16>().ok()?;
    (valid_domain(host) && port > 0).then(|| (host.to_ascii_lowercase(), port))
}

fn handle(mut client: TcpStream, allow: &Allow, ports: &[u16], log: fn(&str)) -> io::Result<()> {
    client.set_read_timeout(Some(HEAD_TIMEOUT))?;
    let (head, rest) = read_head(&mut client)?;
    client.set_read_timeout(None)?;
    match parse(&head) {
        Asked::Bad => {
            client.write_all(b"HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n")?;
        }
        Asked::Tunnel { host, port } | Asked::Forward { host, port, .. }
            if !allow.allows(&host) || !ports.contains(&port) =>
        {
            log(&format!("denied {host}:{port}"));
            client.write_all(
                format!(
                    "HTTP/1.1 403 Forbidden\r\nContent-Type: text/plain\r\nConnection: close\r\n\r\n\
                     {host} is not in this sandbox's allow-list (sherlockos-sandbox)\n"
                )
                .as_bytes(),
            )?;
        }
        Asked::Tunnel { host, port } => {
            let Ok(server) = reach(&host, port) else {
                client.write_all(b"HTTP/1.1 502 Bad Gateway\r\nConnection: close\r\n\r\n")?;
                return Ok(());
            };
            client.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")?;
            let mut server = server;
            server.write_all(&rest)?;
            splice(client, server)?;
        }
        Asked::Forward { host, port, head } => {
            let Ok(mut server) = reach(&host, port) else {
                client.write_all(b"HTTP/1.1 502 Bad Gateway\r\nConnection: close\r\n\r\n")?;
                return Ok(());
            };
            server.write_all(&head)?;
            server.write_all(&rest)?;
            splice(client, server)?;
        }
    }
    Ok(())
}

/// The head, up to its blank line, and what came after it in the same reads.
fn read_head(client: &mut TcpStream) -> io::Result<(Vec<u8>, Vec<u8>)> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let n = client.read(&mut chunk)?;
        if n == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        buffer.extend_from_slice(&chunk[..n]);
        if let Some(at) = buffer.windows(4).position(|w| w == b"\r\n\r\n") {
            let rest = buffer.split_off(at + 4);
            return Ok((buffer, rest));
        }
        if buffer.len() > MAX_HEAD {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "head too long"));
        }
    }
}

fn reach(host: &str, port: u16) -> io::Result<TcpStream> {
    let mut last = io::Error::new(io::ErrorKind::NotFound, "no address");
    for addr in crate::dns::resolve(host, port)? {
        match TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT) {
            Ok(stream) => return Ok(stream),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// Passes the bytes both ways until both sides closed.
fn splice(client: TcpStream, server: TcpStream) -> io::Result<()> {
    let mut client_read = client.try_clone()?;
    let mut server_write = server.try_clone()?;
    let up = thread::spawn(move || {
        let _ = io::copy(&mut client_read, &mut server_write);
        let _ = server_write.shutdown(Shutdown::Write);
    });
    let mut server_read = server;
    let mut client_write = client;
    let _ = io::copy(&mut server_read, &mut client_write);
    let _ = client_write.shutdown(Shutdown::Write);
    let _ = up.join();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_domain_lets_its_subdomains_through_and_nothing_else() {
        let allow =
            Allow::parse("api.anthropic.com, *.github.com registry.npmjs.org., bad_host, 10.0.0.1");
        assert_eq!(
            allow.domains(),
            [
                "10.0.0.1",
                "api.anthropic.com",
                "github.com",
                "registry.npmjs.org"
            ]
        );
        assert!(allow.allows("api.anthropic.com"));
        assert!(allow.allows("API.Anthropic.com."));
        assert!(allow.allows("github.com") && allow.allows("codeload.github.com"));
        assert!(!allow.allows("anthropic.com"));
        assert!(!allow.allows("evilgithub.com"));
        assert!(!allow.allows("github.com.evil.net"));
        assert!(allow.allows("10.0.0.1"));
        assert!(!allow.allows("1.10.0.0.1"));
        assert!(!allow.allows(""));
        assert!(!Allow::default().allows("example.com"));
    }

    #[test]
    fn requests_are_read_as_tunnels_or_rewritten() {
        assert_eq!(
            parse(b"CONNECT api.github.com:443 HTTP/1.1\r\nHost: api.github.com:443\r\n\r\n"),
            Asked::Tunnel {
                host: "api.github.com".into(),
                port: 443
            }
        );
        let Asked::Forward { host, port, head } = parse(
            b"GET http://Example.org/a?b=c HTTP/1.1\r\nHost: example.org\r\nProxy-Authorization: x\r\nConnection: keep-alive\r\nAccept: */*\r\n\r\n",
        ) else {
            panic!("a forward");
        };
        assert_eq!((host.as_str(), port), ("example.org", 80));
        assert_eq!(
            String::from_utf8_lossy(&head),
            "GET /a?b=c HTTP/1.1\r\nHost: example.org\r\nAccept: */*\r\nConnection: close\r\n\r\n"
        );
        assert!(matches!(
            parse(b"GET http://example.org:8080 HTTP/1.1\r\n\r\n"),
            Asked::Forward { port: 8080, .. }
        ));
        assert_eq!(parse(b"GET /local HTTP/1.1\r\n\r\n"), Asked::Bad);
        assert_eq!(parse(b"CONNECT nope HTTP/1.1\r\n\r\n"), Asked::Bad);
        assert_eq!(parse(b"CONNECT a b:443 HTTP/1.1\r\n\r\n"), Asked::Bad);
        assert_eq!(parse(b"GET http://a/ SPDY/3\r\n\r\n"), Asked::Bad);
        assert_eq!(parse(b"GET http://a_b/ HTTP/1.1\r\n\r\n"), Asked::Bad);
        assert_eq!(parse(&[0xff, 0xfe]), Asked::Bad);
    }

    #[test]
    fn the_proxy_refuses_a_domain_not_listed_and_passes_one_listed() {
        // A server on this machine's loopback, listed as `127.0.0.1`, its port the one allowed.
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        thread::spawn(move || {
            for stream in server.incoming() {
                let mut stream = stream.unwrap();
                let mut buffer = [0u8; 1024];
                let n = stream.read(&mut buffer).unwrap();
                let got = String::from_utf8_lossy(&buffer[..n]).into_owned();
                stream
                    .write_all(format!("HTTP/1.1 200 OK\r\n\r\nseen:{got}").as_bytes())
                    .unwrap();
            }
        });
        let ports: &'static [u16] = Box::leak(vec![port].into_boxed_slice());
        let proxy = TcpListener::bind("127.0.0.1:0").unwrap();
        let proxy_addr = proxy.local_addr().unwrap();
        thread::spawn(move || serve(proxy, Allow::parse("127.0.0.1"), ports, |_| {}));

        let ask = |request: String| {
            let mut stream = TcpStream::connect(proxy_addr).unwrap();
            stream.write_all(request.as_bytes()).unwrap();
            let mut answer = String::new();
            stream.read_to_string(&mut answer).unwrap();
            answer
        };
        let denied = ask("CONNECT example.com:443 HTTP/1.1\r\n\r\n".into());
        assert!(denied.starts_with("HTTP/1.1 403"), "{denied}");
        assert!(denied.contains("example.com is not in this sandbox's allow-list"));
        // A listed host on a port not allowed is refused too.
        let port_refused = ask("CONNECT 127.0.0.1:443 HTTP/1.1\r\n\r\n".into());
        assert!(port_refused.starts_with("HTTP/1.1 403"), "{port_refused}");
        assert_eq!(
            ask("NOPE\r\n\r\n".into()),
            "HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n"
        );
        // Plain HTTP, rewritten for the server; a tunnel, passed as it is.
        let forwarded = ask(format!(
            "GET http://127.0.0.1:{port}/page HTTP/1.1\r\nHost: 127.0.0.1\r\nProxy-Connection: keep-alive\r\n\r\n"
        ));
        assert!(
            forwarded.contains("seen:GET /page HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close"),
            "{forwarded}"
        );
        let tunnelled = ask(format!(
            "CONNECT 127.0.0.1:{port} HTTP/1.1\r\n\r\nPING raw bytes"
        ));
        assert!(
            tunnelled.starts_with("HTTP/1.1 200 Connection established\r\n\r\nHTTP/1.1 200 OK"),
            "{tunnelled}"
        );
        assert!(tunnelled.ends_with("seen:PING raw bytes"), "{tunnelled}");
    }

    #[test]
    fn a_tunnel_passes_bytes_both_ways() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = server.local_addr().unwrap();
        thread::spawn(move || {
            let (mut stream, _) = server.accept().unwrap();
            let mut buffer = [0u8; 5];
            stream.read_exact(&mut buffer).unwrap();
            stream.write_all(&buffer).unwrap();
        });
        let (client, mut far) = {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let near = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
            let (far, _) = listener.accept().unwrap();
            (near, far)
        };
        let upstream = TcpStream::connect(addr).unwrap();
        thread::spawn(move || splice(client, upstream));
        far.write_all(b"hello").unwrap();
        let mut back = [0u8; 5];
        far.read_exact(&mut back).unwrap();
        assert_eq!(&back, b"hello");
    }
}
