//! Calendars and contacts (lots IC-11 and IC-12, ADR 0077): iCloud's CalDAV (RFC 4791) and
//! CardDAV (RFC 6352), the one official path, signed in with the Apple ID and an app-specific
//! password made on account.apple.com, never the account's password nor the web session. They
//! are not end to end encrypted, even with ADP.
//!
//! The discovery is the standard one: the principal (`current-user-principal`) at
//! `caldav.icloud.com`, its home (`calendar-home-set`, on a host of Apple's such as
//! `p42-caldav.icloud.com`), the collections of the home (`PROPFIND`, depth 1), then each
//! calendar's events in a time range (`REPORT calendar-query`). Every address Apple names is
//! checked as the web services' are (`Endpoints::allows`); answers are read within a bound and
//! parsed by roxmltree, which refuses a DTD (no entity is ever expanded). The password lives in a
//! buffer wiped when dropped, goes out only in the `Authorization` header over HTTPS, and is
//! never logged nor printed by `Debug`.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use zeroize::Zeroizing;

use crate::error::Error;
use crate::http::{Answer, Call, Endpoints, Http, Jar, Method, Scope};

/// The longest answer of a discovery's step, and of a report (the events of a calendar in the
/// window, or an address book).
const MAX_PROPFIND: usize = 4 * 1024 * 1024;
const MAX_REPORT: usize = 16 * 1024 * 1024;
/// Redirects followed at most, each checked.
const MAX_REDIRECTS: usize = 3;
/// The longest app-specific password accepted: Apple's are 19 characters (`xxxx-xxxx-xxxx-xxxx`).
pub const MAX_APP_PASSWORD: usize = 64;
/// The most collections kept from a home, and objects from a report.
const MAX_COLLECTIONS: usize = 200;
const MAX_OBJECTS: usize = 20_000;

/// An app-specific password as Apple shows it: four groups of four lower-case letters, with or
/// without the dashes; spaces and upper case forgiven. `None` when it cannot be one.
pub fn app_password(typed: &str) -> Option<Zeroizing<String>> {
    let letters: Zeroizing<String> = Zeroizing::new(
        typed
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '-')
            .map(|c| c.to_ascii_lowercase())
            .collect(),
    );
    if letters.len() != 16 || !letters.chars().all(|c| c.is_ascii_lowercase()) {
        return None;
    }
    let mut password = Zeroizing::new(String::with_capacity(19));
    for (i, c) in letters.chars().enumerate() {
        if i > 0 && i % 4 == 0 {
            password.push('-');
        }
        password.push(c);
    }
    Some(password)
}

/// A client of iCloud's CalDAV and CardDAV for one account.
pub struct Dav {
    endpoints: Endpoints,
    http: Http,
    /// `Basic base64(apple_id:password)`.
    authorization: Zeroizing<String>,
}

impl std::fmt::Debug for Dav {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Dav")
            .field("endpoints", &self.endpoints)
            .field("authorization", &"[redacted]")
            .finish()
    }
}

/// What a `PROPFIND` or a `REPORT` says of one resource: the properties this client asks, those
/// Apple answered with a 200.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Resource {
    /// The address, made absolute and checked.
    pub href: String,
    pub principal: Option<String>,
    pub calendar_home: Option<String>,
    pub addressbook_home: Option<String>,
    pub name: Option<String>,
    /// Apple's `calendar-color`: `#RRGGBB` or `#RRGGBBAA`.
    pub color: Option<String>,
    /// Apple's `calendar-order`.
    pub order: Option<i64>,
    /// The resource types' local names: `collection`, `calendar`, `addressbook`…
    pub kinds: Vec<String>,
    /// The components a calendar holds: `VEVENT`, `VTODO`.
    pub components: Vec<String>,
    pub ctag: Option<String>,
    /// The object itself: `calendar-data` or `address-data`.
    pub data: Option<String>,
}

impl Dav {
    /// The client of `apple_id` with its app-specific `password`, which it keeps wiped.
    pub fn new(endpoints: Endpoints, apple_id: &str, password: &str) -> Result<Self, Error> {
        let pair = Zeroizing::new(format!("{}:{password}", apple_id.trim()));
        let authorization = Zeroizing::new(format!("Basic {}", B64.encode(pair.as_bytes())));
        Ok(Self {
            http: Http::new(&endpoints)?,
            endpoints,
            authorization,
        })
    }

