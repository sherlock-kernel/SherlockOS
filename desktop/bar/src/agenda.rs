//! The agenda under the calendar (lot IC-11): today's events and the next days', each with its
//! calendar's colour, as the Mac's Notification Center and GNOME's panel show them. The events
//! come from `sherlockos-icloud` (`org.sherlockos.ICloud1.Dav`), which reads iCloud's calendars;
//! without calendars, a line says so with « Calendriers », which opens Control Room. Read when
//! the bar starts, when the panel opens and every five minutes; the panel keeps the lines the
//! last read gave when it opened.

use std::time::Duration;

use sherlock_ui::panels::text as words;

use crate::calendar::{Date, Month, weekday};

const NAME: &str = "org.sherlockos.ICloud1";
const PATH: &str = "/org/sherlockos/ICloud1";
const DAV: &str = "org.sherlockos.ICloud1.Dav";
/// The days read: today and the six after.
pub const DAYS: i64 = 7;
/// How often the agenda is read again while the bar runs.
pub const EVERY: Duration = Duration::from_secs(5 * 60);

/// What the service gives: its state, the calendars `(id, name, colour)`, the events `(calendar,
/// uid, title, place, start, end, all day)`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Raw {
    pub state: String,
    pub calendars: Vec<(String, String, String)>,
    pub events: Vec<Event>,
}

/// An event as the bus gives it.
pub type Event = (String, String, String, String, i64, i64, bool);

/// One line of an event.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub title: String,
    /// « 19:30 – 22:00 », « Journée ».
    pub when: String,
    /// Its calendar's colour, `None` without one.
    pub color: Option<iced::Color>,
}

/// A day and its events.
#[derive(Debug, Clone, PartialEq)]
pub struct Day {
    /// « Aujourd'hui », « Demain », « sam. 20 déc. ».
    pub label: String,
    pub items: Vec<Item>,
}

/// What the agenda shows.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Agenda {
    /// No calendar: « Aucun calendrier connecté. » and « Calendriers ».
    #[default]
    Setup,
    /// Today (always first, maybe empty) and the next days that have events.
    Days(Vec<Day>),
}

impl Agenda {
    /// The lines it takes: a day's name, each event, « Rien d'autre aujourd'hui. ».
    pub fn lines(&self) -> usize {
        match self {
            Self::Setup => 1,
            Self::Days(days) if days.iter().all(|d| d.items.is_empty()) => 1,
            Self::Days(days) => days
                .iter()
                .enumerate()
                .map(|(i, d)| 1 + d.items.len().max(usize::from(i == 0)))
                .sum(),
        }
    }

    /// The same agenda within `lines` lines: the last days and events left out.
    pub fn within(&self, lines: usize) -> Self {
        let Self::Days(days) = self else {
            return self.clone();
        };
        if self.lines() <= lines {
            return self.clone();
        }
        let mut kept = Vec::new();
        let mut left = lines;
        for (i, day) in days.iter().enumerate() {
            // A day needs its name and one line.
            if left < 2 {
                break;
            }
            left -= 1;
            let take = day.items.len().min(left);
            left -= take.max(usize::from(i == 0)).min(left);
            kept.push(Day {
                label: day.label.clone(),
                items: day.items[..take].to_vec(),
            });
        }
        Self::Days(kept)
    }
}

