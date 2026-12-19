//! « Contacts » (lot IC-12): the iCloud contacts found by their name, their organisation, an
//! address or a number, as Spotlight and Raycast find them. Enter writes to the first address
//! (`mailto:` by `xdg-open`, the mail application of the session), or copies the number of a
//! contact without one; Ctrl + K offers each address and each number, to write, call (`tel:`)
//! or copy.
//!
//! The contacts come from the iCloud service (`org.sherlockos.ICloud1.Dav.Contacts`, ADR 0077),
//! read by a thread each time the sources are made, never on the interface's thread. Without
//! the service, or before the user connects the calendars and contacts in Control Room, the
//! section stays away.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use sherlock_ui::launcher::{Glyph, text};

use crate::search::fold;
use crate::source::{Action, Command, Hit, Query, Source, Tile};

/// The contacts shown at most.
pub const MAX_CONTACTS: usize = 3;
/// The shortest query that looks in the contacts.
pub const MIN_QUERY: usize = 2;
/// The fewest digits a query needs to look in the numbers.
pub const MIN_DIGITS: usize = 3;
/// What opens `mailto:` and `tel:` links: the session's default application for each.
pub const OPENER: &str = "xdg-open";

/// A contact as the service gives it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Contact {
    pub name: String,
    pub organization: String,
    pub emails: Vec<String>,
    pub phones: Vec<String>,
}

/// A contact and its words folded once.
#[derive(Debug, Clone)]
struct Entry {
    contact: Contact,
    /// Its name, then its organisation and addresses, folded.
    name: String,
    others: String,
    /// The digits of each number.
    digits: Vec<String>,
}

impl Entry {
    fn new(contact: Contact) -> Self {
        Self {
            name: fold(&contact.name),
            others: fold(&format!(
                "{}\n{}",
                contact.organization,
                contact.emails.join("\n")
            )),
            digits: contact.phones.iter().map(|p| digits(p)).collect(),
            contact,
        }
    }

    /// How well it answers `query`: each term starts a word of its name (best), or is in its
    /// name, its organisation or an address; or the query's digits are in one of its numbers.
    fn score(&self, query: &Query) -> Option<u32> {
        let wanted = digits(&query.raw);
        let only_digits = query
            .raw
            .chars()
            .all(|c| c.is_ascii_digit() || " +-.()".contains(c));
        if only_digits {
            if wanted.len() < MIN_DIGITS {
                return None;
            }
            // `06 12…` typed for `+33 6 12…`: the national 0 dropped.
            let national = wanted.strip_prefix('0').unwrap_or(&wanted);
            return self
                .digits
                .iter()
                .any(|d| {
                    d.contains(&wanted) || (national.len() >= MIN_DIGITS && d.contains(national))
                })
                .then_some(1);
        }
        let mut total = 0;
        for term in &query.terms {
            total += if starts_a_word(&self.name, term) {
                3
            } else if self.name.contains(term.as_str()) {
                2
            } else if self.others.contains(term.as_str()) {
                1
            } else {
                return None;
            };
        }
        if self.name == query.terms.join(" ") {
            total += 10;
        }
        Some(total)
    }
}

/// The digits of a number: `+33 6 12…` is `33612…`.
pub fn digits(text: &str) -> String {
    text.chars().filter(char::is_ascii_digit).collect()
}

/// Whether `term` starts a word of `text`.
fn starts_a_word(text: &str, term: &str) -> bool {
    text.match_indices(term).any(|(at, _)| {
        text[..at]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric())
    })
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The contacts, kept up to date. Cheap to clone: the clones share them.
#[derive(Debug, Clone, Default)]
pub struct Live(Arc<Mutex<Vec<Entry>>>);

impl Live {
    /// Contacts that never change: the tests'.
    pub fn fixed(list: Vec<Contact>) -> Self {
        let live = Self::default();
        live.set(list);
        live
    }

    fn set(&self, list: Vec<Contact>) {
        *lock(&self.0) = list.into_iter().map(Entry::new).collect();
    }