    pub fn endpoints(&self) -> &Endpoints {
        &self.endpoints
    }

    /// One call of `method` with `depth` and the XML `body`; a redirect followed when it stays on
    /// Apple's hosts. A 207 is the answer; 401 and 403 are the password refused.
    fn call(
        &self,
        step: &'static str,
        method: Method,
        url: &str,
        depth: &str,
        body: &str,
        limit: usize,
    ) -> Result<(String, Answer), Error> {
        let mut url = url.to_owned();
        for _ in 0..=MAX_REDIRECTS {
            if !self.endpoints.allows(&url) {
                return Err(Error::unexpected(step, 0, "address"));
            }
            let mut jar = Jar::default();
            let answer = self.http.send(Call {
                step,
                method,
                url: url.clone(),
                headers: vec![
                    ("Authorization", self.authorization.to_string()),
                    ("Depth", depth.to_owned()),
                    ("Content-Type", "application/xml; charset=utf-8".to_owned()),
                ],
                body: Some(body.as_bytes().to_vec()),
                scope: Scope::None,
                limit,
                jar: &mut jar,
            })?;
            match answer.status {
                207 => return Ok((url, answer)),
                301 | 302 | 307 | 308 => {
                    let Some(location) = answer.header("location") else {
                        return Err(Error::unexpected(step, answer.status, "location"));
                    };
                    url = absolute(&url, location);
                }
                401 | 403 => return Err(Error::WrongPassword),
                429 | 503 => return Err(Error::Refused),
                status => return Err(Error::unexpected(step, status, "")),
            }
        }
        Err(Error::unexpected(step, 0, "redirects"))
    }

    /// `PROPFIND` of `props` (the inside of `<d:prop>`) at `url`.
    pub(crate) fn propfind(
        &self,
        step: &'static str,
        url: &str,
        depth: &str,
        props: &str,
    ) -> Result<Vec<Resource>, Error> {
        let body = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
             <d:propfind xmlns:d=\"DAV:\" xmlns:c=\"urn:ietf:params:xml:ns:caldav\" \
             xmlns:card=\"urn:ietf:params:xml:ns:carddav\" xmlns:cs=\"http://calendarserver.org/ns/\" \
             xmlns:ical=\"http://apple.com/ns/ical/\"><d:prop>{props}</d:prop></d:propfind>"
        );
        let (url, answer) = self.call(step, Method::Propfind, url, depth, &body, MAX_PROPFIND)?;
        self.multistatus(step, &url, &answer.body)
    }

    /// `REPORT` with `body` at `url`, depth 1.
    pub(crate) fn report(
        &self,
        step: &'static str,
        url: &str,
        body: &str,
    ) -> Result<Vec<Resource>, Error> {
        let (url, answer) = self.call(step, Method::Report, url, "1", body, MAX_REPORT)?;
        self.multistatus(step, &url, &answer.body)
    }

    /// The principal's address under `root` (`caldav.icloud.com` or `contacts.icloud.com`).
    pub(crate) fn principal(&self, step: &'static str, root: &str) -> Result<String, Error> {
        let found = self.propfind(
            step,
            &format!("{root}/"),
            "0",
            "<d:current-user-principal/>",
        )?;
        found
            .into_iter()
            .find_map(|r| r.principal)
            .ok_or_else(|| Error::unexpected(step, 207, "principal"))
    }

    /// The answer of a `PROPFIND` or `REPORT` read: each resource with its address made absolute
    /// against `url` and checked; a resource on another host than Apple's is left out.
    fn multistatus(
        &self,
        step: &'static str,
        url: &str,
        body: &[u8],
    ) -> Result<Vec<Resource>, Error> {
        let text = std::str::from_utf8(body).map_err(|_| Error::unexpected(step, 207, "utf-8"))?;
        let found = parse_multistatus(text).ok_or_else(|| Error::unexpected(step, 207, "xml"))?;
        let checked = |href: String| {
            let href = absolute(url, &href);
            self.endpoints.allows(&href).then_some(href)
        };
        let mut resources = Vec::new();
        for mut resource in found.into_iter().take(MAX_OBJECTS + MAX_COLLECTIONS) {
            let Some(href) = checked(std::mem::take(&mut resource.href)) else {
                continue;
            };
            resource.href = href;
            resource.principal = resource.principal.and_then(checked);
            resource.calendar_home = resource.calendar_home.and_then(checked);
            resource.addressbook_home = resource.addressbook_home.and_then(checked);
            resources.push(resource);
        }
        Ok(resources)
    }
}

