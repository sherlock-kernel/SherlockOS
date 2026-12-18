//! vCard (RFC 2426, 6350) as iCloud's CardDAV gives it, for lot IC-12: a contact's name, its
//! organisation, its addresses and its numbers. Apple writes version 3.0, groups some lines
//! (`item1.EMAIL`), and keeps its groups of contacts as cards of their own
//! (`X-ADDRESSBOOKSERVER-KIND:group`), which are not contacts.
//!
//! What comes from Apple is untrusted: the card is bounded, its lines unfolded, its values
//! unescaped and cleaned; a card without a name, an address nor a number is left out.

/// The longest card read, and the most addresses and numbers kept.
const MAX_CARD: usize = 256 * 1024;
const MAX_EACH: usize = 8;
/// The longest name, address or number kept, in characters.
const MAX_TEXT: usize = 128;

/// A contact.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Contact {
    /// `UID`.
    pub uid: String,
    /// `FN`, else `N`'s given and family names, else the organisation.
    pub name: String,
    pub organization: String,
    pub emails: Vec<String>,
    pub phones: Vec<String>,
}

/// A text value unescaped (`\n`, `\,`, `\;`, `\\`), without control characters, bounded.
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
    crate::caldav::clean_name(&out)
        .chars()
        .take(MAX_TEXT)
        .collect()
}

/// The parts of a structured value (`N`, `ORG`), split at the `;` that are not escaped.
fn parts(value: &str) -> Vec<String> {
    let mut found = vec![String::new()];
    let mut escaped = false;
    for c in value.chars() {
        match (escaped, c) {
            (false, '\\') => {
                escaped = true;
                if let Some(last) = found.last_mut() {
                    last.push('\\');
                }
                continue;
            }
            (false, ';') => found.push(String::new()),
            _ => {
                if let Some(last) = found.last_mut() {
                    last.push(c);
                }
            }
        }
        escaped = false;
        if found.len() > 16 {
            break;
        }
    }
    found.iter().map(|p| text(p)).collect()
}

/// An address that looks like one: one `@`, no space, 254 characters.
fn email(value: &str) -> Option<String> {
    let value = text(value).trim_start_matches("mailto:").trim().to_owned();
    let (local, domain) = value.split_once('@')?;
    let ok = !local.is_empty()
        && domain.contains('.')
        && !domain.contains('@')
        && value.len() <= 254
        && !value
            .chars()
            .any(|c| c.is_whitespace() || c == '<' || c == '>');
    ok.then_some(value)
}

/// A number as written (`+33 6 12 34 56 78`), with digits; `tel:` dropped.
fn phone(value: &str) -> Option<String> {
    let value = text(value).trim_start_matches("tel:").trim().to_owned();
    let digits = value.chars().filter(char::is_ascii_digit).count();
    let ok = (3..=20).contains(&digits)
        && value
            .chars()
            .all(|c| c.is_ascii_digit() || " +-.()/#*".contains(c) || c == '\u{a0}');
    ok.then_some(value)
}

/// The digits of a number, for the search: `+33 6 12…` is `33612…`.
pub fn digits(phone: &str) -> String {
    phone.chars().filter(char::is_ascii_digit).collect()
}

/// The lines of `text`, unfolded.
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

