//! iCloud's CalDAV and CardDAV in the fake server (lots IC-11 and IC-12): the principal, the home on another « host »
//! (`/caldav-p42/`, as `p42-caldav.icloud.com`), the collections as iCloud lists them (the
//! calendars, the inbox, the outbox, the notifications, a list of reminders) and the objects of
//! a calendar; the address book and its cards, a group among them. It answers with iCloud's shapes: unprefixed `DAV:` elements, Apple's colours with
//! their opacity, `calendar-data` escaped. Only the app-specific password of the account opens it;
//! the account's own password gets a 401, as at Apple.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;

use crate::dav::escape;
use crate::fake::{Fake, Recorded, Reply};

/// The account's number in the paths, as Apple's `dsid`.
pub const DSID: &str = "1234567890";
/// The app-specific password the fake server knows for `ada@example.org`.
pub const APP_PASSWORD: &str = "abcd-efgh-ijkl-mnop";

/// A calendar of the fake account.
#[derive(Debug, Clone)]
pub struct FakeCalendar {
    /// Its last part of path, `home`.
    pub slug: String,
    pub name: String,
    pub color: String,
    pub order: u32,
    /// `VEVENT`, or `VTODO` for a list of reminders.
    pub component: String,
    pub ctag: u32,
    /// The objects: (name, iCalendar text).
    pub objects: Vec<(String, String)>,
}

/// CalDAV's side of the fake server.
#[derive(Debug, Clone)]
pub struct FakeDav {
    /// The Apple ID and the app-specific password that open it.
    pub apple_id: String,
    pub password: String,
    pub calendars: Vec<FakeCalendar>,
    /// Answers 503, as Apple refusing.
    pub refuse: bool,
    /// The address book's cards (lot IC-12): (name, vCard text), and its tag.
    pub cards: Vec<(String, String)>,
    pub cards_ctag: u32,
}

fn card(uid: &str, lines: &str) -> String {
    format!(
        "BEGIN:VCARD\r\nVERSION:3.0\r\nPRODID:-//Apple Inc.//iPhone OS 26.1//EN\r\n{lines}UID:{uid}\r\nEND:VCARD\r\n"
    )
}

fn event(uid: &str, lines: &str) -> String {
    format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Apple Inc.//iPhone OS 26.1//EN\r\nCALSCALE:GREGORIAN\r\n\
         BEGIN:VTIMEZONE\r\nTZID:Europe/Paris\r\nBEGIN:DAYLIGHT\r\nTZOFFSETFROM:+0100\r\n\
         RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=-1SU\r\nDTSTART:19810329T020000\r\nTZNAME:UTC+2\r\n\
         TZOFFSETTO:+0200\r\nEND:DAYLIGHT\r\nBEGIN:STANDARD\r\nTZOFFSETFROM:+0200\r\n\
         RRULE:FREQ=YEARLY;BYMONTH=10;BYDAY=-1SU\r\nDTSTART:19961027T030000\r\nTZNAME:UTC+1\r\n\
         TZOFFSETTO:+0100\r\nEND:STANDARD\r\nEND:VTIMEZONE\r\n\
         BEGIN:VEVENT\r\nUID:{uid}\r\nDTSTAMP:20261201T080000Z\r\n{lines}END:VEVENT\r\nEND:VCALENDAR\r\n"
    )
}

