//! iCloud's calendars over CalDAV (lot IC-11, `dav`): the calendars of the account, with their
//! names and colours, and each one's events in a window. Read-only.

use crate::dav::{Dav, escape};
use crate::error::Error;
use crate::rrule::{DAY, civil_from_days};

/// A calendar of the account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Calendar {
    /// Its address on Apple's server: the calendar's identifier.
    pub id: String,
    /// Its name, cleaned.
    pub name: String,
    /// `#RRGGBB`, Apple's colour without its opacity; empty when Apple gave none.
    pub color: String,
    /// Apple's order, as Calendar on the Mac shows them.
    pub order: i64,
    /// Apple's tag of its contents: the same tag, the same events.
    pub ctag: String,
}

/// `#RRGGBB[AA]` kept as `#RRGGBB` in upper case; anything else is no colour.
pub fn color(text: &str) -> String {
    let hex = text.trim().trim_start_matches('#');
    let ok = (hex.len() == 6 || hex.len() == 8) && hex.bytes().all(|b| b.is_ascii_hexdigit());
    match ok {
        true => format!("#{}", hex[..6].to_ascii_uppercase()),
        false => String::new(),
    }
}

/// A name from Apple, for the interface: no control or invisible character, 128 characters.
pub fn clean_name(text: &str) -> String {
    let text: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .filter(|c| !matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}'))
        .collect();
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(128)
        .collect()
}

/// An instant as CalDAV's `time-range` writes it: `YYYYMMDDTHHMMSSZ`.
pub fn utc_text(unix: i64) -> String {
    let (year, month, day) = civil_from_days(unix.div_euclid(DAY));
    let second = unix.rem_euclid(DAY);
    format!(
        "{year:04}{month:02}{day:02}T{:02}{:02}{:02}Z",
        second / 3600,
        second / 60 % 60,
        second % 60
    )
}

impl Dav {
    /// The calendars of the account that hold events: the principal, its home, the home's
    /// calendars (not the inbox, the outbox, the reminders' lists nor the notifications).
    pub fn calendars(&self) -> Result<Vec<Calendar>, Error> {
        let root = self.endpoints().caldav.clone();
        let principal = self.principal("caldav-principal", &root)?;
        let home = self
            .propfind("caldav-home", &principal, "0", "<c:calendar-home-set/>")?
            .into_iter()
            .find_map(|r| r.calendar_home)
            .ok_or_else(|| Error::unexpected("caldav-home", 207, "home"))?;
        let found = self.propfind(
            "caldav-calendars",
            &home,
            "1",
            "<d:displayname/><d:resourcetype/><c:supported-calendar-component-set/>\
             <ical:calendar-color/><ical:calendar-order/><cs:getctag/>",
        )?;
        let mut calendars: Vec<Calendar> = found
            .into_iter()
            .filter(|r| r.kinds.iter().any(|k| k == "calendar"))
            .filter(|r| r.components.is_empty() || r.components.iter().any(|c| c == "VEVENT"))
            .take(200)
            .map(|r| Calendar {
                name: clean_name(r.name.as_deref().unwrap_or_default()),
                color: color(r.color.as_deref().unwrap_or_default()),
                order: r.order.unwrap_or(i64::MAX),
                ctag: r.ctag.unwrap_or_default().chars().take(256).collect(),
                id: r.href,
            })
            .collect();
        calendars.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.name.cmp(&b.name)));
        Ok(calendars)
    }

    /// The calendar objects of `calendar` with an event in `[from, to)`: their iCalendar text,
    /// each with every occurrence of its event (the server's choice of what meets the window).
    pub fn calendar_objects(
        &self,
        calendar: &str,
        from: i64,
        to: i64,
    ) -> Result<Vec<String>, Error> {
        let body = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
             <c:calendar-query xmlns:d=\"DAV:\" xmlns:c=\"urn:ietf:params:xml:ns:caldav\">\
             <d:prop><d:getetag/><c:calendar-data/></d:prop>\
             <c:filter><c:comp-filter name=\"VCALENDAR\"><c:comp-filter name=\"VEVENT\">\
             <c:time-range start=\"{}\" end=\"{}\"/></c:comp-filter></c:comp-filter></c:filter>\
             </c:calendar-query>",
            escape(&utc_text(from)),
            escape(&utc_text(to))
        );
        Ok(self
            .report("caldav-events", calendar, &body)?
            .into_iter()
            .filter_map(|r| r.data)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_names_and_times() {
        assert_eq!(color("#34aadcff"), "#34AADC");
        assert_eq!(color("#FF2968"), "#FF2968");
        assert_eq!(color("red"), "");
        assert_eq!(color("#12345"), "");
        assert_eq!(clean_name(" Travail\u{202E}\n perso "), "Travail perso");
        assert_eq!(utc_text(0), "19700101T000000Z");
        assert_eq!(utc_text(1_797_595_200), "20261218T120000Z");
    }
}
