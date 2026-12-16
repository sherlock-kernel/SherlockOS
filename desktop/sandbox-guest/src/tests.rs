//! The guest and the host's side together, on this machine's loopback: what a sandbox's VM does
//! once the guest is its entrypoint, without the VM.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::thread;
use std::time::Duration;

use crate::agent::{self, Waits};
use crate::client::{self, Event, Session};
use crate::wire::{self, Kind, Request, Status};

const KEY: &[u8] = b"0123456789abcdef";

fn guest() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    thread::spawn(move || agent::serve(listener, KEY.to_vec(), Waits::per_command()));
    addr
}

fn sh(script: &str) -> Request {
    Request {
        argv: vec!["/bin/sh".into(), "-c".into(), script.into()],
        ..Request::default()
    }
}

#[test]
fn a_command_s_output_and_code_come_back() {
    let addr = guest();
    let mut request = sh("echo out; echo err >&2; cat; printf \"$GREETING\"; pwd; exit 3");
    request.env = vec![("GREETING".into(), "bonjour".into())];
    request.cwd = Some("/".into());
    let output = client::run(
        addr,
        KEY,
        &request,
        b"from stdin\n",
        1024,
        Duration::from_secs(10),
    )
    .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "out\nfrom stdin\nbonjour/\n"
    );
    assert_eq!(output.stderr, b"err\n");
    assert_eq!(output.status, Some(Status::Code(3)));
    assert!(!output.timed_out);

    // The bound keeps the first bytes and counts the rest.
    let long = client::run(
        addr,
        KEY,
        &sh("yes | head -c 5000"),
        b"",
        100,
        Duration::from_secs(10),
    )
    .unwrap();
    assert_eq!(long.stdout.len(), 100);
    assert_eq!(long.dropped, 4900);
}

#[test]
fn a_wrong_key_or_program_is_refused() {
    let addr = guest();
    let refused = client::run(
        addr,
        b"wrong-key-000000",
        &sh("true"),
        b"",
        10,
        Duration::from_secs(5),
    );
    assert_eq!(refused.unwrap_err().to_string(), "key refused");
    let missing = Request {
        argv: vec!["/nonexistent/program".into()],
        ..Request::default()
    };
    let error = client::run(addr, KEY, &missing, b"", 10, Duration::from_secs(5)).unwrap_err();
    assert!(
        error.to_string().starts_with("/nonexistent/program:"),
        "{error}"
    );
}

#[test]
fn a_refusal_is_read_whatever_the_host_was_still_writing() {
    // More input than the guest reads of a refused request: it closes with some unread, a
    // reset, and the host's writes fail. The refusal is what the host is told all the same.
    let addr = guest();
    let input = vec![b'x'; 3 << 20];
    let refused = client::run(
        addr,
        b"wrong-key-000000",
        &sh("true"),
        &input,
        10,
        Duration::from_secs(10),
    );
    assert_eq!(refused.unwrap_err().to_string(), "key refused");
    let missing = Request {
        argv: vec!["/nonexistent/program".into()],
        ..Request::default()
    };
    let error = client::run(addr, KEY, &missing, &input, 10, Duration::from_secs(10)).unwrap_err();
    assert!(
        error.to_string().starts_with("/nonexistent/program:"),
        "{error}"
    );
}

#[test]
fn a_guest_that_closes_at_once_on_a_refusal_is_still_heard() {
    // A guest that reads nothing past the key before closing (an image older than its reading):
    // the host's request is cut short by a reset, the refusal read before it.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            stream.write_all(wire::MAGIC).unwrap();
            let mut magic = [0u8; 4];
            stream.read_exact(&mut magic).unwrap();
            wire::read_frame(&mut stream).unwrap();
            wire::write_frame(&mut stream, Kind::Error, b"key refused").unwrap();
        }
    });
    for input in [&b""[..], &[b'x'; 1 << 20]] {
        let refused = client::run(
            addr,
            b"wrong-key-000000",
            &sh("true"),
            input,
            10,
            Duration::from_secs(10),
        );
        assert_eq!(refused.unwrap_err().to_string(), "key refused");
    }
}

#[test]
fn a_command_that_stops_reading_its_input_still_gives_its_code() {
    let addr = guest();
    let output = client::run(
        addr,
        KEY,
        &sh("head -c 10; exit 4"),
        &vec![b'y'; 8 << 20],
        100,
        Duration::from_secs(20),
    )
    .unwrap();
    assert_eq!(output.stdout, b"yyyyyyyyyy");
    assert_eq!(output.status, Some(Status::Code(4)));
}

#[test]
fn a_command_past_its_time_is_killed() {
    let addr = guest();
    let output = client::run(
        addr,
        KEY,
        &sh("sleep 30"),
        b"",
        10,
        Duration::from_millis(300),
    )
    .unwrap();
    assert!(output.timed_out);
    assert_eq!(output.status, None);
}

#[test]
fn a_terminal_has_its_size_and_follows_a_resize() {
    let addr = guest();
    let request = Request {
        tty: Some((100, 30)),
        ..sh("test -t 0 && echo tty; stty size; read line; stty size; echo \"got $line\"; exit 5")
    };
    let mut session = Session::open(addr, KEY, &request).unwrap();
    let mut input = session.input().unwrap();
    session.set_timeout(Some(Duration::from_secs(10))).unwrap();
    let mut seen = String::new();
    let mut status = None;
    let mut resized = false;
    while status.is_none() {
        match session.next_event().unwrap() {
            Event::Stdout(data) => seen.push_str(&String::from_utf8_lossy(&data)),
            Event::Exit(s) => status = Some(s),
            other => panic!("{other:?}"),
        }
        if !resized && seen.contains("30 100") {
            resized = true;
            input.resize(120, 40).unwrap();
            // The size is set before the line that is read after it.
            thread::sleep(Duration::from_millis(100));
            input.write(b"hello\n").unwrap();
        }
    }
    assert!(seen.contains("tty"), "{seen:?}");
    assert!(seen.contains("40 120"), "{seen:?}");
    assert!(seen.contains("got hello"), "{seen:?}");
    assert_eq!(status, Some(Status::Code(5)));
}

#[test]
fn a_signal_reaches_the_command_s_group() {
    let addr = guest();
    let mut session = Session::open(addr, KEY, &sh("echo started; sleep 30 & wait")).unwrap();
    let mut input = session.input().unwrap();
    session.set_timeout(Some(Duration::from_secs(10))).unwrap();
    assert_eq!(
        session.next_event().unwrap(),
        Event::Stdout(b"started\n".to_vec())
    );
    input.signal(libc::SIGTERM).unwrap();
    loop {
        match session.next_event().unwrap() {
            Event::Exit(status) => {
                assert_eq!(status, Status::Signal(libc::SIGTERM));
                break;
            }
            Event::Stdout(_) | Event::Stderr(_) => {}
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn the_capability_to_mount_is_read_from_the_status() {
    // Root in a VM: every capability; a user of the image: none.
    let root = "Name:\tsh\nCapInh:\t0000000000000000\nCapEff:\t000001ffffffffff\n";
    let user = "Name:\tsh\nCapEff:\t0000000000000000\n";
    let dropped = "CapEff:\t000001ffffdfffff\n";
    assert!(agent::effective(root, 21));
    assert!(!agent::effective(user, 21));
    assert!(!agent::effective(dropped, 21));
    assert!(!agent::effective("no such line", 21));
}