impl FakeDav {
    /// Two calendars around 18 December 2026 and a list of reminders.
    pub fn sample() -> Self {
        let home = vec![
            (
                "dinner.ics".to_owned(),
                event(
                    "DINNER-1",
                    "DTSTART;TZID=Europe/Paris:20261218T193000\r\nDTEND;TZID=Europe/Paris:20261218T220000\r\n\
                     SUMMARY:Dîner chez Léa\r\nLOCATION:12 rue des Lilas\\, Lyon\r\n",
                ),
            ),
            (
                "leave.ics".to_owned(),
                event(
                    "LEAVE-1",
                    // check-language: allow-next-line: an event of the fake account
                    "DTSTART;VALUE=DATE:20261224\r\nDTEND;VALUE=DATE:20261227\r\nSUMMARY:Congés\r\n",
                ),
            ),
        ];
        let work = vec![
            (
                "standup.ics".to_owned(),
                event(
                    "STANDUP-1",
                    "DTSTART;TZID=Europe/Paris:20261102T093000\r\nDTEND;TZID=Europe/Paris:20261102T100000\r\n\
                     RRULE:FREQ=WEEKLY;BYDAY=MO,TH\r\nSUMMARY:Point d'équipe\r\n",
                ),
            ),
            (
                "budget.ics".to_owned(),
                event(
                    "BUDGET-1",
                    "DTSTART:20261219T130000Z\r\nDTEND:20261219T143000Z\r\nSUMMARY:Revue du budget\r\n",
                ),
            ),
        ];
        Self {
            apple_id: "ada@example.org".to_owned(),
            password: APP_PASSWORD.to_owned(),
            calendars: vec![
                FakeCalendar {
                    slug: "home".to_owned(),
                    name: "Maison".to_owned(),
                    color: "#34AADCFF".to_owned(),
                    order: 1,
                    component: "VEVENT".to_owned(),
                    ctag: 1,
                    objects: home,
                },
                FakeCalendar {
                    slug: "work".to_owned(),
                    name: "Travail".to_owned(),
                    color: "#FF2968FF".to_owned(),
                    order: 2,
                    component: "VEVENT".to_owned(),
                    ctag: 1,
                    objects: work,
                },
                FakeCalendar {
                    slug: "tasks".to_owned(),
                    name: "Rappels".to_owned(),
                    color: "#FF9500FF".to_owned(),
                    order: 3,
                    component: "VTODO".to_owned(),
                    ctag: 1,
                    objects: Vec::new(),
                },
            ],
            refuse: false,
            cards: vec![
                (
                    "lea.vcf".to_owned(),
                    card(
                        "LEA-1",
                        "N:Martin;Léa;;;\r\nFN:Léa Martin\r\nORG:Atelier Martin;\r\n\
                         item1.EMAIL;type=INTERNET;type=pref:lea.martin@example.org\r\n\
                         TEL;type=CELL;type=VOICE;type=pref:+33 6 12 34 56 78\r\n",
                    ),
                ),
                (
                    "marc.vcf".to_owned(),
                    card(
                        "MARC-1",
                        "N:Dubois;Marc;;;\r\nFN:Marc Dubois\r\nTEL;type=HOME:04 72 98 76 54\r\n",
                    ),
                ),
                (
                    "grace.vcf".to_owned(),
                    card(
                        "GRACE-1",
                        "N:Hopper;Grace;;;\r\nFN:Grace Hopper\r\nEMAIL;type=INTERNET:grace@example.com\r\n",
                    ),
                ),
                (
                    "family.vcf".to_owned(),
                    card(
                        "GROUP-1",
                        "FN:Famille\r\nN:Famille\r\nX-ADDRESSBOOKSERVER-KIND:group\r\n\
                         X-ADDRESSBOOKSERVER-MEMBER:urn:uuid:LEA-1\r\n",
                    ),
                ),
            ],
            cards_ctag: 1,
        }
    }

    /// Whether `request` carries the account's app-specific password.
    pub fn opens(&self, request: &Recorded) -> bool {
        let wanted = B64.encode(format!("{}:{}", self.apple_id, self.password));
        request.header("Authorization") == Some(format!("Basic {wanted}").as_str())
    }
}

const STATUS_OK: &str = "<status>HTTP/1.1 200 OK</status>";

fn multistatus(responses: &str) -> Reply {
    Reply {
        status: 207,
        headers: vec![(
            "Content-Type".to_owned(),
            "text/xml; charset=UTF-8".to_owned(),
        )],
        body: format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<multistatus xmlns=\"DAV:\">{responses}</multistatus>"
        )
        .into_bytes(),
    }
}

fn response(href: &str, props: &str) -> String {
    format!(
        "<response><href>{href}</href><propstat><prop>{props}</prop>{STATUS_OK}</propstat></response>"
    )
}

