//! Phone numbers as a phone writes them (`+33 6 12 34 56 78`, `06 12 34 56 78`,
//! `(555) 010-0199`), compared the way a person would: on their digits, the last nine when both
//! have that many, so that the national and the international forms of a number meet.

use std::collections::HashMap;

/// The digits compared, at most: a national number without its trunk prefix in most countries.
pub const TAIL: usize = 9;
/// The longest number dialled or written to, in characters.
pub const DIAL_MAX: usize = 32;

/// The digits of `number`.
pub fn digits(number: &str) -> String {
    number.chars().filter(char::is_ascii_digit).collect()
}

/// What two numbers are compared by: their last `TAIL` digits, or all of them when shorter.
/// Empty for a text without a digit (an e-mail address, « Inconnu »).
pub fn key(number: &str) -> String {
    let digits = digits(number);
    let skip = digits.len().saturating_sub(TAIL);
    digits[skip..].to_owned()
}

/// Whether `a` and `b` are the same number.
pub fn same(a: &str, b: &str) -> bool {
    let (a, b) = (key(a), key(b));
    !a.is_empty() && a == b
}

/// `number` as it can be dialled or written to: `+` at its start, digits, `*` and `#`; the
/// spaces, dots, dashes and brackets taken off. `None` for anything else, or too long.
pub fn dialable(number: &str) -> Option<String> {
    let mut out = String::new();
    for (i, c) in number.trim().chars().enumerate() {
        match c {
            '0'..='9' | '*' | '#' => out.push(c),
            '+' if i == 0 => out.push(c),
            ' ' | '.' | '-' | '(' | ')' | '\u{a0}' => {}
            _ => return None,
        }
    }
    let has_digit = out.chars().any(|c| c.is_ascii_digit());
    (has_digit && out.len() <= DIAL_MAX).then_some(out)
}

/// The names of the contacts by number, for messages and calls.
#[derive(Debug, Clone, Default)]
pub struct Book {
    names: HashMap<String, String>,
}

impl Book {
    /// The book of `contacts`: the first contact with a number keeps it.
    pub fn new(contacts: &[crate::vcard::Contact]) -> Self {
        let mut names = HashMap::new();
        for contact in contacts {
            if contact.name.is_empty() {
                continue;
            }
            for number in &contact.numbers {
                let key = key(number);
                if !key.is_empty() {
                    names.entry(key).or_insert_with(|| contact.name.clone());
                }
            }
        }
        Self { names }
    }

    /// The name of `number`, when a contact has it.
    pub fn name(&self, number: &str) -> Option<&str> {
        let key = key(number);
        if key.is_empty() {
            return None;
        }
        self.names.get(&key).map(String::as_str)
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}
