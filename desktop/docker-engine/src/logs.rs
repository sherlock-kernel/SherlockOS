//! A container's logs and when it started (lot L-11), through the same socket and bounds as
//! the rest of the client.

use std::path::Path;

use serde_json::Value;

use crate::{Container, Failure, READ_TIMEOUT, State, clip, request, valid_id};

/// Most lines kept of a log, and the longest line kept.
pub const MAX_LINES: usize = 1000;
const MAX_LINE: usize = 2000;

/// The last `tail` lines (at most `MAX_LINES`) the container `id` wrote on its standard output
/// and error, in their order, without their colors.
pub fn logs(socket: &Path, id: &str, tail: usize) -> Result<Vec<String>, Failure> {
    if !valid_id(id) {
        return Err(Failure::Gone);
    }
    let tail = tail.min(MAX_LINES);
    let path = format!("/containers/{id}/logs?stdout=1&stderr=1&tail={tail}");
    match request(socket, "GET", &path, READ_TIMEOUT) {
        Ok((200, body)) => Ok(lines(&demux(&body), tail)),
        Ok((404, _)) => Err(Failure::Gone),
        Ok((status, body)) => Err(Failure::Refused(crate::message(status, &body))),
        Err(_) => Err(Failure::Silent),
    }
}

/// The bytes of a log: without a terminal, Docker frames each write with 8 bytes (its stream,
/// 0 to 2, three zeros, its length in big endian); with one, it sends them as they are. A body
/// that is not frames from start to end is taken as it is.
pub fn demux(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len());
    let mut rest = body;
    while !rest.is_empty() {
        let Some((head, after)) = rest.split_first_chunk::<8>() else {
            return body.to_vec();
        };
        let length = u32::from_be_bytes([head[4], head[5], head[6], head[7]]) as usize;
        if head[0] > 2 || head[1..4] != [0, 0, 0] || length > after.len() {
            return body.to_vec();
        }
        out.extend_from_slice(&after[..length]);
        rest = &after[length..];
    }
    out
}

/// The last `tail` lines of `bytes`, each cut to `MAX_LINE` characters, without the escape
/// sequences of a terminal (colors, cursor).
pub fn lines(bytes: &[u8], tail: usize) -> Vec<String> {
    let text = String::from_utf8_lossy(bytes);
    let mut found: Vec<String> = text
        .split('\n')
        .map(|line| clip(&plain(line.trim_end_matches('\r')), MAX_LINE))
        .collect();
    if found.last().is_some_and(String::is_empty) {
        found.pop();
    }
    let skip = found.len().saturating_sub(tail);
    found.split_off(skip)
}

/// `line` without its CSI escape sequences (`ESC [ … letter`) and other control characters,
/// tabs kept.
fn plain(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => {
                if chars.next_if_eq(&'[').is_some() {
                    while chars.next().is_some_and(|c| !('@'..='~').contains(&c)) {}
                }
            }
            '\t' => out.push(c),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// When each running container of `containers` started, asked of Docker one by one
/// (`GET /containers/{id}/json`); the others keep `None`.
pub fn started(socket: &Path, containers: &mut [Container]) {
    for container in containers.iter_mut().filter(|c| c.state == State::Running) {
        let path = format!("/containers/{}/json", container.id);
        container.started = match request(socket, "GET", &path, READ_TIMEOUT) {
            Ok((200, body)) => serde_json::from_slice::<Value>(&body)
                .ok()
                .and_then(|v| seconds(v.get("State")?.get("StartedAt")?.as_str()?)),
            _ => None,
        };
    }
}

/// Seconds since 1970 of an RFC 3339 time as Docker writes it
/// (`2026-12-09T10:21:33.123456789Z`, or with an offset). `None` for anything else, and for
/// Docker's zero time (year 1).
pub fn seconds(text: &str) -> Option<i64> {
    let number = |s: &str| -> Option<i64> {
        (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse().ok())
            .flatten()
    };
    let (date, time) = text.split_once('T')?;
    let mut parts = date.splitn(3, '-');
    let (year, month, day) = (
        number(parts.next()?)?,
        number(parts.next()?)?,
        number(parts.next()?)?,
    );
    if year < 1970 || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let (clock, offset) = match time.strip_suffix('Z') {
        Some(clock) => (clock, 0),
        None => {
            let at = time.rfind(['+', '-'])?;
            let (clock, zone) = time.split_at(at);
            let (hours, minutes) = zone[1..].split_once(':')?;
            let offset = number(hours)? * 3600 + number(minutes)? * 60;
            (
                clock,
                if zone.starts_with('-') {
                    -offset
                } else {
                    offset
                },
            )
        }
    };
    let clock = clock.split('.').next()?;
    let mut parts = clock.splitn(3, ':');
    let (hour, minute, second) = (
        number(parts.next()?)?,
        number(parts.next()?)?,
        number(parts.next()?)?,
    );
    if hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    Some(days(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second - offset)
}

/// Days since 1970-01-01 of a date of the Gregorian calendar (Howard Hinnant's algorithm).
fn days(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let of_cycle = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    era * 146_097 + of_cycle - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame of Docker's multiplexed stream.
    fn frame(stream: u8, text: &str) -> Vec<u8> {
        let mut out = vec![stream, 0, 0, 0];
        out.extend_from_slice(&(text.len() as u32).to_be_bytes());
        out.extend_from_slice(text.as_bytes());
        out
    }

    #[test]
    fn a_log_is_read_framed_or_raw_and_cut_to_its_tail() {
        let mut body = frame(1, "ready on :3000\n");
        body.extend(frame(2, "\u{1b}[31mwarn\u{1b}[0m: slow\r\n"));
        body.extend(frame(1, "GET /\n"));
        assert_eq!(
            lines(&demux(&body), 10),
            ["ready on :3000", "warn: slow", "GET /"]
        );
        assert_eq!(lines(&demux(&body), 2), ["warn: slow", "GET /"]);
        // With a terminal: no frames, the bytes as they are.
        assert_eq!(demux(b"plain text\n"), b"plain text\n");
        // A frame longer than what came: taken as it is.
        let mut cut = frame(1, "abc");
        cut.truncate(9);
        assert_eq!(demux(&cut), cut);
        assert!(lines(b"", 10).is_empty());
        let long = "x".repeat(5000);
        assert_eq!(lines(long.as_bytes(), 1)[0].len(), MAX_LINE);
    }

    #[test]
    fn docker_s_times_are_read_to_the_second() {
        assert_eq!(seconds("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(
            seconds("2026-12-09T10:21:33.123456789Z"),
            Some(1_796_811_693)
        );
        assert_eq!(seconds("2026-12-09T11:21:33.5+01:00"), Some(1_796_811_693));
        assert_eq!(seconds("2000-02-29T00:00:00-00:30"), Some(951_784_200));
        assert_eq!(seconds("0001-01-01T00:00:00Z"), None, "Docker's zero time");
        assert_eq!(seconds("yesterday"), None);
        assert_eq!(seconds("2026-13-01T00:00:00Z"), None);
    }
}