/// `href` made absolute against `base`: kept when it names its scheme, else put on `base`'s
/// origin (an absolute path) or beside it.
pub(crate) fn absolute(base: &str, href: &str) -> String {
    let href = href.trim();
    if href.starts_with("https://") || href.starts_with("http://") {
        return href.to_owned();
    }
    let scheme_end = base.find("://").map_or(0, |i| i + 3);
    let origin_end = base[scheme_end..]
        .find('/')
        .map_or(base.len(), |i| scheme_end + i);
    if href.starts_with('/') {
        return format!("{}{href}", &base[..origin_end]);
    }
    let folder_end = base
        .rfind('/')
        .filter(|i| *i >= origin_end)
        .map_or(base.len(), |i| i + 1);
    let mut joined = base[..folder_end].to_owned();
    if !joined.ends_with('/') {
        joined.push('/');
    }
    joined.push_str(href);
    joined
}

/// The resources of a `multistatus`; `None` when it is not one (or holds a DTD).
pub(crate) fn parse_multistatus(text: &str) -> Option<Vec<Resource>> {
    const DAV: &str = "DAV:";
    const CALDAV: &str = "urn:ietf:params:xml:ns:caldav";
    const CARDDAV: &str = "urn:ietf:params:xml:ns:carddav";
    const CS: &str = "http://calendarserver.org/ns/";
    const ICAL: &str = "http://apple.com/ns/ical/";
    let document = roxmltree::Document::parse(text).ok()?;
    let root = document.root_element();
    if !root.has_tag_name((DAV, "multistatus")) {
        return None;
    }
    fn child<'a, 'i>(
        node: roxmltree::Node<'a, 'i>,
        ns: &str,
        name: &str,
    ) -> Option<roxmltree::Node<'a, 'i>> {
        node.children()
            .find(|c| c.is_element() && c.has_tag_name((ns, name)))
    }
    let text_of = |node: roxmltree::Node<'_, '_>| -> String {
        node.descendants()
            .filter(roxmltree::Node::is_text)
            .filter_map(|t| t.text())
            .collect::<String>()
            .trim()
            .to_owned()
    };
    let href_in = |node: roxmltree::Node<'_, '_>| {
        child(node, DAV, "href")
            .map(text_of)
            .filter(|h| !h.is_empty())
    };
    let mut resources = Vec::new();
    for response in root
        .children()
        .filter(|c| c.is_element() && c.has_tag_name((DAV, "response")))
    {
        let Some(href) = href_in(response) else {
            continue;
        };
        let mut resource = Resource {
            href,
            ..Resource::default()
        };
        for propstat in response
            .children()
            .filter(|c| c.is_element() && c.has_tag_name((DAV, "propstat")))
        {
            let ok = child(propstat, DAV, "status")
                .map(text_of)
                .is_some_and(|s| s.split_whitespace().nth(1) == Some("200"));
            let Some(prop) = child(propstat, DAV, "prop").filter(|_| ok) else {
                continue;
            };
            for p in prop.children().filter(roxmltree::Node::is_element) {
                let name = p.tag_name();
                let value = || Some(text_of(p)).filter(|v| !v.is_empty());
                match (name.namespace().unwrap_or(""), name.name()) {
                    (DAV, "current-user-principal") => resource.principal = href_in(p),
                    (CALDAV, "calendar-home-set") => resource.calendar_home = href_in(p),
                    (CARDDAV, "addressbook-home-set") => resource.addressbook_home = href_in(p),
                    (DAV, "displayname") => resource.name = value(),
                    (ICAL, "calendar-color") => resource.color = value(),
                    (ICAL, "calendar-order") => {
                        resource.order = value().and_then(|v| v.parse().ok());
                    }
                    (CS, "getctag") => resource.ctag = value(),
                    (DAV, "resourcetype") => {
                        resource.kinds = p
                            .children()
                            .filter(roxmltree::Node::is_element)
                            .map(|k| k.tag_name().name().to_owned())
                            .collect();
                    }
                    (CALDAV, "supported-calendar-component-set") => {
                        resource.components = p
                            .children()
                            .filter(|c| c.is_element() && c.has_tag_name((CALDAV, "comp")))
                            .filter_map(|c| c.attribute("name"))
                            .map(str::to_ascii_uppercase)
                            .collect();
                    }
                    (CALDAV, "calendar-data") | (CARDDAV, "address-data") => {
                        resource.data = p.text().map(str::to_owned).or_else(value);
                    }
                    _ => {}
                }
            }
        }
        resources.push(resource);
    }
    Some(resources)
}

