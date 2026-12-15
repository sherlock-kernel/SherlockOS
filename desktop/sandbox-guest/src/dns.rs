//! A small resolver for the proxy: the guest is linked statically, and glibc's static
//! `getaddrinfo` loads its NSS modules at run time, which the proxy's empty root has not (it
//! crashed). Names are read from `/etc/hosts`, then asked of `/etc/resolv.conf`'s servers: A
//! then AAAA over UDP, TCP when the answer is cut.

use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream, UdpSocket};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(3);
const A: u16 = 1;
const AAAA: u16 = 28;

/// The addresses of `host`, IPv4 first.
pub fn resolve(host: &str, port: u16) -> io::Result<Vec<SocketAddr>> {
    if let Ok(ip) = host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .parse::<IpAddr>()
    {
        return Ok(vec![SocketAddr::new(ip, port)]);
    }
    let hosts = std::fs::read_to_string("/etc/hosts").unwrap_or_default();
    let listed = in_hosts(&hosts, host);
    if !listed.is_empty() {
        return Ok(listed
            .into_iter()
            .map(|ip| SocketAddr::new(ip, port))
            .collect());
    }
    let conf = std::fs::read_to_string("/etc/resolv.conf").unwrap_or_default();
    let servers = nameservers(&conf);
    let mut last = io::Error::new(io::ErrorKind::NotFound, format!("{host}: no address"));
    for server in servers {
        let mut found = Vec::new();
        for kind in [A, AAAA] {
            match ask(server, host, kind) {
                Ok(ips) => found.extend(ips),
                Err(e) => last = e,
            }
        }
        if !found.is_empty() {
            return Ok(found
                .into_iter()
                .map(|ip| SocketAddr::new(ip, port))
                .collect());
        }
    }
    Err(last)
}

/// The addresses `/etc/hosts` gives a name.
pub fn in_hosts(text: &str, host: &str) -> Vec<IpAddr> {
    text.lines()
        .map(|l| l.split('#').next().unwrap_or(""))
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let ip = fields.next()?.parse::<IpAddr>().ok()?;
            fields
                .any(|name| name.eq_ignore_ascii_case(host))
                .then_some(ip)
        })
        .collect()
}

/// `nameserver` lines, three at most as the C library reads them.
pub fn nameservers(text: &str) -> Vec<IpAddr> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            (fields.next()? == "nameserver").then_some(())?;
            fields.next()?.parse().ok()
        })
        .take(3)
        .collect()
}

fn ask(server: IpAddr, host: &str, kind: u16) -> io::Result<Vec<IpAddr>> {
    let id = (std::process::id() as u16) ^ (kind.wrapping_mul(7919));
    let query = query(id, host, kind)?;
    let bind: SocketAddr = match server {
        IpAddr::V4(_) => (Ipv4Addr::UNSPECIFIED, 0).into(),
        IpAddr::V6(_) => (Ipv6Addr::UNSPECIFIED, 0).into(),
    };
    let socket = UdpSocket::bind(bind)?;
    socket.set_read_timeout(Some(TIMEOUT))?;
    socket.connect((server, 53))?;
    let mut answer = vec![0u8; 1500];
    let mut got = None;
    for _ in 0..2 {
        socket.send(&query)?;
        if let Ok(n) = socket.recv(&mut answer) {
            got = Some(n);
            break;
        }
    }
    let n = got.ok_or_else(|| io::Error::new(io::ErrorKind::TimedOut, "no answer"))?;
    match parse(&answer[..n], id) {
        Ok(Answer::Truncated) => ask_tcp(server, &query, id),
        Ok(Answer::Addresses(ips)) => Ok(ips),
        Err(e) => Err(e),
    }
}

fn ask_tcp(server: IpAddr, query: &[u8], id: u16) -> io::Result<Vec<IpAddr>> {
    let mut stream = TcpStream::connect_timeout(&SocketAddr::new(server, 53), TIMEOUT)?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    let len = u16::try_from(query.len()).map_err(|_| io::Error::other("query too long"))?;
    stream.write_all(&len.to_be_bytes())?;
    stream.write_all(query)?;
    let mut len = [0u8; 2];
    stream.read_exact(&mut len)?;
    let mut answer = vec![0u8; u16::from_be_bytes(len) as usize];
    stream.read_exact(&mut answer)?;
    match parse(&answer, id)? {
        Answer::Addresses(ips) => Ok(ips),
        Answer::Truncated => Err(io::Error::other("truncated over TCP")),
    }
}

/// A question for `host`, recursion desired.
pub fn query(id: u16, host: &str, kind: u16) -> io::Result<Vec<u8>> {
    let mut out = Vec::with_capacity(32 + host.len());
    out.extend_from_slice(&id.to_be_bytes());
    out.extend_from_slice(&[0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0]);
    for label in host.trim_end_matches('.').split('.') {
        let len = u8::try_from(label.len())
            .ok()
            .filter(|l| (1..=63).contains(l))
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "bad name"))?;
        out.push(len);
        out.extend_from_slice(label.as_bytes());
    }
    out.push(0);
    out.extend_from_slice(&kind.to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes());
    Ok(out)
}

