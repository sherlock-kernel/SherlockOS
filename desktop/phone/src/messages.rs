//! The conversations of the session (lot PL-04, ADR 0078): kept **in memory only**, by the
//! service, bounded, gone at the end of the session or with « Tout effacer ». Messages are filed
//! by their correspondent's number, compared as a person would (`number::key`), so that a reply
//! sent from here and a message received from the phone meet in one conversation.

use std::collections::VecDeque;

use crate::number;
use crate::text;

/// The most messages kept per conversation, and in all.
pub const PER_CONVERSATION: usize = 200;
pub const TOTAL: usize = 2000;
/// The most conversations kept.
pub const CONVERSATIONS: usize = 500;

/// Where a message is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Received,
    /// A reply pushed to the phone, not confirmed yet.
    Sending,
    Sent,
    /// The phone did not take it: « Non envoyé », « Réessayer ».
    Failed,
}

impl Status {
    pub fn key(self) -> &'static str {
        match self {
            Self::Received => "received",
            Self::Sending => "sending",
            Self::Sent => "sent",
            Self::Failed => "failed",
        }
    }

    pub fn from_key(key: &str) -> Self {
        match key {
            "sending" => Self::Sending,
            "sent" => Self::Sent,
            "failed" => Self::Failed,
            _ => Self::Received,
        }
    }
}

/// One message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub id: u64,
    /// When it came or left, seconds since the epoch, the computer's clock.
    pub time: i64,
    pub outgoing: bool,
    pub text: String,
    pub status: Status,
}

/// One conversation: one correspondent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conversation {
    /// What it is found by: `number::key` of the number, else the address in lower case.
    pub key: String,
    /// The number as the phone wrote it, to reply to.
    pub number: String,
    /// The correspondent's name: the contact's, else the phone's vCard's, else empty.
    pub name: String,
    pub messages: VecDeque<Message>,
    pub unread: u32,
}

impl Conversation {
    /// The name to show: the contact's, else the number.
    pub fn title(&self) -> &str {
        if self.name.is_empty() {
            &self.number
        } else {
            &self.name
        }
    }

    pub fn last(&self) -> Option<&Message> {
        self.messages.back()
    }
}

/// The key of `number`.
pub fn key_of(number: &str) -> String {
    let key = number::key(number);
    if key.is_empty() {
        number.trim().to_lowercase()
    } else {
        key
    }
}

/// The conversations, the most recent first.
#[derive(Debug, Default)]
pub struct Store {
    conversations: Vec<Conversation>,
    next: u64,
}

impl Store {
    pub fn conversations(&self) -> &[Conversation] {
        &self.conversations
    }

    pub fn conversation(&self, key: &str) -> Option<&Conversation> {
        self.conversations.iter().find(|c| c.key == key)
    }

    /// The conversation of `name_or_number` (an ANCS notification's title), if one has that
    /// name or number.
    pub fn find(&self, name_or_number: &str) -> Option<&Conversation> {
        let wanted = name_or_number.trim();
        if wanted.is_empty() {
            return None;
        }
        self.conversations
            .iter()
            .find(|c| c.name == wanted || number::same(&c.number, wanted) || c.number == wanted)
    }

    /// Files `text` from or to `number`, the conversation moved to the top: its message's id.
    fn file(
        &mut self,
        number: &str,
        name: &str,
        text: &str,
        time: i64,
        status: Status,
    ) -> (String, u64) {
        let number = text::one_line(&text::clean_str(number, 64));
        let key = key_of(&number);
        let index = match self.conversations.iter().position(|c| c.key == key) {
            Some(index) => index,
            None => {
                if self.conversations.len() >= CONVERSATIONS {
                    self.conversations.pop();
                }
                self.conversations.push(Conversation {
                    key: key.clone(),
                    number: number.clone(),
                    name: String::new(),
                    messages: VecDeque::new(),
                    unread: 0,
                });
                self.conversations.len() - 1
            }
        };
        let mut conversation = self.conversations.remove(index);
        if !name.is_empty() {
            conversation.name = text::one_line(&text::clean_str(name, 128));
        }
        self.next += 1;
        let outgoing = status != Status::Received;
        conversation.messages.push_back(Message {
            id: self.next,
            time,
            outgoing,
            text: text::clean_str(text, crate::bmessage::TEXT_MAX),
            status,
        });
        if !outgoing {
            conversation.unread = conversation.unread.saturating_add(1);
        }
        while conversation.messages.len() > PER_CONVERSATION {
            conversation.messages.pop_front();
        }
        self.conversations.insert(0, conversation);
        self.bound();
        (key, self.next)
    }

    /// The oldest messages dropped beyond `TOTAL`, from the least recent conversations.
    fn bound(&mut self) {
        let mut total: usize = self.conversations.iter().map(|c| c.messages.len()).sum();
        while total > TOTAL {
            let Some(last) = self.conversations.last_mut() else {
                break;
            };
            last.messages.pop_front();
            total -= 1;
            if last.messages.is_empty() {
                self.conversations.pop();
            }
        }
    }

    /// A message received from `number` (named `name` by the phone, maybe empty).
    pub fn received(&mut self, number: &str, name: &str, text: &str, time: i64) -> (String, u64) {
        self.file(number, name, text, time, Status::Received)
    }

    /// A message the phone says it sent (typed on the phone): shown as sent.
    pub fn sent_by_phone(&mut self, number: &str, text: &str, time: i64) -> (String, u64) {
        self.file(number, "", text, time, Status::Sent)
    }

    /// A reply leaving from here.
    pub fn sending(&mut self, number: &str, text: &str, time: i64) -> (String, u64) {
        self.file(number, "", text, time, Status::Sending)
    }

    /// The message `id` is now `status`.
    pub fn set_status(&mut self, id: u64, status: Status) {
        for conversation in &mut self.conversations {
            if let Some(message) = conversation.messages.iter_mut().find(|m| m.id == id) {
                message.status = status;
                return;
            }
        }
    }

    /// The message `id` and its conversation's number.
    pub fn message(&self, id: u64) -> Option<(&Conversation, &Message)> {
        self.conversations
            .iter()
            .find_map(|c| c.messages.iter().find(|m| m.id == id).map(|m| (c, m)))
    }

    pub fn mark_read(&mut self, key: &str) {
        if let Some(c) = self.conversations.iter_mut().find(|c| c.key == key) {
            c.unread = 0;
        }
    }

    /// The names of the conversations from `name_of` (the contacts), where it has one.
    pub fn name_with(&mut self, name_of: impl Fn(&str) -> Option<String>) {
        for conversation in &mut self.conversations {
            if let Some(name) = name_of(&conversation.number) {
                conversation.name = name;
            }
        }
    }

    pub fn clear(&mut self) {
        self.conversations.clear();
    }
}