/// Text put inside an XML element.
pub(crate) fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_specific_password_is_four_groups_of_four_letters() {
        assert_eq!(
            app_password("abcd-efgh-ijkl-mnop")
                .as_deref()
                .map(String::as_str),
            Some("abcd-efgh-ijkl-mnop")
        );
        assert_eq!(
            app_password(" ABCD efgh ijklmnop ")
                .as_deref()
                .map(String::as_str),
            Some("abcd-efgh-ijkl-mnop")
        );
        for bad in [
            "",
            "abcd-efgh-ijkl",
            "abcd-efgh-ijkl-mno1",
            "abcd-efgh-ijkl-mnop-q",
            "é".repeat(16).as_str(),
        ] {
            assert!(app_password(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn addresses_are_made_absolute() {
        let base = "https://caldav.icloud.com/";
        assert_eq!(
            absolute(base, "/123/principal/"),
            "https://caldav.icloud.com/123/principal/"
        );
        assert_eq!(
            absolute(base, "https://p42-caldav.icloud.com:443/123/calendars/"),
            "https://p42-caldav.icloud.com:443/123/calendars/"
        );
        assert_eq!(
            absolute(
                "https://p42-caldav.icloud.com/123/calendars/home/",
                "event.ics"
            ),
            "https://p42-caldav.icloud.com/123/calendars/home/event.ics"
        );
        assert_eq!(
            absolute("http://127.0.0.1:4000", "/caldav/"),
            "http://127.0.0.1:4000/caldav/"
        );
    }

    #[test]
    fn a_multistatus_gives_its_resources_and_only_what_apple_found() {
        let text = r##"<?xml version="1.0" encoding="UTF-8"?>
<multistatus xmlns="DAV:"><response><href>/123/calendars/home/</href>
<propstat><prop><displayname>Maison</displayname>
<calendar-color xmlns="http://apple.com/ns/ical/" symbolic-color="custom">#34AADCFF</calendar-color>
<resourcetype><collection/><calendar xmlns="urn:ietf:params:xml:ns:caldav"/></resourcetype>
<supported-calendar-component-set xmlns="urn:ietf:params:xml:ns:caldav"><comp name="VEVENT"/></supported-calendar-component-set>
<getctag xmlns="http://calendarserver.org/ns/">HwoQEgwAAA</getctag>
</prop><status>HTTP/1.1 200 OK</status></propstat>
<propstat><prop><calendar-order xmlns="http://apple.com/ns/ical/"/></prop><status>HTTP/1.1 404 Not Found</status></propstat>
</response></multistatus>"##;
        let found = parse_multistatus(text).unwrap();
        assert_eq!(found.len(), 1);
        let home = &found[0];
        assert_eq!(home.href, "/123/calendars/home/");
        assert_eq!(home.name.as_deref(), Some("Maison"));
        assert_eq!(home.color.as_deref(), Some("#34AADCFF"));
        assert_eq!(home.kinds, ["collection", "calendar"]);
        assert_eq!(home.components, ["VEVENT"]);
        assert_eq!(home.ctag.as_deref(), Some("HwoQEgwAAA"));
        assert_eq!(home.order, None);
        // Not a multistatus, or a DTD: refused.
        assert!(parse_multistatus("<html/>").is_none());
        assert!(
            parse_multistatus(
                "<!DOCTYPE m [<!ENTITY x \"y\">]><multistatus xmlns=\"DAV:\">&x;</multistatus>"
            )
            .is_none()
        );
    }

    #[test]
    fn the_password_is_never_printed() {
        let dav = Dav::new(
            Endpoints::local("http://127.0.0.1:1"),
            "ada@example.org",
            "abcd-efgh-ijkl-mnop",
        )
        .unwrap();
        let printed = format!("{dav:?}");
        assert!(!printed.contains("abcd") && printed.contains("redacted"));
        assert!(!printed.contains(&B64.encode("ada@example.org:abcd-efgh-ijkl-mnop")));
    }
}
