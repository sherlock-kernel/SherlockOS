//! iCalendar (RFC 5545) as iCloud's CalDAV gives it, for lot IC-11: the events of a calendar
//! object (`VEVENT`, with their `RRULE`, `RDATE`, `EXDATE` and the occurrences changed by a
//! `RECURRENCE-ID`) and its zones (`VTIMEZONE`). `occurrences` gives each occurrence that meets
//! a window as instants (or dates for a day's events), in the user's zone for a floating time.
//!
//! What comes from Apple is untrusted: the text is bounded, the lines unfolded, the values
//! unescaped, every number checked; a component that cannot be read is left out, never a panic.

use std::collections::HashMap;

use crate::rrule::{DAY, Rule, Until, civil_from_days, days_from_civil};

/// The longest calendar object read, and its most events.
const MAX_OBJECT: usize = 2 * 1024 * 1024;
const MAX_EVENTS: usize = 2_000;
/// The longest title or place kept, in characters.
const MAX_TEXT: usize = 256;
/// Dates kept: from 1600 (Outlook starts its zones' rules in 1601) to 2200.
const FIRST_DAY: i64 = -135_140;
const LAST_DAY: i64 = 84_370;

/// The offsets of the zones an event names.
pub trait Zones {
    /// The offset east of UTC, in seconds, of the IANA zone `zone` (`Europe/Paris`) at `unix`;
    /// `None` when the zone is unknown.
    fn offset(&self, zone: &str, unix: i64) -> Option<i32>;
    /// The user's own zone's offset at `unix`: floating times and the day's events are in it.
    fn local(&self, unix: i64) -> i32;
}

/// UTC everywhere: the tests', and a computer without zones.
pub struct Utc;

impl Zones for Utc {
    fn offset(&self, zone: &str, _unix: i64) -> Option<i32> {
        matches!(zone, "UTC" | "Etc/UTC" | "GMT").then_some(0)
    }
    fn local(&self, _unix: i64) -> i32 {
        0
    }
}

/// A moment as written: a date, or a wall-clock time in UTC, in a zone, or floating.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum When {
    /// Days since 1970-01-01.
    Date(i64),
    /// Naive seconds since 1970-01-01 in `zone`.
    Time { naive: i64, zone: Zone },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Zone {
    Utc,
    /// No zone: the user's.
    Floating,
    /// `TZID`.
    Named(String),
}

/// One `VEVENT`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub uid: String,
    pub summary: String,
    pub location: String,
    pub start: When,
    pub end: Option<When>,
    /// `DURATION`, in seconds.
    pub duration: Option<i64>,
    pub rule: Option<Rule>,
    pub rdates: Vec<When>,
    pub exdates: Vec<When>,
    pub recurrence_id: Option<When>,
    /// `STATUS:CANCELLED`.
    pub cancelled: bool,
}

/// One onset of a `VTIMEZONE`'s `STANDARD` or `DAYLIGHT`.
#[derive(Debug, Clone)]
struct Observance {
    /// Naive, in the offset before it.
    start: i64,
    rule: Option<Rule>,
    rdates: Vec<i64>,
    from: i32,
    to: i32,
}

/// A calendar object read: its events and the zones it defines.
#[derive(Debug, Clone, Default)]
pub struct Object {
    pub events: Vec<Event>,
    zones: HashMap<String, Vec<Observance>>,
}

/// One occurrence of an event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Occurrence {
    pub uid: String,
    pub summary: String,
    pub location: String,
    /// Seconds since the epoch; for a day's event, the first day at 00:00 UTC (`all_day`).
    pub start: i64,
    /// The end, excluded: for a day's event, the day after the last at 00:00 UTC.
    pub end: i64,
    pub all_day: bool,
}

/// A content line: its name in upper case, its parameters, its value.
struct Line<'a> {
    name: String,
    params: Vec<(String, String)>,
    value: &'a str,
}

impl Line<'_> {
    fn param(&self, name: &str) -> Option<&str> {
        self.params
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
}