    /// The session's: read again from the service by a thread each time it is asked, one
    /// reading at a time; the contacts read before answer meanwhile.
    pub fn session() -> Self {
        static SESSION: OnceLock<Live> = OnceLock::new();
        static READING: AtomicBool = AtomicBool::new(false);
        let live = SESSION.get_or_init(Self::default).clone();
        if !READING.swap(true, Ordering::AcqRel) {
            let kept = live.clone();
            let spawned = std::thread::Builder::new()
                .name("launcher-contacts".into())
                .spawn(move || {
                    match read() {
                        Ok(list) => kept.set(list),
                        Err(error) => tracing::debug!(%error, "no iCloud contacts in the launcher"),
                    }
                    READING.store(false, Ordering::Release);
                });
            if let Err(error) = spawned {
                READING.store(false, Ordering::Release);
                tracing::warn!(%error, "the contacts will not be found");
            }
        }
        live
    }

    /// How many there are.
    pub fn len(&self) -> usize {
        lock(&self.0).len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// A contact on the bus: uid, name, organisation, addresses, numbers.
type Wire = (String, String, String, Vec<String>, Vec<String>);

/// The contacts of the iCloud service, on the session bus.
fn read() -> zbus::Result<Vec<Contact>> {
    let bus = zbus::blocking::Connection::session()?;
    let proxy = zbus::blocking::Proxy::new(
        &bus,
        "org.sherlockos.ICloud1",
        "/org/sherlockos/ICloud1",
        "org.sherlockos.ICloud1.Dav",
    )?;
    let found: Vec<Wire> = proxy.call("Contacts", &())?;
    Ok(found
        .into_iter()
        .map(|(_, name, organization, emails, phones)| Contact {
            name,
            organization,
            emails,
            phones,
        })
        .collect())
}

/// The source.
#[derive(Debug, Clone)]
pub struct Contacts {
    live: Live,
}

impl Contacts {
    pub fn new(live: Live) -> Self {
        Self { live }
    }
}

/// `xdg-open` of a link.
fn open(link: String) -> Action {
    Action::Start(Command {
        program: OPENER.into(),
        args: vec![link.into()],
        dir: None,
        app: None,
    })
}

fn row(title: String, glyph: Glyph, action: Action) -> Hit {
    Hit {
        title,
        subtitle: None,
        tile: Tile::Glyph(glyph),
        action,
        app: None,
        actions: Vec::new(),
    }
}

/// A link's address, without what would end it or add a header (`?`, `#`, spaces).
fn in_link(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_whitespace() && !"?#&<>\"".contains(*c))
        .collect()
}

/// The result of `contact`: its name, its first address and number beneath, and its actions.
fn hit(contact: &Contact) -> Hit {
    let mut actions = Vec::new();
    for email in &contact.emails {
        actions.push(row(
            text::contact_write(email),
            Glyph::Mail,
            open(format!("mailto:{}", in_link(email))),
        ));
        actions.push(row(
            text::contact_copy_email(email),
            Glyph::Copy,
            Action::Copy(email.clone()),
        ));
    }
    for phone in &contact.phones {
        actions.push(row(
            text::contact_call(phone),
            Glyph::Phone,
            open(format!("tel:{}", in_link(phone))),
        ));
        actions.push(row(
            text::contact_copy_phone(phone),
            Glyph::Copy,
            Action::Copy(phone.clone()),
        ));
    }
    let action = match (contact.emails.first(), contact.phones.first()) {
        (Some(email), _) => open(format!("mailto:{}", in_link(email))),
        (None, Some(phone)) => Action::Copy(phone.clone()),
        (None, None) => Action::Disabled,
    };
    let line: Vec<&str> = contact
        .emails
        .first()
        .into_iter()
        .chain(contact.phones.first())
        .map(String::as_str)
        .collect();
    let subtitle = match (line.is_empty(), contact.organization.is_empty()) {
        (true, _) => contact.organization.clone(),
        (false, true) => line.join(" · "),
        (false, false) => format!("{} · {}", contact.organization, line.join(" · ")),
    };
    Hit {
        title: contact.name.clone(),
        subtitle: (!subtitle.is_empty()).then_some(subtitle),
        tile: Tile::Glyph(Glyph::Person),
        action,
        app: None,
        actions,
    }
}

impl Source for Contacts {
    fn section(&self) -> &'static str {
        text::CONTACTS.get()
    }

