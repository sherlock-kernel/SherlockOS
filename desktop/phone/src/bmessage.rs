//! MAP's messages, bMessage 1.0 (Message Access Profile, 3.1.3): read when the phone gives one
//! (`Message::parse`), written for a reply (`reply`).
//!
//! ```text
//! BEGIN:BMSG
//! VERSION:1.0
//! STATUS:UNREAD
//! TYPE:SMS_GSM
//! FOLDER:TELECOM/MSG/INBOX
//! BEGIN:VCARD            the originator
//! VERSION:2.1
//! N:Martin;Claire
//! TEL:+33612345678
//! END:VCARD
//! BEGIN:BENV
//! BEGIN:VCARD            the recipient (this phone)
//! …
//! END:VCARD
//! BEGIN:BBODY
//! CHARSET:UTF-8
//! LENGTH:34
//! BEGIN:MSG
//! See you at 6?
//! END:MSG
//! END:BBODY
//! END:BENV
//! END:BMSG
//! ```

use crate::number;
use crate::text;
use crate::vcard;

/// The largest bMessage read, in bytes.
pub const MAX: usize = 64 * 1024;
/// The longest text kept of a message, in bytes.
pub const TEXT_MAX: usize = 8 * 1024;
/// The longest reply written, in bytes.
pub const REPLY_MAX: usize = 4 * 1024;

/// The kinds of message MAP gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Sms,
    Mms,
    Email,
    /// Instant messaging (MAP 1.3); an iPhone reports its iMessages as SMS.
    Im,
}

/// A message read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub kind: Kind,
    pub read: bool,
    /// The folder, in lower case: `telecom/msg/inbox`, `telecom/msg/sent`.
    pub folder: String,
    /// The originator's name, as the phone's vCard gives it, maybe empty.
    pub name: String,
    /// The originator's number (or address), cleaned; empty when the phone gives none.
    pub from: String,
    /// The recipients' numbers.
    pub to: Vec<String>,
    pub text: String,
}

/// What makes a bMessage unreadable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    TooLarge,
    NotBmessage,
    /// A block opened and never closed, or closed without being opened.
    Unbalanced,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLarge => write!(f, "bMessage larger than {MAX} bytes"),
            Self::NotBmessage => f.write_str("not a bMessage"),
            Self::Unbalanced => f.write_str("unbalanced bMessage blocks"),
        }
    }
}

impl std::error::Error for Error {}

/// The deepest nesting accepted (BMSG, BENV, BENV, BBODY, MSG and a vCard: well below).
const DEPTH_MAX: usize = 8;