/// The contacts of a text that holds one card or more.
pub fn parse(text_of: &str) -> Vec<Contact> {
    if text_of.len() > MAX_CARD {
        return Vec::new();
    }
    let mut found = Vec::new();
    let mut card: Option<(Contact, Vec<String>, bool)> = None;
    for line in unfold(text_of) {
        let Some((head, value)) = line.split_once(':') else {
            continue;
        };
        let mut params = head.split(';');
        let name = params.next().unwrap_or("").trim().to_ascii_uppercase();
        // `item1.EMAIL`: Apple's group of lines.
        let name = name.rsplit('.').next().unwrap_or("").to_owned();
        match name.as_str() {
            "BEGIN" if value.trim().eq_ignore_ascii_case("VCARD") => {
                card = Some((Contact::default(), Vec::new(), false));
            }
            "END" if value.trim().eq_ignore_ascii_case("VCARD") => {
                if let Some((mut contact, n, group)) = card.take() {
                    if contact.name.is_empty() {
                        // `N`: family; given; additional; prefixes; suffixes.
                        let given = n.get(1).cloned().unwrap_or_default();
                        let family = n.first().cloned().unwrap_or_default();
                        contact.name = format!("{given} {family}").trim().to_owned();
                    }
                    if contact.name.is_empty() {
                        contact.name.clone_from(&contact.organization);
                    }
                    let useful = !contact.name.is_empty()
                        && (!contact.emails.is_empty() || !contact.phones.is_empty());
                    if useful && !group {
                        found.push(contact);
                    }
                }
            }
            _ => {
                let Some((contact, n, group)) = card.as_mut() else {
                    continue;
                };
                match name.as_str() {
                    "UID" => contact.uid = text(value),
                    "FN" => contact.name = text(value),
                    "N" => *n = parts(value),
                    "ORG" => {
                        contact.organization = parts(value)
                            .into_iter()
                            .filter(|p| !p.is_empty())
                            .collect::<Vec<_>>()
                            .join(", ");
                    }
                    "EMAIL" if contact.emails.len() < MAX_EACH => {
                        if let Some(address) = email(value)
                            && !contact.emails.contains(&address)
                        {
                            contact.emails.push(address);
                        }
                    }
                    "TEL" if contact.phones.len() < MAX_EACH => {
                        if let Some(number) = phone(value)
                            && !contact.phones.contains(&number)
                        {
                            contact.phones.push(number);
                        }
                    }
                    "X-ADDRESSBOOKSERVER-KIND" | "KIND" => {
                        *group = value.trim().eq_ignore_ascii_case("group");
                    }
                    _ => {}
                }
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apple_s_card_with_its_groups_of_lines() {
        let card = "BEGIN:VCARD\r\nVERSION:3.0\r\nPRODID:-//Apple Inc.//iPhone OS 26.1//EN\r\n\
                    N:Lovelace;Ada;;;\r\nFN:Ada Lovelace\r\nORG:Analytical Engines\\, Ltd;\r\n\
                    item1.EMAIL;type=INTERNET;type=pref:ada@example.org\r\n\
                    EMAIL;type=INTERNET;type=WORK:ada@work.example\r\n\
                    TEL;type=CELL;type=VOICE;type=pref:+33 6 12 34 56 78\r\n\
                    TEL;type=HOME:01 23 45 \r\n 67 89\r\nUID:A-1\r\nEND:VCARD\r\n";
        let found = parse(card);
        assert_eq!(found.len(), 1);
        let ada = &found[0];
        assert_eq!(ada.name, "Ada Lovelace");
        assert_eq!(ada.organization, "Analytical Engines, Ltd");
        assert_eq!(ada.emails, ["ada@example.org", "ada@work.example"]);
        assert_eq!(ada.phones, ["+33 6 12 34 56 78", "01 23 45 67 89"]);
        assert_eq!(ada.uid, "A-1");
        assert_eq!(digits(&ada.phones[0]), "33612345678");
    }

    #[test]
    fn names_from_n_or_the_organisation_and_what_is_left_out() {
        let cards = "BEGIN:VCARD\r\nN:Hopper;Grace;;;\r\nTEL:555 0100\r\nEND:VCARD\r\n\
                     BEGIN:VCARD\r\nORG:Boulangerie Paul\r\nTEL:04 72 00 00 00\r\nEND:VCARD\r\n\
                     BEGIN:VCARD\r\nFN:Sans moyen\r\nEND:VCARD\r\n\
                     BEGIN:VCARD\r\nFN:Famille\r\nX-ADDRESSBOOKSERVER-KIND:group\r\nEMAIL:a@b.fr\r\nEND:VCARD\r\n\
                     BEGIN:VCARD\r\nFN:Mauvais\r\nEMAIL:pas une adresse\r\nTEL:abc\r\nEND:VCARD\r\n\
                     BEGIN:VCARD\r\nFN:Caché\u{202E}\r\nEMAIL:x@y.org\r\nEND:VCARD\r\n";
        let names: Vec<String> = parse(cards).into_iter().map(|c| c.name).collect();
        assert_eq!(names, ["Grace Hopper", "Boulangerie Paul", "Caché"]);
        assert!(parse(&"x".repeat(MAX_CARD + 1)).is_empty());
        assert!(parse("END:VCARD\r\nFN:x\r\n").is_empty());
    }
}