    /// Best score first, then by name.
    fn search(&self, query: &Query, limit: usize) -> Vec<Hit> {
        if query.raw.trim().chars().count() < MIN_QUERY {
            return Vec::new();
        }
        let all = lock(&self.live.0);
        let mut found: Vec<(u32, &Entry)> = all
            .iter()
            .filter_map(|entry| Some((entry.score(query)?, entry)))
            .collect();
        found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
        found
            .into_iter()
            .take(limit.min(MAX_CONTACTS))
            .map(|(_, entry)| hit(&entry.contact))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contact(name: &str, organization: &str, emails: &[&str], phones: &[&str]) -> Contact {
        Contact {
            name: name.into(),
            organization: organization.into(),
            emails: emails.iter().map(|e| (*e).to_owned()).collect(),
            phones: phones.iter().map(|p| (*p).to_owned()).collect(),
        }
    }

    pub(crate) fn sample() -> Vec<Contact> {
        vec![
            contact(
                "Léa Martin",
                "Atelier Martin",
                &["lea.martin@example.org"],
                &["+33 6 12 34 56 78"],
            ),
            contact("Marc Dubois", "", &[], &["04 72 98 76 54"]),
            contact("Grace Hopper", "", &["grace@example.com"], &[]),
        ]
    }

    fn titles(source: &Contacts, query: &str) -> Vec<String> {
        source
            .search(&Query::new(query), 10)
            .into_iter()
            .map(|h| h.title)
            .collect()
    }

    #[test]
    fn found_by_name_organisation_address_or_number() {
        let source = Contacts::new(Live::fixed(sample()));
        assert_eq!(titles(&source, "lea"), ["Léa Martin"]);
        assert_eq!(titles(&source, "martin"), ["Léa Martin"]);
        assert_eq!(titles(&source, "atelier"), ["Léa Martin"]);
        assert_eq!(titles(&source, "grace@"), ["Grace Hopper"]);
        assert_eq!(titles(&source, "06 12 34"), ["Léa Martin"]);
        assert_eq!(titles(&source, "+33612"), ["Léa Martin"]);
        assert_eq!(titles(&source, "0472"), ["Marc Dubois"]);
        assert!(titles(&source, "l").is_empty());
        assert!(titles(&source, "12").is_empty());
        assert!(titles(&source, "zorro").is_empty());
    }

    #[test]
    fn enter_writes_and_the_actions_write_call_and_copy() {
        let source = Contacts::new(Live::fixed(sample()));
        let lea = source.search(&Query::new("lea"), 10).remove(0);
        assert_eq!(
            lea.subtitle.as_deref(),
            Some("Atelier Martin · lea.martin@example.org · +33 6 12 34 56 78")
        );
        assert_eq!(lea.tile, Tile::Glyph(Glyph::Person));
        let Action::Start(command) = &lea.action else {
            panic!("{:?}", lea.action);
        };
        assert_eq!(command.program, OPENER);
        assert_eq!(command.args, ["mailto:lea.martin@example.org"]);
        let actions: Vec<&Action> = lea.actions.iter().map(|a| &a.action).collect();
        assert_eq!(actions.len(), 4);
        assert_eq!(*actions[1], Action::Copy("lea.martin@example.org".into()));
        let Action::Start(call) = actions[2] else {
            panic!("{:?}", actions[2]);
        };
        assert_eq!(call.args, ["tel:+33612345678"]);
        assert_eq!(*actions[3], Action::Copy("+33 6 12 34 56 78".into()));
        // Without an address, Enter copies the number.
        let marc = source.search(&Query::new("marc"), 10).remove(0);
        assert_eq!(marc.action, Action::Copy("04 72 98 76 54".into()));
    }

    #[test]
    fn a_link_holds_nothing_else() {
        assert_eq!(in_link("a@b.fr?cc=x@y.fr"), "a@b.frcc=x@y.fr");
        assert_eq!(in_link("+33 6 12"), "+33612");
    }
}