/// Days since 1970-01-01 of `date`.
pub fn days_of(date: Date) -> i64 {
    let (month, day) = (i64::from(date.month), i64::from(date.day));
    let year = i64::from(date.year) - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

/// The date `days` after 1970-01-01.
pub fn date_of(days: i64) -> Date {
    let mut month = Month {
        year: 1970,
        month: 1,
    };
    // Whole years first, then months: the agenda's dates are near.
    let mut left = days;
    let mut year = 1970;
    while left < 0 {
        year -= 1;
        left += if crate::calendar::is_leap(year) {
            366
        } else {
            365
        };
    }
    loop {
        let length = if crate::calendar::is_leap(year) {
            366
        } else {
            365
        };
        if left < length {
            break;
        }
        left -= length;
        year += 1;
    }
    month.year = year;
    while left >= i64::from(month.days()) {
        left -= i64::from(month.days());
        month = month.next();
    }
    Date {
        year: month.year,
        month: month.month,
        day: u8::try_from(left + 1).unwrap_or(1),
    }
}

/// A local time: its date, its hour and minute.
pub type Local = (Date, u8, u8);

/// The agenda of `raw` on the day of `now`, `local` giving the user's time of an instant.
pub fn build(raw: Option<&Raw>, now: i64, local: &dyn Fn(i64) -> Option<Local>) -> Agenda {
    let Some(raw) = raw.filter(|r| matches!(r.state.as_str(), "ready" | "offline")) else {
        return Agenda::Setup;
    };
    let Some((today, _, _)) = local(now) else {
        return Agenda::Setup;
    };
    let first = days_of(today);
    let color = |calendar: &str| {
        raw.calendars
            .iter()
            .find(|c| c.0 == calendar)
            .and_then(|c| sherlock_ui::icloud::calendar_color(&c.2))
    };
    let clock = |(_, hour, minute): Local| sherlock_ui::strings::clock(hour, minute);
    // (day, all day, start, item)
    let mut placed: Vec<(i64, bool, i64, Item)> = Vec::new();
    for (calendar, _, title, _, start, end, all_day) in &raw.events {
        let (day, when) = if *all_day {
            let (from, to) = (
                start.div_euclid(86_400),
                end.div_euclid(86_400).max(start.div_euclid(86_400) + 1),
            );
            if to <= first {
                continue;
            }
            (from.max(first), words::AGENDA_ALL_DAY.get().to_owned())
        } else {
            // What ended today is gone, as in Up Next.
            let ended = if end > start {
                *end <= now
            } else {
                *start < now
            };
            if ended {
                continue;
            }
            let (Some(begins), Some(ends)) = (local(*start), local(*end)) else {
                continue;
            };
            let when = match start == end {
                true => clock(begins),
                false => format!("{} – {}", clock(begins), clock(ends)),
            };
            (days_of(begins.0).max(first), when)
        };
        if day >= first + DAYS {
            continue;
        }
        placed.push((
            day,
            *all_day,
            *start,
            Item {
                title: title.clone(),
                when,
                color: color(calendar),
            },
        ));
    }
    placed.sort_by_key(|a| (a.0, !a.1, a.2));
    let mut days: Vec<Day> = Vec::new();
    for offset in 0..DAYS {
        let items: Vec<Item> = placed
            .iter()
            .filter(|p| p.0 == first + offset)
            .map(|p| p.3.clone())
            .collect();
        if offset > 0 && items.is_empty() {
            continue;
        }
        let date = date_of(first + offset);
        let label = match offset {
            0 => words::AGENDA_TODAY.get().to_owned(),
            1 => words::AGENDA_TOMORROW.get().to_owned(),
            _ => sherlock_ui::strings::short_date(weekday(date), date.day, date.month)
                .unwrap_or_default(),
        };
        days.push(Day { label, items });
    }
    Agenda::Days(days)
}

/// The user's local time of `epoch`.
pub fn local(epoch: i64) -> Option<Local> {
    let tm = appearance_config::local(epoch).ok()?;
    let field = |v: i32| u8::try_from(v).ok();
    Some((
        Date {
            year: tm.tm_year.checked_add(1900)?,
            month: field(tm.tm_mon + 1)?,
            day: field(tm.tm_mday)?,
        },
        field(tm.tm_hour)?,
        field(tm.tm_min)?,
    ))
}

/// Reads the service: `None` when it does not run or has no calendars interface.
pub async fn read(now: i64) -> Option<Raw> {
    let bus = crate::bus::session().await.ok()?;
    let all: std::collections::HashMap<String, zbus::zvariant::OwnedValue> = bus
        .call_method(
            Some(NAME),
            PATH,
            Some("org.freedesktop.DBus.Properties"),
            "GetAll",
            &(DAV,),
        )
        .await
        .ok()?
        .body()
        .deserialize()
        .ok()?;
    let state = all
        .get("State")
        .and_then(|v| String::try_from(v.clone()).ok())
        .unwrap_or_default();
    if !matches!(state.as_str(), "ready" | "offline") {
        return Some(Raw {
            state,
            ..Raw::default()
        });
    }
    let calendars: Vec<(String, String, String)> = bus
        .call_method(Some(NAME), PATH, Some(DAV), "Calendars", &())
        .await
        .ok()?
        .body()
        .deserialize()
        .ok()?;
    // From yesterday, for the events that go on today, to the end of the week.
    let (from, to) = (now - 86_400, now + (DAYS + 1) * 86_400);
    let events: Vec<Event> = bus
        .call_method(Some(NAME), PATH, Some(DAV), "Events", &(from, to))
        .await
        .ok()?
        .body()
        .deserialize()
        .ok()?;
    let clean = |s: &str| s.chars().take(128).collect::<String>();
    Some(Raw {
        state,
        calendars: calendars
            .into_iter()
            .take(200)
            .map(|(id, name, color)| (id, clean(&name), clean(&color)))
            .collect(),
        events: events
            .into_iter()
            .take(500)
            .map(|(c, uid, title, place, start, end, all_day)| {
                (c, uid, clean(&title), clean(&place), start, end, all_day)
            })
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(year: i32, month: u8, day: u8) -> Date {
        Date { year, month, day }
    }

    /// The user in UTC.
    fn utc(epoch: i64) -> Option<Local> {
        let date = date_of(epoch.div_euclid(86_400));
        let second = epoch.rem_euclid(86_400);
        Some((date, (second / 3600) as u8, (second / 60 % 60) as u8))
    }

    fn at(year: i32, month: u8, day: u8, hour: i64, minute: i64) -> i64 {
        days_of(date(year, month, day)) * 86_400 + hour * 3600 + minute * 60
    }

    fn event(title: &str, start: i64, end: i64, all_day: bool) -> Event {
        (
            String::from("home"),
            title.to_owned(),
            title.to_owned(),
            String::new(),
            start,
            end,
            all_day,
        )
    }

    #[test]
    fn dates_and_days() {
        assert_eq!(days_of(date(1970, 1, 1)), 0);
        for days in [-400, -1, 0, 59, 365, 20_805, 21_000] {
            assert_eq!(days_of(date_of(days)), days);
        }
        assert_eq!(date_of(20_805), date(2026, 12, 18));
    }

    #[test]
    fn today_then_the_next_days_with_events_with_their_colours() {
        let now = at(2026, 12, 18, 12, 0);
        let raw = Raw {
            state: String::from("ready"),
            calendars: vec![(
                String::from("home"),
                String::from("Maison"),
                String::from("#34AADC"),
            )],
            events: vec![
                event(
                    "Fini",
                    at(2026, 12, 18, 8, 0),
                    at(2026, 12, 18, 9, 0),
                    false,
                ),
                event(
                    "Dîner",
                    at(2026, 12, 18, 19, 30),
                    at(2026, 12, 18, 22, 0),
                    false,
                ),
                event(
                    "Budget",
                    at(2026, 12, 19, 13, 0),
                    at(2026, 12, 19, 14, 30),
                    false,
                ),
                event(
                    "Congés",
                    at(2026, 12, 17, 0, 0),
                    at(2026, 12, 21, 0, 0),
                    true,
                ),
                event(
                    "Loin",
                    at(2026, 12, 30, 9, 0),
                    at(2026, 12, 30, 10, 0),
                    false,
                ),
            ],
        };
        let Agenda::Days(days) = build(Some(&raw), now, &utc) else {
            panic!("days");
        };
        let labels: Vec<&str> = days.iter().map(|d| d.label.as_str()).collect();
        assert_eq!(labels, ["Aujourd'hui", "Demain"]);
        // The day's event that goes on is first; what ended is gone.
        let today: Vec<(&str, &str)> = days[0]
            .items
            .iter()
            .map(|i| (i.title.as_str(), i.when.as_str()))
            .collect();
        assert_eq!(today, [("Congés", "Journée"), ("Dîner", "19:30 – 22:00")]);
        assert_eq!(
            days[0].items[0].color,
            Some(iced::Color::from_rgb8(0x34, 0xAA, 0xDC))
        );
        assert_eq!(days[1].items[0].title, "Budget");
        assert_eq!(build(Some(&raw), now, &utc).lines(), 5);
        // Within four lines, tomorrow goes: a day needs its name and a line.
        let within = build(Some(&raw), now, &utc).within(4);
        assert_eq!(within.lines(), 3);
        assert_eq!(build(Some(&raw), now, &utc).within(3), within);
    }

    #[test]
    fn without_calendars_or_events() {
        let now = at(2026, 12, 18, 12, 0);
        assert_eq!(build(None, now, &utc), Agenda::Setup);
        let off = Raw {
            state: String::from("off"),
            ..Raw::default()
        };
        assert_eq!(build(Some(&off), now, &utc), Agenda::Setup);
        let empty = Raw {
            state: String::from("ready"),
            ..Raw::default()
        };
        let agenda = build(Some(&empty), now, &utc);
        assert_eq!(agenda.lines(), 1);
        let later = Raw {
            events: vec![event(
                "Loin",
                at(2026, 12, 22, 9, 0),
                at(2026, 12, 22, 10, 0),
                false,
            )],
            ..empty
        };
        let agenda = build(Some(&later), now, &utc);
        // « Aujourd'hui », « Rien d'autre aujourd'hui. », the day, the event.
        assert_eq!(agenda.lines(), 4);
        let Agenda::Days(days) = agenda else {
            panic!("days");
        };
        assert_eq!(days[1].label, "mar. 22 déc.");
    }
}