/// The lines of `text`, unfolded (a line that starts with a space or a tab goes on the one
/// before).
fn unfold(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for raw in text.split('\n') {
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(rest) = raw.strip_prefix([' ', '\t'])
            && let Some(last) = lines.last_mut()
        {
            last.push_str(rest);
            continue;
        }
        if !raw.is_empty() {
            lines.push(raw.to_owned());
        }
    }
    lines
}

fn parse_line(line: &str) -> Option<Line<'_>> {
    // The value starts at the first `:` outside quotes.
    let mut quoted = false;
    let colon = line.char_indices().find_map(|(i, c)| match c {
        '"' => {
            quoted = !quoted;
            None
        }
        ':' if !quoted => Some(i),
        _ => None,
    })?;
    let (head, value) = (&line[..colon], &line[colon + 1..]);
    let mut parts = head.split(';');
    let name = parts.next()?.trim().to_ascii_uppercase();
    let params = parts
        .filter_map(|p| p.split_once('='))
        .map(|(k, v)| {
            (
                k.trim().to_ascii_uppercase(),
                v.trim().trim_matches('"').to_owned(),
            )
        })
        .collect();
    Some(Line {
        name,
        params,
        value,
    })
}

/// A `TEXT` value unescaped, without control characters, bounded.
fn text(value: &str) -> String {
    let mut out = String::new();
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        let c = match c {
            '\\' => match chars.next() {
                Some('n' | 'N') => ' ',
                Some(other) => other,
                None => break,
            },
            c if c.is_control() => ' ',
            c => c,
        };
        out.push(c);
    }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    out.chars().take(MAX_TEXT).collect()
}

fn digits(text: &str, at: usize, len: usize) -> Option<i64> {
    let part = text.get(at..at + len)?;
    part.bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| part.parse().ok())
        .flatten()
}

/// `YYYYMMDD`, in days.
fn date(text: &str) -> Option<i64> {
    let (year, month, day) = (
        digits(text, 0, 4)?,
        digits(text, 4, 2)?,
        digits(text, 6, 2)?,
    );
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let days = days_from_civil(year, month as u32, day as u32);
    (civil_from_days(days) == (year, month as u32, day as u32)
        && (FIRST_DAY..=LAST_DAY).contains(&days))
    .then_some(days)
}

/// `YYYYMMDDTHHMMSS[Z]`, naive seconds, and whether it is UTC.
fn date_time(text: &str) -> Option<(i64, bool)> {
    let day = date(text)?;
    if text.as_bytes().get(8) != Some(&b'T') {
        return None;
    }
    let (hour, minute, second) = (
        digits(text, 9, 2)?,
        digits(text, 11, 2)?,
        digits(text, 13, 2)?,
    );
    if hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    let utc = match &text[15..] {
        "Z" | "z" => true,
        "" => false,
        _ => return None,
    };
    Some((day * DAY + hour * 3600 + minute * 60 + second.min(59), utc))
}

/// A `DATE` or `DATE-TIME` value with its `TZID`.
fn when(value: &str, line: &Line<'_>) -> Option<When> {
    let value = value.trim();
    if line.param("VALUE") == Some("DATE") || value.len() == 8 {
        return date(value).map(When::Date);
    }
    let (naive, utc) = date_time(value)?;
    let zone = match (utc, line.param("TZID")) {
        (true, _) => Zone::Utc,
        (false, Some(tzid)) if !tzid.is_empty() && tzid.len() <= 128 => {
            Zone::Named(tzid.trim_start_matches('/').to_owned())
        }
        _ => Zone::Floating,
    };
    Some(When::Time { naive, zone })
}