/// CalDAV's paths: `/caldav/` (the principal's discovery) and `/caldav-p42/` (the home);
/// CardDAV's: `/carddav/` and `/carddav-p42/`.
pub fn route(fake: &mut Fake, request: &Recorded) -> Option<Reply> {
    let path = request.path.clone();
    if path.starts_with("/carddav") {
        return Some(route_cards(fake, request));
    }
    if !path.starts_with("/caldav/") && !path.starts_with("/caldav-p42/") && path != "/caldav" {
        return None;
    }
    let dav = &fake.dav;
    if dav.refuse {
        return Some(Reply::empty(503));
    }
    if !dav.opens(request) {
        return Some(Reply::empty(401).with("WWW-Authenticate", "Basic realm=\"iCloud\""));
    }
    let home = format!("/caldav-p42/{DSID}/calendars/");
    let reply = match (request.method.as_str(), path.as_str()) {
        ("PROPFIND", "/caldav/" | "/caldav") => multistatus(&response(
            "/caldav/",
            &format!(
                "<current-user-principal><href>/caldav/{DSID}/principal/</href></current-user-principal>"
            ),
        )),
        ("PROPFIND", p) if p == format!("/caldav/{DSID}/principal/") => multistatus(&response(
            &format!("/caldav/{DSID}/principal/"),
            &format!(
                "<calendar-home-set xmlns=\"urn:ietf:params:xml:ns:caldav\">\
                 <href xmlns=\"DAV:\">{}{home}</href></calendar-home-set>",
                fake.base()
            ),
        )),
        ("PROPFIND", p) if p == home => {
            let mut all = response(&home, "<resourcetype><collection/></resourcetype>");
            for (slug, kind) in [
                (
                    "inbox",
                    "<schedule-inbox xmlns=\"urn:ietf:params:xml:ns:caldav\"/>",
                ),
                (
                    "outbox",
                    "<schedule-outbox xmlns=\"urn:ietf:params:xml:ns:caldav\"/>",
                ),
                (
                    "notification",
                    "<notification xmlns=\"http://calendarserver.org/ns/\"/>",
                ),
            ] {
                all.push_str(&response(
                    &format!("{home}{slug}/"),
                    &format!("<resourcetype><collection/>{kind}</resourcetype>"),
                ));
            }
            for calendar in &dav.calendars {
                all.push_str(&response(
                    &format!("{home}{}/", calendar.slug),
                    &format!(
                        "<displayname>{}</displayname>\
                         <resourcetype><collection/><calendar xmlns=\"urn:ietf:params:xml:ns:caldav\"/></resourcetype>\
                         <supported-calendar-component-set xmlns=\"urn:ietf:params:xml:ns:caldav\"><comp name=\"{}\"/></supported-calendar-component-set>\
                         <calendar-color xmlns=\"http://apple.com/ns/ical/\" symbolic-color=\"custom\">{}</calendar-color>\
                         <calendar-order xmlns=\"http://apple.com/ns/ical/\">{}</calendar-order>\
                         <getctag xmlns=\"http://calendarserver.org/ns/\">HwoQEgwAA{}</getctag>",
                        escape(&calendar.name),
                        calendar.component,
                        calendar.color,
                        calendar.order,
                        calendar.ctag
                    ),
                ));
            }
            multistatus(&all)
        }
        ("REPORT", p) => {
            let Some(calendar) = dav
                .calendars
                .iter()
                .find(|c| p == format!("{home}{}/", c.slug))
            else {
                return Some(Reply::empty(404));
            };
            let all: String = calendar
                .objects
                .iter()
                .map(|(name, text)| {
                    response(
                        &format!("{home}{}/{name}", calendar.slug),
                        &format!(
                            "<getetag>\"etag-{name}\"</getetag>\
                             <calendar-data xmlns=\"urn:ietf:params:xml:ns:caldav\">{}</calendar-data>",
                            escape(text)
                        ),
                    )
                })
                .collect();
            multistatus(&all)
        }
        _ => Reply::empty(404),
    };
    Some(reply)
}

/// CardDAV (lot IC-12): the principal, the home on the shard, the address book `card/` and its
/// cards, by `PROPFIND` and `addressbook-multiget`.
fn route_cards(fake: &mut Fake, request: &Recorded) -> Reply {
    let dav = &fake.dav;
    if dav.refuse {
        return Reply::empty(503);
    }
    if !dav.opens(request) {
        return Reply::empty(401).with("WWW-Authenticate", "Basic realm=\"iCloud\"");
    }
    let home = format!("/carddav-p42/{DSID}/carddavhome/");
    let book = format!("{home}card/");
    match (request.method.as_str(), request.path.as_str()) {
        ("PROPFIND", "/carddav/" | "/carddav") => multistatus(&response(
            "/carddav/",
            &format!(
                "<current-user-principal><href>/carddav/{DSID}/principal/</href></current-user-principal>"
            ),
        )),
        ("PROPFIND", p) if p == format!("/carddav/{DSID}/principal/") => multistatus(&response(
            p,
            &format!(
                "<addressbook-home-set xmlns=\"urn:ietf:params:xml:ns:carddav\">\
                 <href xmlns=\"DAV:\">{}{home}</href></addressbook-home-set>",
                fake.base()
            ),
        )),
        ("PROPFIND", p) if p == home => multistatus(&format!(
            "{}{}",
            response(&home, "<resourcetype><collection/></resourcetype>"),
            response(
                &book,
                &format!(
                    "<resourcetype><collection/><addressbook xmlns=\"urn:ietf:params:xml:ns:carddav\"/></resourcetype>\
                     <getctag xmlns=\"http://calendarserver.org/ns/\">CARDS-{}</getctag>",
                    dav.cards_ctag
                ),
            )
        )),
        ("PROPFIND", p) if p == book => {
            let mut all = response(&book, "<resourcetype><collection/></resourcetype>");
            for (name, _) in &dav.cards {
                all.push_str(&response(
                    &format!("{book}{name}"),
                    &format!("<getetag>\"etag-{name}\"</getetag>"),
                ));
            }
            multistatus(&all)
        }
        ("REPORT", p) if p == book => {
            let body = String::from_utf8_lossy(&request.body).into_owned();
            let asked: Vec<&str> = body
                .split("<d:href>")
                .skip(1)
                .filter_map(|rest| rest.split("</d:href>").next())
                .collect();
            let all: String = dav
                .cards
                .iter()
                .filter(|(name, _)| asked.contains(&format!("{book}{name}").as_str()))
                .map(|(name, text)| {
                    response(
                        &format!("{book}{name}"),
                        &format!(
                            "<getetag>\"etag-{name}\"</getetag>\
                             <address-data xmlns=\"urn:ietf:params:xml:ns:carddav\">{}</address-data>",
                            escape(text)
                        ),
                    )
                })
                .collect();
            multistatus(&all)
        }
        _ => Reply::empty(404),
    }
}