impl Message {
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() > MAX {
            return Err(Error::TooLarge);
        }
        let content = String::from_utf8_lossy(bytes);
        let mut lines = content
            .split('\n')
            .map(|l| l.strip_suffix('\r').unwrap_or(l));
        match lines.by_ref().find(|l| !l.trim().is_empty()) {
            Some(first) if first.trim().eq_ignore_ascii_case("BEGIN:BMSG") => {}
            _ => return Err(Error::NotBmessage),
        }
        let mut stack: Vec<String> = vec!["BMSG".to_owned()];
        let mut message = Message {
            kind: Kind::Sms,
            read: false,
            folder: String::new(),
            name: String::new(),
            from: String::new(),
            to: Vec::new(),
            text: String::new(),
        };
        let mut card: Vec<String> = Vec::new();
        let mut body: Vec<&str> = Vec::new();
        let mut parts = 0;
        for line in lines {
            let inside_msg = stack.last().is_some_and(|b| b == "MSG");
            let upper = line.trim().to_ascii_uppercase();
            if inside_msg {
                // Only a line that starts with it ends the text: a reply indents its own.
                if line.trim_end().eq_ignore_ascii_case("END:MSG") {
                    stack.pop();
                } else {
                    body.push(line);
                }
                continue;
            }
            if let Some(block) = upper.strip_prefix("BEGIN:") {
                if stack.len() >= DEPTH_MAX {
                    return Err(Error::Unbalanced);
                }
                if block == "MSG" {
                    if parts > 0 {
                        body.push("");
                    }
                    parts += 1;
                }
                if block == "VCARD" {
                    card.clear();
                }
                stack.push(block.to_owned());
                continue;
            }
            if let Some(block) = upper.strip_prefix("END:") {
                if stack.last().map(String::as_str) != Some(block) {
                    return Err(Error::Unbalanced);
                }
                stack.pop();
                if block == "VCARD" {
                    // The originator's vCard is the one right in BMSG; the recipients' are in
                    // the envelope.
                    let in_envelope = stack.iter().any(|b| b == "BENV");
                    let found = vcard::Contact::from_lines(&card);
                    if in_envelope {
                        message.to.extend(found.numbers.into_iter().take(16));
                    } else {
                        message.name = found.name;
                        message.from = found.numbers.into_iter().next().unwrap_or_default();
                    }
                }
                if stack.is_empty() {
                    break;
                }
                continue;
            }
            if stack.last().is_some_and(|b| b == "VCARD") {
                if card.len() < 64 {
                    card.push(line.to_owned());
                }
                continue;
            }
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            let value = value.trim();
            match key.trim().to_ascii_uppercase().as_str() {
                "STATUS" => message.read = value.eq_ignore_ascii_case("READ"),
                "TYPE" => {
                    message.kind = match value.to_ascii_uppercase().as_str() {
                        "MMS" => Kind::Mms,
                        "EMAIL" => Kind::Email,
                        "IM" => Kind::Im,
                        _ => Kind::Sms,
                    }
                }
                "FOLDER" => message.folder = text::clean_str(value, 128).to_ascii_lowercase(),
                _ => {}
            }
        }
        if !stack.is_empty() {
            return Err(Error::Unbalanced);
        }
        message.text = text::clean_str(&body.join("\n"), TEXT_MAX);
        message.name = text::one_line(&text::clean_str(&message.name, 128));
        Ok(message)
    }
}

/// Why a reply cannot be written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplyError {
    /// Not a number a phone can send a message to.
    Number,
    Empty,
    TooLong,
}

impl std::fmt::Display for ReplyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Number => f.write_str("not a phone number"),
            Self::Empty => f.write_str("empty message"),
            Self::TooLong => write!(f, "message longer than {REPLY_MAX} bytes"),
        }
    }
}

impl std::error::Error for ReplyError {}

/// The bMessage of a reply of `text` to `to`, for `PushMessage` into the outbox. The number is
/// checked (`number::dialable`), the text cleaned; a line of it that could close a block of the
/// bMessage is indented by a space.
pub fn reply(to: &str, text: &str) -> Result<String, ReplyError> {
    let to = number::dialable(to).ok_or(ReplyError::Number)?;
    if text.len() > REPLY_MAX {
        return Err(ReplyError::TooLong);
    }
    let text = text::clean_str(text, REPLY_MAX);
    if text.is_empty() {
        return Err(ReplyError::Empty);
    }
    let lines: Vec<String> = text
        .split('\n')
        .map(|line| {
            let upper = line.trim_start().to_ascii_uppercase();
            if upper.starts_with("BEGIN:") || upper.starts_with("END:") {
                format!(" {line}")
            } else {
                line.to_owned()
            }
        })
        .collect();
    let msg = format!("BEGIN:MSG\r\n{}\r\nEND:MSG\r\n", lines.join("\r\n"));
    Ok(format!(
        "BEGIN:BMSG\r\nVERSION:1.0\r\nSTATUS:READ\r\nTYPE:SMS_GSM\r\nFOLDER:TELECOM/MSG/OUTBOX\r\n\
         BEGIN:VCARD\r\nVERSION:2.1\r\nN:\r\nTEL:\r\nEND:VCARD\r\n\
         BEGIN:BENV\r\nBEGIN:VCARD\r\nVERSION:2.1\r\nN:\r\nTEL:{to}\r\nEND:VCARD\r\n\
         BEGIN:BBODY\r\nCHARSET:UTF-8\r\nLENGTH:{}\r\n{msg}END:BBODY\r\nEND:BENV\r\nEND:BMSG\r\n",
        msg.len()
    ))
}