/// `DURATION` (`P1D`, `PT1H30M`, `-PT15M`, `P2W`), in seconds.
fn duration(value: &str) -> Option<i64> {
    let value = value.trim();
    let (sign, rest) = match value.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, value.trim_start_matches('+')),
    };
    let mut rest = rest.strip_prefix('P')?;
    let mut total = 0i64;
    let mut in_time = false;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix('T') {
            in_time = true;
            rest = after;
            continue;
        }
        let len = rest.find(|c: char| !c.is_ascii_digit())?;
        let number: i64 = rest[..len].parse().ok()?;
        let unit = rest[len..].chars().next()?;
        let seconds = match (unit, in_time) {
            ('W', false) => 7 * DAY,
            ('D', false) => DAY,
            ('H', true) => 3600,
            ('M', true) => 60,
            ('S', true) => 1,
            _ => return None,
        };
        total = total.checked_add(number.checked_mul(seconds)?)?;
        rest = &rest[len + 1..];
    }
    (total <= 400 * DAY).then_some(sign * total)
}

/// `±HHMM[SS]`, in seconds east.
fn utc_offset(value: &str) -> Option<i32> {
    let value = value.trim();
    let sign = match value.as_bytes().first()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let hours = digits(value, 1, 2)?;
    let minutes = digits(value, 3, 2)?;
    let seconds = digits(value, 5, 2).unwrap_or(0);
    (hours <= 18 && minutes < 60)
        .then(|| sign * i32::try_from(hours * 3600 + minutes * 60 + seconds).unwrap_or(0))
}

impl Object {
    /// Reads a calendar object; what cannot be read is left out.
    pub fn parse(text: &str) -> Self {
        let mut object = Self::default();
        if text.len() > MAX_OBJECT {
            return object;
        }
        let lines = unfold(text);
        let mut stack: Vec<String> = Vec::new();
        let mut event: Option<Vec<Line<'_>>> = None;
        let mut zone_id: Option<String> = None;
        let mut observance: Option<Vec<Line<'_>>> = None;
        for raw in &lines {
            let Some(line) = parse_line(raw) else {
                continue;
            };
            match line.name.as_str() {
                "BEGIN" => {
                    let component = line.value.trim().to_ascii_uppercase();
                    match (stack.last().map(String::as_str), component.as_str()) {
                        (Some("VCALENDAR"), "VEVENT") => event = Some(Vec::new()),
                        (Some("VTIMEZONE"), "STANDARD" | "DAYLIGHT") => {
                            observance = Some(Vec::new());
                        }
                        _ => {}
                    }
                    stack.push(component);
                    if stack.len() > 8 {
                        return object;
                    }
                }
                "END" => match stack.pop().as_deref() {
                    Some("VEVENT") => {
                        if let Some(found) = event.take().and_then(|l| read_event(&l))
                            && object.events.len() < MAX_EVENTS
                        {
                            object.events.push(found);
                        }
                    }
                    Some("STANDARD" | "DAYLIGHT") => {
                        if let (Some(id), Some(found)) = (
                            zone_id.as_ref(),
                            observance.take().and_then(|l| read_observance(&l)),
                        ) {
                            object.zones.entry(id.clone()).or_default().push(found);
                        }
                    }
                    Some("VTIMEZONE") => zone_id = None,
                    _ => {}
                },
                _ => {
                    let inside = stack.last().map(String::as_str);
                    if let (Some("VEVENT"), Some(lines)) = (inside, event.as_mut()) {
                        lines.push(line);
                    } else if let (Some("STANDARD" | "DAYLIGHT"), Some(lines)) =
                        (inside, observance.as_mut())
                    {
                        lines.push(line);
                    } else if inside == Some("VTIMEZONE") && line.name == "TZID" {
                        zone_id = Some(line.value.trim().trim_start_matches('/').to_owned());
                    }
                }
            }
        }
        object
    }

