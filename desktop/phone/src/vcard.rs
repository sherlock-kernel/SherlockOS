//! PBAP's phone book: vCards 2.1 and 3.0 as a phone writes them, read for the contacts' names
//! and numbers only (`FN`, `N`, `TEL`). Everything else of a card is skipped unread.

use crate::number;
use crate::text;

/// The largest phone book read, in bytes.
pub const MAX: usize = 8 * 1024 * 1024;
/// The most contacts kept.
pub const CONTACTS_MAX: usize = 5000;
/// The most numbers kept per contact.
pub const NUMBERS_MAX: usize = 16;
/// The longest line read (folded lines joined), in bytes: a photo's line is longer and skipped.
const LINE_MAX: usize = 4096;
/// The longest name kept, in bytes.
pub const NAME_MAX: usize = 128;

/// A contact: its name and its numbers, cleaned.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Contact {
    pub name: String,
    pub numbers: Vec<String>,
}

/// The lines of `content` unfolded: a line that starts with a space or a tab continues the
/// previous one (RFC 2425); a quoted-printable line that ends with `=` continues on the next.
fn unfold(content: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut soft = false;
    for raw in content.split('\n') {
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        let continues = soft || raw.starts_with(' ') || raw.starts_with('\t');
        match lines.last_mut() {
            Some(last) if continues => {
                let part = if soft { raw } else { &raw[1..] };
                if last.len() + part.len() <= LINE_MAX {
                    last.push_str(part);
                }
            }
            _ => lines.push(raw.chars().take(LINE_MAX).collect()),
        }
        soft = lines.last().is_some_and(|l| {
            l.to_ascii_uppercase().contains("QUOTED-PRINTABLE") && l.ends_with('=')
        });
        if soft && let Some(last) = lines.last_mut() {
            last.pop();
        }
    }
    lines
}

/// Quoted-printable (vCard 2.1's `ENCODING=QUOTED-PRINTABLE`) decoded to bytes.
fn quoted_printable(value: &str) -> Vec<u8> {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'='
            && let Some(hex) = value.get(i + 1..i + 3)
            && let Ok(byte) = u8::from_str_radix(hex, 16)
        {
            out.push(byte);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}

/// A value's escapes undone (`\,` `\;` `\\` `\n`).
fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n' | 'N') => out.push(' '),
                Some(other) => out.push(other),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// A property's name (without its group and parameters) and its value, decoded.
fn property(line: &str) -> Option<(String, String)> {
    let (head, value) = line.split_once(':')?;
    let mut parts = head.split(';');
    let name = parts.next()?;
    let name = name
        .rsplit('.')
        .next()
        .unwrap_or(name)
        .trim()
        .to_ascii_uppercase();
    let quoted = parts.any(|p| p.to_ascii_uppercase().contains("QUOTED-PRINTABLE"));
    let value = if quoted {
        String::from_utf8_lossy(&quoted_printable(value)).into_owned()
    } else {
        value.to_owned()
    };
    Some((name, value))
}

impl Contact {
    /// The contact of the lines of one card (between `BEGIN:VCARD` and `END:VCARD`).
    pub fn from_lines<S: AsRef<str>>(lines: &[S]) -> Self {
        let joined = lines
            .iter()
            .map(AsRef::as_ref)
            .collect::<Vec<_>>()
            .join("\n");
        let mut contact = Contact::default();
        let mut structured = String::new();
        for line in unfold(&joined) {
            let Some((name, value)) = property(&line) else {
                continue;
            };
            match name.as_str() {
                "FN" => contact.name = clean_name(&unescape(&value)),
                "N" => structured = structured_name(&value),
                "TEL" if contact.numbers.len() < NUMBERS_MAX => {
                    let value = value.strip_prefix("tel:").unwrap_or(&value);
                    let number = text::one_line(&text::clean_str(&unescape(value), 64));
                    if number::digits(&number).len() >= 2 && !contact.numbers.contains(&number) {
                        contact.numbers.push(number);
                    }
                }
                _ => {}
            }
        }
        if contact.name.is_empty() {
            contact.name = structured;
        }
        contact
    }
}

fn clean_name(name: &str) -> String {
    text::one_line(&text::clean_str(name, NAME_MAX))
}

/// `N:Family;Given;Additional;Prefix;Suffix` as « Given Family ».
fn structured_name(value: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            }
            ';' => parts.push(std::mem::take(&mut current)),
            c => current.push(c),
        }
    }
    parts.push(current);
    let get = |i: usize| parts.get(i).map(|p| p.trim()).unwrap_or("");
    let name = [get(3), get(1), get(2), get(0), get(4)]
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    clean_name(&name)
}

/// The contacts of a phone book: at most `CONTACTS_MAX`, those without a number left out (they
/// name nothing the phone shows). Too large a book is not read.
pub fn parse(bytes: &[u8]) -> Option<Vec<Contact>> {
    if bytes.len() > MAX {
        return None;
    }
    let content = String::from_utf8_lossy(bytes);
    let mut contacts = Vec::new();
    let mut card: Option<Vec<&str>> = None;
    for line in content.split('\n') {
        let trimmed = line.trim().to_ascii_uppercase();
        if trimmed == "BEGIN:VCARD" {
            card = Some(Vec::new());
        } else if trimmed == "END:VCARD" {
            if let Some(lines) = card.take() {
                let contact = Contact::from_lines(&lines);
                if !contact.numbers.is_empty() {
                    contacts.push(contact);
                    if contacts.len() >= CONTACTS_MAX {
                        break;
                    }
                }
            }
        } else if let Some(lines) = card.as_mut()
            && lines.len() < 256
        {
            lines.push(line);
        }
    }
    Some(contacts)
}