#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    Addresses(Vec<IpAddr>),
    Truncated,
}

/// The A and AAAA records of an answer (a CNAME's target's included, as servers send them).
pub fn parse(bytes: &[u8], id: u16) -> io::Result<Answer> {
    let bad = || io::Error::new(io::ErrorKind::InvalidData, "bad DNS answer");
    if bytes.len() < 12 || u16::from_be_bytes([bytes[0], bytes[1]]) != id {
        return Err(bad());
    }
    if bytes[2] & 0x02 != 0 {
        return Ok(Answer::Truncated);
    }
    let rcode = bytes[3] & 0x0f;
    if rcode == 3 {
        return Err(io::Error::new(io::ErrorKind::NotFound, "no such name"));
    }
    if rcode != 0 {
        return Err(io::Error::other(format!("DNS error {rcode}")));
    }
    let questions = u16::from_be_bytes([bytes[4], bytes[5]]);
    let answers = u16::from_be_bytes([bytes[6], bytes[7]]);
    let mut at = 12;
    for _ in 0..questions {
        at = skip_name(bytes, at).ok_or_else(bad)? + 4;
    }
    let mut ips = Vec::new();
    for _ in 0..answers {
        at = skip_name(bytes, at).ok_or_else(bad)?;
        let fixed = bytes.get(at..at + 10).ok_or_else(bad)?;
        let kind = u16::from_be_bytes([fixed[0], fixed[1]]);
        let len = u16::from_be_bytes([fixed[8], fixed[9]]) as usize;
        let data = bytes.get(at + 10..at + 10 + len).ok_or_else(bad)?;
        match (kind, data.len()) {
            (A, 4) => ips.push(IpAddr::from(<[u8; 4]>::try_from(data).map_err(|_| bad())?)),
            (AAAA, 16) => ips.push(IpAddr::from(<[u8; 16]>::try_from(data).map_err(|_| bad())?)),
            _ => {}
        }
        at += 10 + len;
    }
    Ok(Answer::Addresses(ips))
}

/// Where the name at `at` ends: labels, or a pointer that ends it.
fn skip_name(bytes: &[u8], mut at: usize) -> Option<usize> {
    loop {
        let len = *bytes.get(at)?;
        match len {
            0 => return Some(at + 1),
            l if l & 0xc0 == 0xc0 => return Some(at + 2),
            l => at += 1 + l as usize,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_files_are_read() {
        let hosts = "127.0.0.1 localhost\n10.89.0.2 sbx-proxy proxy # the proxy\n::1 localhost\n";
        assert_eq!(
            in_hosts(hosts, "proxy"),
            ["10.89.0.2".parse::<IpAddr>().unwrap()]
        );
        assert_eq!(in_hosts(hosts, "localhost").len(), 2);
        assert!(in_hosts(hosts, "the").is_empty());
        let conf = "search dns.podman\nnameserver 10.89.4.1\nnameserver fe80::1\nnameserver bad\n";
        assert_eq!(nameservers(conf).len(), 2);
    }

    #[test]
    fn a_question_is_written_and_its_answer_read() {
        let q = query(0x1234, "api.github.com.", A).unwrap();
        assert_eq!(&q[..4], &[0x12, 0x34, 0x01, 0x00]);
        assert_eq!(&q[12..16], b"\x03api");
        assert!(query(1, "a..b", A).is_err());
        // The question, then a CNAME (a pointer to the question's name) and an A record.
        let mut answer = q.clone();
        answer[2] = 0x81;
        answer[3] = 0x80;
        answer[7] = 2;
        answer.extend_from_slice(&[0xc0, 12, 0, 5, 0, 1, 0, 0, 0, 60, 0, 2, 0xc0, 12]);
        answer.extend_from_slice(&[0xc0, 12, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 140, 82, 121, 6]);
        assert_eq!(
            parse(&answer, 0x1234).unwrap(),
            Answer::Addresses(vec!["140.82.121.6".parse().unwrap()])
        );
        assert!(parse(&answer, 0x9999).is_err());
        let mut cut = answer.clone();
        cut[2] |= 0x02;
        assert_eq!(parse(&cut, 0x1234).unwrap(), Answer::Truncated);
        let mut missing = q.clone();
        missing[3] = 0x83;
        assert_eq!(
            parse(&missing, 0x1234).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        assert!(parse(&answer[..answer.len() - 2], 0x1234).is_err());
        assert_eq!(
            resolve("10.0.0.1", 443).unwrap(),
            ["10.0.0.1:443".parse::<SocketAddr>().unwrap()]
        );
    }
}