    /// The offset of `zone` at the naive time `naive`, from the zones of the computer, then the
    /// object's own `VTIMEZONE`, else the user's (a zone unknown is taken as floating).
    fn offset_at(&self, zone: &Zone, naive: i64, zones: &dyn Zones) -> i32 {
        // An offset of a naive time: the zone's at the instant that the first guess gives,
        // checked once more around a change of offset.
        let solve = |offset: &dyn Fn(i64) -> Option<i32>| -> Option<i32> {
            let first = offset(naive)?;
            let second = offset(naive - i64::from(first))?;
            if second == first {
                return Some(first);
            }
            let third = offset(naive - i64::from(second))?;
            Some(if third == second {
                second
            } else {
                first.max(second)
            })
        };
        match zone {
            Zone::Utc => 0,
            Zone::Floating => solve(&|u| Some(zones.local(u))).unwrap_or(0),
            Zone::Named(name) => solve(&|u| zones.offset(name, u))
                .or_else(|| {
                    let observances = self.zones.get(name)?;
                    solve(&|u| own_offset(observances, u))
                })
                .unwrap_or_else(|| solve(&|u| Some(zones.local(u))).unwrap_or(0)),
        }
    }

    /// `when` as an instant (a date at 00:00 UTC).
    fn instant(&self, when: &When, zones: &dyn Zones) -> i64 {
        match when {
            When::Date(days) => days * DAY,
            When::Time { naive, zone } => naive - i64::from(self.offset_at(zone, *naive, zones)),
        }
    }

    /// Every occurrence of the object's events that meets `[from, to)` (instants; a day's
    /// event meets it by the user's own days).
    pub fn occurrences(&self, from: i64, to: i64, zones: &dyn Zones) -> Vec<Occurrence> {
        let mut found = Vec::new();
        let overrides: Vec<&Event> = self
            .events
            .iter()
            .filter(|e| e.recurrence_id.is_some())
            .collect();
        for event in &self.events {
            if event.recurrence_id.is_some() {
                if !event.cancelled {
                    found.extend(self.occurrence(event, &event.start, from, to, zones));
                }
                continue;
            }
            if event.cancelled {
                continue;
            }
            let replaced: Vec<i64> = overrides
                .iter()
                .filter(|o| o.uid == event.uid)
                .filter_map(|o| o.recurrence_id.as_ref())
                .map(|w| self.instant(w, zones))
                .collect();
            let excluded: Vec<i64> = event
                .exdates
                .iter()
                .map(|w| self.instant(w, zones))
                .collect();
            for start in self.starts(event, to, zones) {
                let at = self.instant(&start, zones);
                if replaced.contains(&at) || excluded.contains(&at) {
                    continue;
                }
                found.extend(self.occurrence(event, &start, from, to, zones));
            }
        }
        found
    }

    /// The starts of `event`'s occurrences, its rule's and its `RDATE`s, before `to`.
    fn starts(&self, event: &Event, to: i64, zones: &dyn Zones) -> Vec<When> {
        let (naive, zone) = match &event.start {
            When::Date(days) => (days * DAY, None),
            When::Time { naive, zone } => (*naive, Some(zone)),
        };
        let mut starts = vec![naive];
        if let Some(rule) = &event.rule {
            let until = rule.until.map(|until| match until {
                Until::Date(days) => days * DAY + DAY - 1,
                Until::Naive(t) => t,
                Until::Utc(t) => match zone {
                    Some(zone) => t + i64::from(self.offset_at(zone, t, zones)),
                    None => t + i64::from(zones.local(t)),
                },
            });
            // Naive times run a day ahead of instants at most.
            starts = rule.expand(naive, until, to.saturating_add(2 * DAY));
        }
        let mut whens: Vec<When> = starts
            .into_iter()
            .map(|naive| match zone {
                None => When::Date(naive.div_euclid(DAY)),
                Some(zone) => When::Time {
                    naive,
                    zone: zone.clone(),
                },
            })
            .collect();
        whens.extend(event.rdates.iter().cloned());
        whens.dedup();
        whens
    }

    /// The occurrence of `event` that starts at `start`, if it meets `[from, to)`.
    fn occurrence(
        &self,
        event: &Event,
        start: &When,
        from: i64,
        to: i64,
        zones: &dyn Zones,
    ) -> Option<Occurrence> {
        let wall = |w: &When| match w {
            When::Date(days) => days * DAY,
            When::Time { naive, .. } => *naive,
        };
        // The length on the wall clock, as written: an hour stays an hour across a change of
        // offset, a day's event keeps its days.
        let length = match (&event.end, event.duration) {
            (Some(end), _) => (wall(end) - wall(&event.start)).max(0),
            (None, Some(duration)) => duration.max(0),
            (None, None) if matches!(event.start, When::Date(_)) => DAY,
            (None, None) => 0,
        };
        let (begin, finish, all_day) = match start {
            When::Date(days) => {
                let end_day = days + (length / DAY).max(1);
                (days * DAY, end_day * DAY, true)
            }
            When::Time { naive, zone } => {
                let begin = self.instant(start, zones);
                let end_wall = When::Time {
                    naive: naive + length,
                    zone: zone.clone(),
                };
                (begin, self.instant(&end_wall, zones).max(begin), false)
            }
        };
        // A day's event meets the window by the user's days.
        let (meets_from, meets_to) = if all_day {
            (
                begin - i64::from(zones.local(begin)),
                finish - i64::from(zones.local(finish)),
            )
        } else {
            (begin, finish)
        };
        let meets =
            meets_from < to && (meets_to > from || (meets_to == meets_from && meets_from >= from));
        meets.then(|| Occurrence {
            uid: event.uid.clone(),
            summary: event.summary.clone(),
            location: event.location.clone(),
            start: begin,
            end: finish,
            all_day,
        })
    }
}

/// The offset at `unix` from a `VTIMEZONE`'s observances: the last onset before it.
fn own_offset(observances: &[Observance], unix: i64) -> Option<i32> {
    let mut best: Option<(i64, i32)> = None;
    for o in observances {
        let before = unix + i64::from(o.from) + 1;
        let mut onsets = match &o.rule {
            Some(rule) => {
                let until = rule.until.map(|u| match u {
                    Until::Date(d) => d * DAY + DAY - 1,
                    Until::Naive(t) => t,
                    Until::Utc(t) => t + i64::from(o.from),
                });
                rule.expand(o.start, until, before)
            }
            None => vec![o.start],
        };
        onsets.extend(o.rdates.iter().copied());
        for onset in onsets {
            let at = onset - i64::from(o.from);
            if at <= unix && best.is_none_or(|(b, _)| at > b) {
                best = Some((at, o.to));
            }
        }
    }
    best.map(|(_, offset)| offset).or_else(|| {
        // Before every onset: the earliest one's offset before it.
        observances.iter().min_by_key(|o| o.start).map(|o| o.from)
    })
}

fn read_rule(line: &Line<'_>) -> Option<Rule> {
    Rule::parse(line.value, |value| {
        if value.len() == 8 {
            return date(value).map(Until::Date);
        }
        let (naive, utc) = date_time(value)?;
        Some(if utc {
            Until::Utc(naive)
        } else {
            Until::Naive(naive)
        })
    })
}

fn read_event(lines: &[Line<'_>]) -> Option<Event> {
    let mut event = Event {
        uid: String::new(),
        summary: String::new(),
        location: String::new(),
        start: When::Date(0),
        end: None,
        duration: None,
        rule: None,
        rdates: Vec::new(),
        exdates: Vec::new(),
        recurrence_id: None,
        cancelled: false,
    };
    let mut start = None;
    for line in lines {
        let many = |line: &Line<'_>| -> Vec<When> {
            line.value
                .split(',')
                .take(1000)
                .filter_map(|v| when(v, line))
                .collect()
        };
        match line.name.as_str() {
            "UID" => event.uid = line.value.trim().chars().take(MAX_TEXT).collect(),
            "SUMMARY" => event.summary = text(line.value),
            "LOCATION" => event.location = text(line.value),
            "DTSTART" => start = when(line.value, line),
            "DTEND" => event.end = when(line.value, line),
            "DURATION" => event.duration = duration(line.value),
            "RRULE" => event.rule = read_rule(line),
            "RDATE" if line.param("VALUE") != Some("PERIOD") => event.rdates.extend(many(line)),
            "EXDATE" => event.exdates.extend(many(line)),
            "RECURRENCE-ID" => event.recurrence_id = when(line.value, line),
            "STATUS" => event.cancelled = line.value.trim().eq_ignore_ascii_case("CANCELLED"),
            _ => {}
        }
    }
    event.start = start?;
    // An end before the start, or of another kind, is no end.
    if let Some(end) = &event.end {
        let same_kind = matches!(
            (&event.start, end),
            (When::Date(_), When::Date(_)) | (When::Time { .. }, When::Time { .. })
        );
        if !same_kind {
            event.end = None;
        }
    }
    Some(event)
}

fn read_observance(lines: &[Line<'_>]) -> Option<Observance> {
    let mut start = None;
    let (mut from, mut to) = (None, None);
    let mut rule = None;
    let mut rdates = Vec::new();
    for line in lines {
        match line.name.as_str() {
            "DTSTART" => start = date_time(line.value.trim()).map(|(naive, _)| naive),
            "TZOFFSETFROM" => from = utc_offset(line.value),
            "TZOFFSETTO" => to = utc_offset(line.value),
            "RRULE" => rule = read_rule(line),
            "RDATE" => rdates.extend(
                line.value
                    .split(',')
                    .take(1000)
                    .filter_map(|v| date_time(v.trim()).map(|(naive, _)| naive)),
            ),
            _ => {}
        }
    }
    let to = to?;
    Some(Observance {
        start: start?,
        rule,
        rdates,
        from: from.unwrap_or(to),
        to,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Paris by its rules (CET, CEST from the last Sunday of March at 02:00 to the last Sunday
    /// of October at 03:00), and the user in Paris too.
    struct Paris;

    fn paris(unix: i64) -> i32 {
        let (year, _, _) = civil_from_days(unix.div_euclid(DAY));
        let last_sunday = |month: u32| {
            let last = days_from_civil(year, month, 31);
            last - i64::from(crate::rrule::weekday(last) % 7)
        };
        let begins = last_sunday(3) * DAY + 3600;
        let ends = last_sunday(10) * DAY + 3600;
        if (begins..ends).contains(&unix) {
            7200
        } else {
            3600
        }
    }

    impl Zones for Paris {
        fn offset(&self, zone: &str, unix: i64) -> Option<i32> {
            match zone {
                "Europe/Paris" => Some(paris(unix)),
                "America/New_York" => Some(-5 * 3600),
                "UTC" => Some(0),
                _ => None,
            }
        }
        fn local(&self, unix: i64) -> i32 {
            paris(unix)
        }
    }

    fn unix(year: i64, month: u32, day: u32, hour: i64, minute: i64) -> i64 {
        days_from_civil(year, month, day) * DAY + hour * 3600 + minute * 60
    }

    const WRAP: &str =
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Apple Inc.//iPhone OS 26.1//EN\r\n";

    fn object(events: &str) -> Object {
        Object::parse(&format!("{WRAP}{events}END:VCALENDAR\r\n"))
    }

    #[test]
    fn a_plain_event_in_a_zone_lines_folded_and_text_escaped() {
        let object = object(
            "BEGIN:VEVENT\r\nUID:A1\r\nDTSTART;TZID=Europe/Paris:20261218T140000\r\n\
             DTEND;TZID=Europe/Paris:20261218T153000\r\nSUMMARY:Réunion\\, budget\r\n\
             LOCATION:Salle 2\\n3e étage\r\nDESCRIPTION:long\r\n  text\r\nEND:VEVENT\r\n",
        );
        let found = object.occurrences(unix(2026, 12, 1, 0, 0), unix(2027, 1, 1, 0, 0), &Paris);
        assert_eq!(found.len(), 1);
        let event = &found[0];
        assert_eq!(event.summary, "Réunion, budget");
        assert_eq!(event.location, "Salle 2 3e étage");
        // 14:00 in Paris in winter is 13:00 UTC.
        assert_eq!(
            (event.start, event.end),
            (unix(2026, 12, 18, 13, 0), unix(2026, 12, 18, 14, 30))
        );
        assert!(!event.all_day);
    }

    #[test]
    fn utc_floating_and_a_zone_from_another_country() {
        let object = object(
            "BEGIN:VEVENT\r\nUID:U\r\nDTSTART:20260701T120000Z\r\nDURATION:PT1H\r\nSUMMARY:utc\r\nEND:VEVENT\r\n\
             BEGIN:VEVENT\r\nUID:F\r\nDTSTART:20260701T120000\r\nDTEND:20260701T123000\r\nSUMMARY:floating\r\nEND:VEVENT\r\n\
             BEGIN:VEVENT\r\nUID:N\r\nDTSTART;TZID=America/New_York:20260701T090000\r\nSUMMARY:ny\r\nEND:VEVENT\r\n",
        );
        let found = object.occurrences(unix(2026, 6, 1, 0, 0), unix(2026, 8, 1, 0, 0), &Paris);
        let by = |s: &str| found.iter().find(|o| o.summary == s).unwrap().clone();
        assert_eq!(by("utc").start, unix(2026, 7, 1, 12, 0));
        assert_eq!(by("utc").end, unix(2026, 7, 1, 13, 0));
        // Floating: the user's zone, Paris in summer.
        assert_eq!(by("floating").start, unix(2026, 7, 1, 10, 0));
        assert_eq!(by("ny").start, unix(2026, 7, 1, 14, 0));
        assert_eq!(by("ny").end, by("ny").start);
    }

    #[test]
    fn a_weekly_meeting_keeps_its_hour_across_summer_time_with_exceptions() {
        // Mondays at 09:00 in Paris from 9 March 2026; the 23rd excluded, the 30th moved to
        // 11:00, the 6 April cancelled.
        let object = object(
            "BEGIN:VEVENT\r\nUID:W\r\nDTSTART;TZID=Europe/Paris:20260309T090000\r\n\
             DTEND;TZID=Europe/Paris:20260309T100000\r\nRRULE:FREQ=WEEKLY;BYDAY=MO;UNTIL=20260420T070000Z\r\n\
             EXDATE;TZID=Europe/Paris:20260323T090000\r\nSUMMARY:Équipe\r\nEND:VEVENT\r\n\
             BEGIN:VEVENT\r\nUID:W\r\nRECURRENCE-ID;TZID=Europe/Paris:20260330T090000\r\n\
             DTSTART;TZID=Europe/Paris:20260330T110000\r\nDTEND;TZID=Europe/Paris:20260330T120000\r\n\
             SUMMARY:Équipe (déplacée)\r\nEND:VEVENT\r\n\
             BEGIN:VEVENT\r\nUID:W\r\nRECURRENCE-ID;TZID=Europe/Paris:20260406T090000\r\n\
             DTSTART;TZID=Europe/Paris:20260406T090000\r\nSTATUS:CANCELLED\r\nSUMMARY:Équipe\r\nEND:VEVENT\r\n",
        );
        let mut found = object.occurrences(unix(2026, 3, 1, 0, 0), unix(2026, 6, 1, 0, 0), &Paris);
        found.sort_by_key(|o| o.start);
        let starts: Vec<i64> = found.iter().map(|o| o.start).collect();
        assert_eq!(
            starts,
            [
                unix(2026, 3, 9, 8, 0),
                unix(2026, 3, 16, 8, 0),
                // After the change to summer time (29 March): 09:00 is 07:00 UTC.
                unix(2026, 3, 30, 9, 0),
                unix(2026, 4, 13, 7, 0),
                unix(2026, 4, 20, 7, 0),
            ]
        );
        assert_eq!(found[2].summary, "Équipe (déplacée)");
        assert!(found.iter().all(|o| o.end - o.start == 3600));
    }

    #[test]
    fn days_events_birthdays_and_the_window_by_the_user_s_days() {
        let object = object(
            "BEGIN:VEVENT\r\nUID:D\r\nDTSTART;VALUE=DATE:20261224\r\nDTEND;VALUE=DATE:20261227\r\nSUMMARY:Congés\r\nEND:VEVENT\r\n\
             BEGIN:VEVENT\r\nUID:B\r\nDTSTART;VALUE=DATE:19900105\r\nRRULE:FREQ=YEARLY\r\nSUMMARY:Anniversaire\r\nEND:VEVENT\r\n",
        );
        let found = object.occurrences(unix(2026, 12, 1, 0, 0), unix(2027, 2, 1, 0, 0), &Paris);
        let leave = found.iter().find(|o| o.uid == "D").unwrap();
        assert!(leave.all_day);
        assert_eq!(
            (leave.start, leave.end),
            (
                days_from_civil(2026, 12, 24) * DAY,
                days_from_civil(2026, 12, 27) * DAY
            )
        );
        let birthday: Vec<_> = found.iter().filter(|o| o.uid == "B").collect();
        assert_eq!(birthday.len(), 1);
        assert_eq!(birthday[0].start, days_from_civil(2027, 1, 5) * DAY);
        // The window ends at 23:30 UTC on the 23rd, which is already the 24th in Paris.
        let late = object.occurrences(
            unix(2026, 12, 23, 12, 0),
            unix(2026, 12, 23, 23, 30),
            &Paris,
        );
        assert_eq!(late.len(), 1);
    }

    #[test]
    fn a_zone_the_computer_does_not_know_is_read_from_the_object() {
        // Outlook's name for Paris, defined in the object.
        let object = object(
            "BEGIN:VTIMEZONE\r\nTZID:Romance Standard Time\r\n\
             BEGIN:STANDARD\r\nDTSTART:16010101T030000\r\nTZOFFSETFROM:+0200\r\nTZOFFSETTO:+0100\r\n\
             RRULE:FREQ=YEARLY;BYDAY=-1SU;BYMONTH=10\r\nEND:STANDARD\r\n\
             BEGIN:DAYLIGHT\r\nDTSTART:16010101T020000\r\nTZOFFSETFROM:+0100\r\nTZOFFSETTO:+0200\r\n\
             RRULE:FREQ=YEARLY;BYDAY=-1SU;BYMONTH=3\r\nEND:DAYLIGHT\r\nEND:VTIMEZONE\r\n\
             BEGIN:VEVENT\r\nUID:O\r\nDTSTART;TZID=\"Romance Standard Time\":20260715T100000\r\nSUMMARY:été\r\nEND:VEVENT\r\n\
             BEGIN:VEVENT\r\nUID:P\r\nDTSTART;TZID=Romance Standard Time:20261215T100000\r\nSUMMARY:hiver\r\nEND:VEVENT\r\n",
        );
        let found = object.occurrences(unix(2026, 1, 1, 0, 0), unix(2027, 1, 1, 0, 0), &Utc);
        let by = |s: &str| found.iter().find(|o| o.summary == s).unwrap().start;
        assert_eq!(by("été"), unix(2026, 7, 15, 8, 0));
        assert_eq!(by("hiver"), unix(2026, 12, 15, 9, 0));
    }

    #[test]
    fn broken_objects_give_nothing_rather_than_fail() {
        for bad in [
            "",
            "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:x\r\nEND:VEVENT\r\nEND:VCALENDAR",
            "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nDTSTART:20261399T250000\r\nEND:VEVENT\r\n",
            "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nDTSTART:2026\r\nRRULE:FREQ=DAILY;COUNT=x\r\nEND:VEVENT\r\n",
            "BEGIN:VEVENT\r\nDTSTART:20261218T100000Z\r\nEND:VEVENT\r\n",
            ":::;;;\r\n\\",
        ] {
            assert!(
                Object::parse(bad)
                    .occurrences(i64::MIN / 4, i64::MAX / 4, &Utc)
                    .is_empty(),
                "{bad:?}"
            );
        }
        assert_eq!(duration("P1DT2H"), Some(DAY + 7200));
        assert_eq!(duration("-PT15M"), Some(-900));
        assert_eq!(duration("P1H"), None);
        assert_eq!(utc_offset("-0530"), Some(-19_800));
    }
}
