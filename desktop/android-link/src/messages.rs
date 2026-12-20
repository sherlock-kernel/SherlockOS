//! The phone's SMS and MMS in « Téléphone » (ADR 0079, lot AN-08): KDE Connect's `sms` and
//! `contacts` plugins, kept in memory per phone and given to the application through
//! `org.sherlockos.Android1.Phone` (`telephone`).
//!
//! The packets, as KDE Connect's sources define them (kdeconnect-kde `plugins/sms/smsplugin.h`
//! and `plugins/contacts/contactsplugin.h`, kdeconnect-android `plugins/sms/SMSPlugin.kt`,
//! `helpers/SMSHelper.kt` and `plugins/contacts/ContactsPlugin.kt`, read on 18 December 2026):
//!
//! | Packet | Way | Body |
//! | --- | --- | --- |
//! | `kdeconnect.sms.request_conversations` | to the phone | none: the last message of each conversation, one `sms.messages` each |
//! | `kdeconnect.sms.request_conversation` | to the phone | `threadID`, `numberToRequest`: the latest messages of one |
//! | `kdeconnect.sms.messages` | from the phone | `version` 2, `messages`: `addresses` (`[{address}]`, the user left out), `body`, `date` (ms), `type` (Android's `MESSAGE_TYPE_*`), `read`, `thread_id`, `_id`, `event`, `sub_id`, `attachments` (`part_id`, `mime_type`, `encoded_thumbnail`, `unique_identifier`). Once asked, the phone sends each new message by itself |
//! | `kdeconnect.sms.request` | to the phone | `version` 2, `addresses`, `messageBody`: a message sent. No answer: the message comes back as `sms.messages` once in the phone's database |
//! | `kdeconnect.sms.request_attachment` | to the phone | `part_id`, `unique_identifier`; answered by `kdeconnect.sms.attachment_file` (`filename` and its payload), which `files` receives |
//! | `kdeconnect.contacts.request_all_uids_timestamps` | to the phone | none; answered by `response_uids_timestamps`: `uids` |
//! | `kdeconnect.contacts.request_vcards_by_uid` | to the phone | `uids`; answered by `response_vcards`: `uids`, and each uid's vCard |
//!
//! At each link the phone is asked for its conversations and its contacts; a conversation's
//! history is asked the first time « Téléphone » opens it on that link.
//!
//! Untrusted input: the phone's numbers are not trusted as numbers (a text sender's name is an
//! address too), every text cleaned and bounded; 500 conversations, 200 messages each, 16
//! addresses and 8 attachments a message, a thumbnail of 64 KiB, 5 000 contacts.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use base64::Engine;
use kdeconnect::{Own, Packet};
use phone::number::{self, Book};
use phone::vcard::{self, Contact};
use serde_json::{Value, json};
use sherlock_ui::android as texts;
use zbus::Connection;

use crate::notifications::clean;
use crate::service::{Event, Peer, Plugin};
use crate::telephone::{self, Handset, Part, PhoneObject, Shared};

pub const MESSAGES: &str = "kdeconnect.sms.messages";
pub const REQUEST: &str = "kdeconnect.sms.request";
pub const REQUEST_CONVERSATIONS: &str = "kdeconnect.sms.request_conversations";
pub const REQUEST_CONVERSATION: &str = "kdeconnect.sms.request_conversation";
pub const REQUEST_ATTACHMENT: &str = "kdeconnect.sms.request_attachment";
pub const ATTACHMENT_FILE: &str = "kdeconnect.sms.attachment_file";
pub const CONTACTS_REQUEST_ALL: &str = "kdeconnect.contacts.request_all_uids_timestamps";
pub const CONTACTS_REQUEST_VCARDS: &str = "kdeconnect.contacts.request_vcards_by_uid";
pub const CONTACTS_UIDS: &str = "kdeconnect.contacts.response_uids_timestamps";
pub const CONTACTS_VCARDS: &str = "kdeconnect.contacts.response_vcards";

/// The version of `sms.request` sent, and of `sms.messages` read.
pub const VERSION: i64 = 2;

/// The bounds of what is kept.
pub const MAX_CONVERSATIONS: usize = 500;
pub const MAX_PER_CONVERSATION: usize = 200;
const MAX_PER_PACKET: usize = 1000;
const MAX_ADDRESSES: usize = 16;
const MAX_ADDRESS: usize = 64;
const MAX_ATTACHMENTS: usize = 8;
const MAX_TEXT: usize = 8 * 1024;
const MAX_MIME: usize = 64;
const MAX_NAME: usize = 255;
pub const MAX_THUMBNAIL: usize = 64 * 1024;
/// The longest message sent, as the iPhone's (`bmessage::reply`).
pub const MAX_REPLY: usize = 4096;
/// The contacts read, at most, as the iPhone's book.
pub const MAX_CONTACTS: usize = vcard::CONTACTS_MAX;

/// The prefix of a conversation's key: the iPhone's keys are numbers, these never are.
pub const KEY_PREFIX: &str = "android:";

/// Where a message is, as `org.sherlockos.Phone1` says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Received,
    Sending,
    Sent,
    Failed,
}

impl Status {
    pub fn key(self) -> &'static str {
        match self {
            Status::Received => "received",
            Status::Sending => "sending",
            Status::Sent => "sent",
            Status::Failed => "failed",
        }
    }

    /// Android's `Telephony.TextBasedSmsColumns.MESSAGE_TYPE_*`: 1 inbox, 2 sent, 3 draft,
    /// 4 outbox, 5 failed, 6 queued. A draft is not a message.
    pub fn from_type(kind: i64) -> Option<Status> {
        match kind {
            1 => Some(Status::Received),
            2 => Some(Status::Sent),
            4 | 6 => Some(Status::Sending),
            5 => Some(Status::Failed),
            _ => None,
        }
    }
}

/// An MMS's file: its part, its type, the phone's small picture of it, its name on the phone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    pub part: i64,
    pub mime: String,
    /// A PNG or a JPEG, else empty.
    pub thumbnail: Vec<u8>,
    pub name: String,
}

/// A message as the phone sends it, cleaned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sms {
    /// The phone's `_id` and `thread_id`.
    pub uid: i64,
    pub thread: i64,
    /// Milliseconds since 1970.
    pub time: i64,
    pub status: Status,
    pub read: bool,
    pub text: String,
    pub addresses: Vec<String>,
    pub attachments: Vec<Attachment>,
}

/// A number, as a JSON number or a string of one (`date` is a string in the documentation and
/// a number in Android's code).
fn integer(value: Option<&Value>) -> Option<i64> {
    let value = value?;
    value
        .as_i64()
        .or_else(|| value.as_str()?.trim().parse().ok())
}

/// `read`: a boolean in the documentation, Android's column an integer.
fn flag(value: Option<&Value>) -> bool {
    match value {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_i64().is_some_and(|n| n != 0),
        Some(Value::String(s)) => matches!(s.trim(), "1" | "true"),
        _ => false,
    }
}

fn text_of(value: Option<&Value>, max: usize) -> String {
    let text = value.and_then(Value::as_str).unwrap_or_default();
    clean(kdeconnect::packet::cut(text, max * 2), max)
}

impl Attachment {
    fn parse(value: &Value) -> Option<Attachment> {
        let object = value.as_object()?;
        let part = integer(object.get("part_id"))?;
        let mime = text_of(object.get("mime_type"), MAX_MIME).to_ascii_lowercase();
        let name = crate::files::file_name(&text_of(object.get("unique_identifier"), MAX_NAME));
        let thumbnail = object
            .get("encoded_thumbnail")
            .and_then(Value::as_str)
            .map(thumbnail)
            .unwrap_or_default();
        Some(Attachment {
            part,
            mime,
            thumbnail,
            name,
        })
    }
}

/// The phone's thumbnail (Base64 with line breaks, as Android's `Base64.DEFAULT` writes it),
/// kept when it is a PNG or a JPEG of at most 64 KiB.
pub fn thumbnail(encoded: &str) -> Vec<u8> {
    if encoded.len() > MAX_THUMBNAIL * 2 {
        return Vec::new();
    }
    let compact: String = encoded.chars().filter(|c| !c.is_whitespace()).collect();
    let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(compact) else {
        return Vec::new();
    };
    let picture = bytes.starts_with(b"\x89PNG\r\n\x1a\n") || bytes.starts_with(&[0xff, 0xd8]);
    if picture && bytes.len() <= MAX_THUMBNAIL {
        bytes
    } else {
        Vec::new()
    }
}

impl Sms {
    /// One message of `sms.messages`, or `None` when it is not one to show (a draft, no
    /// address, no thread).
    pub fn parse(value: &Value) -> Option<Sms> {
        let object = value.as_object()?;
        let status = Status::from_type(integer(object.get("type"))?)?;
        let addresses: Vec<String> = object
            .get("addresses")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .filter_map(|a| a.get("address"))
            .map(|a| text_of(Some(a), MAX_ADDRESS).replace('\n', " "))
            .filter(|a| !a.is_empty())
            .take(MAX_ADDRESSES)
            .collect();
        if addresses.is_empty() {
            return None;
        }
        let attachments = object
            .get("attachments")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .take(MAX_ATTACHMENTS)
            .filter_map(Attachment::parse)
            .collect();
        Some(Sms {
            uid: integer(object.get("_id"))?,
            thread: integer(object.get("thread_id"))?,
            time: integer(object.get("date"))?,
            status,
            read: flag(object.get("read")),
            text: text_of(object.get("body"), MAX_TEXT),
            addresses,
            attachments,
        })
    }

    /// The messages of an `sms.messages` packet; a version other than 2 (or none, version 1)
    /// is another format and is not read.
    pub fn all(packet: &Packet) -> Vec<Sms> {
        let body = packet.body();
        if body.i64("version") != Some(VERSION) {
            return Vec::new();
        }
        body.array("messages")
            .iter()
            .take(MAX_PER_PACKET)
            .filter_map(Sms::parse)
            .collect()
    }
}

/// What an address is compared by: a number's last nine digits, else the text (a sender's
/// name, `Free`).
fn address_key(address: &str) -> String {
    let key = number::key(address);
    if key.is_empty() {
        address.trim().to_lowercase()
    } else {
        key
    }
}

/// A conversation's key: its addresses' keys in order, so that a reply to a new number and the
/// phone's conversation with it meet.
pub fn conversation_key(addresses: &[String]) -> String {
    let mut keys: Vec<String> = addresses.iter().map(|a| address_key(a)).collect();
    keys.retain(|k| !k.is_empty());
    keys.sort();
    keys.dedup();
    format!("{KEY_PREFIX}{}", keys.join(","))
}

#[derive(Debug, Clone)]
struct Message {
    id: u64,
    /// The phone's `_id`, once the phone has it.
    uid: Option<i64>,
    /// Milliseconds since 1970.
    time: i64,
    outgoing: bool,
    text: String,
    status: Status,
    read: bool,
    attachments: Vec<Attachment>,
    /// When a reply of ours was sent, until the phone files it.
    sent_at: Option<Instant>,
}

#[derive(Debug)]
struct Thread {
    key: String,
    /// The phone's `thread_id`, once known.
    phone_id: Option<i64>,
    addresses: Vec<String>,
    /// The oldest first.
    messages: Vec<Message>,
    /// Read up to this time on the computer.
    read_until: i64,
    /// Its history asked on this link.
    asked: bool,
}

impl Thread {
    fn last_time(&self) -> i64 {
        self.messages.last().map_or(i64::MIN, |m| m.time)
    }

    fn unread(&self) -> u32 {
        let count = self
            .messages
            .iter()
            .filter(|m| !m.outgoing && !m.read && m.time > self.read_until)
            .count();
        u32::try_from(count).unwrap_or(u32::MAX)
    }
}

/// One phone's conversations and contacts, in memory.
#[derive(Debug, Default)]
pub struct Store {
    threads: Vec<Thread>,
    contacts: Vec<Contact>,
    book: Book,
    next_id: u64,
}

/// Milliseconds since 1970, now.
fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

/// What a message without text shows: its first attachment's kind.
fn attachment_label(attachments: &[Attachment]) -> String {
    let Some(first) = attachments.first() else {
        return String::new();
    };
    let label = if first.mime.starts_with("image/") {
        texts::SMS_PHOTO
    } else if first.mime.starts_with("video/") {
        texts::SMS_VIDEO
    } else if first.mime.starts_with("audio/") {
        texts::SMS_AUDIO
    } else {
        texts::SMS_ATTACHMENT
    };
    label.get().to_owned()
}

impl Store {
    fn id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    fn thread_index(&mut self, key: &str, phone_id: Option<i64>, addresses: &[String]) -> usize {
        let found = phone_id
            .and_then(|id| self.threads.iter().position(|t| t.phone_id == Some(id)))
            .or_else(|| self.threads.iter().position(|t| t.key == key));
        if let Some(index) = found {
            return index;
        }
        if self.threads.len() >= MAX_CONVERSATIONS
            && let Some(oldest) = self
                .threads
                .iter()
                .enumerate()
                .min_by_key(|(_, t)| t.last_time())
                .map(|(i, _)| i)
        {
            self.threads.remove(oldest);
        }
        self.threads.push(Thread {
            key: key.to_owned(),
            phone_id,
            addresses: addresses.to_vec(),
            messages: Vec::new(),
            read_until: i64::MIN,
            asked: false,
        });
        self.threads.len() - 1
    }

    /// A message of the phone filed: a new one, the same one again, or a reply of ours the
    /// phone has filed.
    pub fn file(&mut self, sms: Sms) {
        let key = conversation_key(&sms.addresses);
        if key == KEY_PREFIX {
            return;
        }
        let index = self.thread_index(&key, Some(sms.thread), &sms.addresses);
        let id = self.id();
        let thread = &mut self.threads[index];
        thread.phone_id = Some(sms.thread);
        thread.addresses.clone_from(&sms.addresses);
        let outgoing = sms.status != Status::Received;
        let known = thread
            .messages
            .iter()
            .position(|m| m.uid == Some(sms.uid) && m.time == sms.time)
            .or_else(|| {
                // A reply of ours, sent from here, now in the phone's database.
                thread.messages.iter().position(|m| {
                    m.uid.is_none() && m.outgoing && outgoing && m.text.trim() == sms.text.trim()
                })
            });
        let message = Message {
            id,
            uid: Some(sms.uid),
            time: sms.time,
            outgoing,
            text: sms.text,
            status: sms.status,
            read: sms.read,
            attachments: sms.attachments,
            sent_at: None,
        };
        match known {
            Some(at) => {
                let kept = thread.messages[at].id;
                thread.messages[at] = Message {
                    id: kept,
                    ..message
                };
            }
            None => thread.messages.push(message),
        }
        thread.messages.sort_by_key(|m| m.time);
        let extra = thread.messages.len().saturating_sub(MAX_PER_CONVERSATION);
        thread.messages.drain(..extra);
    }

    /// The conversations, the most recent first.
    pub fn conversations(&self) -> Vec<telephone::ConversationLine> {
        let mut threads: Vec<&Thread> = self
            .threads
            .iter()
            .filter(|t| !t.messages.is_empty())
            .collect();
        threads.sort_by_key(|t| std::cmp::Reverse(t.last_time()));
        threads
            .into_iter()
            .filter_map(|t| {
                let last = t.messages.last()?;
                let text = if last.text.is_empty() {
                    attachment_label(&last.attachments)
                } else {
                    last.text.clone()
                };
                Some((
                    t.key.clone(),
                    t.addresses.join(", "),
                    self.title(&t.addresses),
                    last.time.div_euclid(1000),
                    text,
                    last.outgoing,
                    t.unread(),
                ))
            })
            .collect()
    }

    /// The contacts' names of `addresses`, else the addresses.
    pub fn title(&self, addresses: &[String]) -> String {
        addresses
            .iter()
            .map(|a| self.book.name(a).unwrap_or(a))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// The messages of `key`, the oldest first.
    pub fn messages_of(&self, key: &str) -> Vec<telephone::MessageLine> {
        let Some(thread) = self.threads.iter().find(|t| t.key == key) else {
            return Vec::new();
        };
        thread
            .messages
            .iter()
            .map(|m| {
                (
                    m.id,
                    m.time.div_euclid(1000),
                    m.outgoing,
                    m.text.clone(),
                    m.status.key().to_owned(),
                    m.attachments
                        .iter()
                        .map(|a| (a.part, a.mime.clone(), a.thumbnail.clone()))
                        .collect(),
                )
            })
            .collect()
    }

    /// The history of `key`, asked once a link: the packet, when it is to be sent.
    pub fn ask_history(&mut self, key: &str) -> Option<Packet> {
        let thread = self.threads.iter_mut().find(|t| t.key == key)?;
        let id = thread.phone_id?;
        if thread.asked {
            return None;
        }
        thread.asked = true;
        Some(Packet::with(
            REQUEST_CONVERSATION,
            json!({"threadID": id, "numberToRequest": MAX_PER_CONVERSATION}),
        ))
    }

    /// The link ended: the histories are asked again at the next.
    pub fn unlinked(&mut self) {
        for thread in &mut self.threads {
            thread.asked = false;
        }
    }

    /// A message to `to` (a number, or a group's numbers separated by `,`): filed « sending »,
    /// and the packet that sends it. `None` when an address cannot be written to or there is
    /// no text.
    pub fn send(&mut self, to: &str, text: &str, now: Instant) -> Option<Packet> {
        let addresses: Vec<String> = to
            .split(',')
            .map(str::trim)
            .filter(|a| !a.is_empty())
            .map(|a| number::dialable(a).filter(|n| !n.is_empty()))
            .collect::<Option<Vec<_>>>()?;
        if addresses.is_empty() || addresses.len() > MAX_ADDRESSES {
            return None;
        }
        let text = text.trim();
        if text.is_empty() || text.len() > MAX_REPLY {
            return None;
        }
        let key = conversation_key(&addresses);
        let index = self.thread_index(&key, None, &addresses);
        let id = self.id();
        let thread = &mut self.threads[index];
        let addresses = thread.addresses.clone();
        thread.messages.push(Message {
            id,
            uid: None,
            time: now_ms(),
            outgoing: true,
            text: text.to_owned(),
            status: Status::Sending,
            read: true,
            attachments: Vec::new(),
            sent_at: Some(now),
        });
        thread.read_until = thread.last_time();
        let extra = thread.messages.len().saturating_sub(MAX_PER_CONVERSATION);
        thread.messages.drain(..extra);
        Some(request(&addresses, text))
    }

    /// A failed message sent again: the packet.
    pub fn retry(&mut self, id: u64, now: Instant) -> Option<Packet> {
        let thread = self
            .threads
            .iter_mut()
            .find(|t| t.messages.iter().any(|m| m.id == id))?;
        let addresses = thread.addresses.clone();
        let message = thread.messages.iter_mut().find(|m| m.id == id)?;
        if !message.outgoing || message.status != Status::Failed || message.text.is_empty() {
            return None;
        }
        message.status = Status::Sending;
        message.uid = None;
        message.time = now_ms();
        message.sent_at = Some(now);
        let text = message.text.clone();
        thread.messages.sort_by_key(|m| m.time);
        Some(request(&addresses, &text))
    }

    /// The replies the phone has not filed after `after`, said failed: whether one was.
    pub fn expire(&mut self, now: Instant, after: Duration) -> bool {
        let mut any = false;
        for message in self.threads.iter_mut().flat_map(|t| t.messages.iter_mut()) {
            if message.status == Status::Sending
                && message
                    .sent_at
                    .is_some_and(|at| now.saturating_duration_since(at) >= after)
            {
                message.status = Status::Failed;
                message.sent_at = None;
                any = true;
            }
        }
        any
    }

    /// `key` read on the computer: whether it had unread messages.
    pub fn mark_read(&mut self, key: &str) -> bool {
        let Some(thread) = self.threads.iter_mut().find(|t| t.key == key) else {
            return false;
        };
        let unread = thread.unread() > 0;
        thread.read_until = thread.last_time();
        unread
    }

    /// The packet that asks the phone for the attachment `part` of the message `id`.
    pub fn attachment_request(&self, id: u64, part: i64) -> Option<Packet> {
        let attachment = self
            .threads
            .iter()
            .flat_map(|t| t.messages.iter())
            .find(|m| m.id == id)?
            .attachments
            .iter()
            .find(|a| a.part == part)?;
        Some(Packet::with(
            REQUEST_ATTACHMENT,
            json!({"part_id": part, "unique_identifier": attachment.name}),
        ))
    }

    pub fn set_contacts(&mut self, contacts: Vec<Contact>) {
        self.book = Book::new(&contacts);
        self.contacts = contacts;
    }

    pub fn contacts(&self) -> &[Contact] {
        &self.contacts
    }

    pub fn name(&self, number: &str) -> Option<&str> {
        self.book.name(number)
    }
}

/// `sms.request` for `addresses`.
fn request(addresses: &[String], text: &str) -> Packet {
    let addresses: Vec<Value> = addresses.iter().map(|a| json!({"address": a})).collect();
    Packet::with(
        REQUEST,
        json!({"version": VERSION, "addresses": addresses, "messageBody": text}),
    )
}

/// The contacts whose name holds `query` (case ignored) or whose number holds its digits (two
/// at least), by name, at most 50, as the iPhone's are searched.
pub fn search(contacts: &[Contact], query: &str) -> Vec<(String, String)> {
    let query = query.trim().to_lowercase();
    let digits = number::digits(&query);
    let mut found: Vec<(String, String)> = contacts
        .iter()
        .flat_map(|c| c.numbers.iter().map(move |n| (c.name.clone(), n.clone())))
        .filter(|(name, number)| {
            query.is_empty()
                || name.to_lowercase().contains(&query)
                || (digits.len() >= 2 && number::digits(number).contains(&digits))
        })
        .collect();
    found.sort_by_key(|(name, _)| name.to_lowercase());
    found.truncate(50);
    found
}

/// A contact's id as the phone gives it (Android's `LOOKUP_KEY` or a number): printable ASCII
/// without spaces, 128 characters at most.
fn contact_uid(uid: &str) -> bool {
    !uid.is_empty() && uid.len() <= 128 && uid.bytes().all(|b| b.is_ascii_graphic())
}

/// The contacts of `response_vcards`: each uid's vCard, read as the iPhone's book.
pub fn contacts(packet: &Packet) -> Vec<Contact> {
    let body = packet.body();
    let mut all = String::new();
    for uid in body.strings("uids", MAX_CONTACTS) {
        if !contact_uid(uid) {
            continue;
        }
        if let Some(card) = body.string(uid) {
            all.push_str(card);
            all.push('\n');
        }
        if all.len() > vcard::MAX {
            break;
        }
    }
    vcard::parse(all.as_bytes()).unwrap_or_default()
}

/// The plugin.
pub struct Messages {
    shared: Shared,
    bus: Connection,
    /// `phone.conf`, whose `messages` switch is read at each packet (lot AN-05).
    settings: Option<PathBuf>,
}

impl Messages {
    /// The plugin on `bus`, sharing `shared` with the bus object it serves.
    pub fn new(bus: Connection, shared: Shared) -> Messages {
        Messages {
            shared,
            bus,
            settings: None,
        }
    }

    /// `phone.conf`'s `messages = false` drops the phone's messages.
    pub fn with_settings(mut self, settings: Option<PathBuf>) -> Messages {
        self.settings = settings;
        self
    }

    fn handset(&self, peer: &Peer, change: impl FnOnce(&mut Handset)) {
        let mut telephone = telephone::lock(&self.shared);
        if let Some(handset) = telephone.phones.get_mut(&peer.id) {
            change(handset);
            telephone.changed();
        }
    }
}

impl Plugin for Messages {
    fn incoming(&self) -> &'static [&'static str] {
        &[MESSAGES, CONTACTS_UIDS, CONTACTS_VCARDS]
    }

    fn outgoing(&self) -> &'static [&'static str] {
        &[
            REQUEST,
            REQUEST_CONVERSATIONS,
            REQUEST_CONVERSATION,
            REQUEST_ATTACHMENT,
            CONTACTS_REQUEST_ALL,
            CONTACTS_REQUEST_VCARDS,
        ]
    }

    fn start(&mut self, _own: Arc<Own>, events: Sender<Event>) {
        telephone::lock(&self.shared).events = Some(events);
        let object = PhoneObject {
            shared: self.shared.clone(),
        };
        if let Err(error) = zbus::block_on(self.bus.object_server().at(crate::bus::PATH, object)) {
            tracing::warn!(%error, "the phone's messages not served");
        }
    }

    fn linked(&mut self, peer: &Peer) {
        let mut telephone = telephone::lock(&self.shared);
        let handset = telephone.phones.entry(peer.id.clone()).or_default();
        handset.name.clone_from(&peer.name);
        handset.linked = true;
        handset.since = Some(Instant::now());
        telephone.send(&peer.id, Packet::with(REQUEST_CONVERSATIONS, json!({})));
        telephone.send(&peer.id, Packet::with(CONTACTS_REQUEST_ALL, json!({})));
        telephone.changed();
    }

    fn packet(&mut self, peer: &Peer, packet: Packet) {
        match packet.kind.as_str() {
            MESSAGES if !crate::switched_on(self.settings.as_deref(), |c| c.messages) => {
                tracing::debug!(device = %peer.id, "the phone's messages are switched off");
            }
            MESSAGES => {
                let all = Sms::all(&packet);
                self.handset(peer, |handset| {
                    handset.messages = Part::On;
                    for sms in all {
                        handset.store.file(sms);
                    }
                });
            }
            CONTACTS_UIDS => {
                let uids: Vec<&str> = packet
                    .body()
                    .strings("uids", MAX_CONTACTS)
                    .into_iter()
                    .filter(|uid| contact_uid(uid))
                    .collect();
                if uids.is_empty() {
                    self.handset(peer, |handset| {
                        handset.contacts = Part::On;
                        handset.store.set_contacts(Vec::new());
                    });
                } else {
                    let ask = Packet::with(CONTACTS_REQUEST_VCARDS, json!({"uids": uids}));
                    telephone::lock(&self.shared).send(&peer.id, ask);
                }
            }
            CONTACTS_VCARDS => {
                let read = contacts(&packet);
                self.handset(peer, |handset| {
                    handset.contacts = Part::On;
                    handset.store.set_contacts(read);
                });
            }
            _ => {}
        }
    }

    fn unlinked(&mut self, device_id: &str) {
        let mut telephone = telephone::lock(&self.shared);
        if let Some(handset) = telephone.phones.get_mut(device_id) {
            handset.linked = false;
            handset.store.unlinked();
            telephone.changed();
        }
    }

    fn unpaired(&mut self, device_id: &str) {
        let mut telephone = telephone::lock(&self.shared);
        if telephone.phones.remove(device_id).is_some() {
            telephone.changed();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A message as Android's `SMSHelper.Message.toJsonObject` writes it.
    fn android(uid: i64, thread: i64, date: i64, kind: i64, body: &str, address: &str) -> Value {
        json!({
            "addresses": [{"address": address}],
            "body": body,
            "date": date,
            "type": kind,
            "read": 0,
            "thread_id": thread,
            "_id": uid,
            "sub_id": 1,
            "event": 1,
        })
    }

    #[test]
    fn a_message_reads_as_android_and_the_documentation_write_it() {
        let sms = Sms::parse(&android(
            7,
            3,
            1_797_601_000_000,
            1,
            "Salut",
            "+33612345678",
        ))
        .unwrap();
        assert_eq!(sms.uid, 7);
        assert_eq!(sms.thread, 3);
        assert_eq!(sms.time, 1_797_601_000_000);
        assert_eq!(sms.status, Status::Received);
        assert!(!sms.read);
        assert_eq!(sms.addresses, vec!["+33612345678".to_owned()]);
        // The documentation's: `date` and `type` as strings, `read` a boolean.
        let documented = json!({
            "event": 1, "body": "Hello", "addresses": [{"address": "0612345678"}],
            "date": "1518846484880", "type": "2", "thread_id": 132, "read": true, "_id": 9,
        });
        let sms = Sms::parse(&documented).unwrap();
        assert_eq!(sms.time, 1_518_846_484_880);
        assert_eq!(sms.status, Status::Sent);
        assert!(sms.read);
        // A draft, a message without an address: not messages.
        assert!(Sms::parse(&android(1, 1, 1, 3, "brouillon", "+33612345678")).is_none());
        assert!(Sms::parse(&json!({"type": 1, "_id": 1, "thread_id": 1, "date": 1})).is_none());
    }

    #[test]
    fn the_phones_texts_are_cleaned_and_bounded() {
        let long = "a".repeat(20_000);
        let sms = Sms::parse(&android(
            1,
            1,
            1,
            1,
            &format!("\u{202e}x\u{7}{long}"),
            "+33 6\u{0}12",
        ))
        .unwrap();
        assert!(sms.text.starts_with('x'));
        assert!(sms.text.len() <= MAX_TEXT);
        assert_eq!(sms.addresses, vec!["+33 612".to_owned()]);
        let many: Vec<Value> = (0..40)
            .map(|i| json!({"address": format!("+3361234{i:04}")}))
            .collect();
        let mut group = android(1, 1, 1, 1, "groupe", "x");
        group["addresses"] = Value::Array(many);
        assert_eq!(Sms::parse(&group).unwrap().addresses.len(), MAX_ADDRESSES);
    }

    #[test]
    fn a_version_1_packet_is_not_read() {
        let messages = json!([android(1, 1, 1, 1, "x", "+33612345678")]);
        let v2 = Packet::with(MESSAGES, json!({"version": 2, "messages": messages}));
        let v1 = Packet::with(MESSAGES, json!({"messages": messages}));
        assert_eq!(Sms::all(&v2).len(), 1);
        assert!(Sms::all(&v1).is_empty());
    }

    #[test]
    fn a_thumbnail_is_kept_only_as_a_picture() {
        let png = b"\x89PNG\r\n\x1a\nrest";
        let encoded = base64::engine::general_purpose::STANDARD.encode(png);
        // Android's line breaks.
        let wrapped = format!("{}\n{}\n", &encoded[..8], &encoded[8..]);
        assert_eq!(thumbnail(&wrapped), png.to_vec());
        let script = base64::engine::general_purpose::STANDARD.encode(b"<script>");
        assert!(thumbnail(&script).is_empty());
        assert!(thumbnail("not base64 !").is_empty());
    }

    #[test]
    fn messages_are_filed_by_conversation_and_a_reply_meets_its_echo() {
        let mut store = Store::default();
        store.file(Sms::parse(&android(1, 3, 1_000, 1, "Tu passes ?", "06 12 34 56 78")).unwrap());
        store.set_contacts(vec![Contact {
            name: "Marie Curie".into(),
            numbers: vec!["+33 6 12 34 56 78".into()],
            ..Contact::default()
        }]);
        let all = store.conversations();
        assert_eq!(all.len(), 1);
        let key = all[0].0.clone();
        assert_eq!(key, "android:612345678");
        assert_eq!(all[0].2, "Marie Curie");
        assert_eq!(all[0].6, 1);
        // A reply to the number written another way: the same conversation.
        let now = Instant::now();
        let packet = store.send("+33612345678", "Oui", now).unwrap();
        assert_eq!(packet.kind, REQUEST);
        assert_eq!(
            packet.body["addresses"],
            json!([{"address": "06 12 34 56 78"}])
        );
        assert_eq!(packet.body["messageBody"], "Oui");
        assert_eq!(store.conversations().len(), 1);
        // Sending marks the conversation read.
        assert_eq!(store.conversations()[0].6, 0);
        let lines = store.messages_of(&key);
        assert_eq!(lines[1].4, "sending");
        // The phone files it: sent, the same line.
        let echo = Sms::parse(&android(2, 3, now_ms(), 2, "Oui", "0612345678")).unwrap();
        store.file(echo.clone());
        let lines = store.messages_of(&key);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1].4, "sent");
        // The same message again: not twice.
        store.file(echo);
        assert_eq!(store.messages_of(&key).len(), 2);
    }

    #[test]
    fn a_reply_the_phone_never_files_fails_and_is_sent_again() {
        let mut store = Store::default();
        let start = Instant::now();
        store.send("0612345678", "Allô", start).unwrap();
        assert!(!store.expire(start + Duration::from_secs(10), Duration::from_secs(120)));
        assert!(store.expire(start + Duration::from_secs(121), Duration::from_secs(120)));
        let key = conversation_key(&["0612345678".to_owned()]);
        let line = store.messages_of(&key)[0].clone();
        assert_eq!(line.4, "failed");
        let again = store
            .retry(line.0, start + Duration::from_secs(130))
            .unwrap();
        assert_eq!(again.body["messageBody"], "Allô");
        assert_eq!(store.messages_of(&key)[0].4, "sending");
        // A message that did not fail is not sent again.
        assert!(store.retry(line.0, start).is_none());
        // Neither an address that is not a number, nor nothing.
        assert!(store.send("Free", "x", start).is_none());
        assert!(store.send("0612345678", "  ", start).is_none());
        assert!(
            store
                .send("0612345678", &"x".repeat(MAX_REPLY + 1), start)
                .is_none()
        );
    }

    #[test]
    fn a_conversation_is_bounded_and_the_oldest_go() {
        let mut store = Store::default();
        for i in 0..(MAX_PER_CONVERSATION as i64 + 20) {
            store.file(Sms::parse(&android(i, 1, i, 1, "x", "0612345678")).unwrap());
        }
        let key = conversation_key(&["0612345678".to_owned()]);
        let lines = store.messages_of(&key);
        assert_eq!(lines.len(), MAX_PER_CONVERSATION);
        for i in 0..(MAX_CONVERSATIONS as i64 + 5) {
            let address = format!("07{i:08}");
            store.file(Sms::parse(&android(i, 10 + i, 1_000_000 + i, 1, "y", &address)).unwrap());
        }
        assert_eq!(store.conversations().len(), MAX_CONVERSATIONS);
    }

    #[test]
    fn the_history_is_asked_once_a_link() {
        let mut store = Store::default();
        store.file(Sms::parse(&android(1, 42, 1, 1, "x", "0612345678")).unwrap());
        let key = conversation_key(&["0612345678".to_owned()]);
        let asked = store.ask_history(&key).unwrap();
        assert_eq!(asked.kind, REQUEST_CONVERSATION);
        assert_eq!(asked.body["threadID"], 42);
        assert!(store.ask_history(&key).is_none());
        store.unlinked();
        assert!(store.ask_history(&key).is_some());
    }

    #[test]
    fn contacts_come_from_the_phones_vcards() {
        let packet = Packet::with(
            CONTACTS_VCARDS,
            json!({
                "uids": ["1", "3", "../x y"],
                "1": "BEGIN:VCARD\nVERSION:2.1\nFN:Marie Curie\nTEL;CELL:+33 6 12 34 56 78\nEMAIL;HOME:marie@example.org\nX-KDECONNECT-ID-DEV-abc:1\nREV:973486597\nEND:VCARD",
                "3": "BEGIN:VCARD\nVERSION:2.1\nFN:Paul\nEND:VCARD",
                "../x y": "BEGIN:VCARD\nFN:Intrus\nTEL:0600000000\nEND:VCARD",
            }),
        );
        let read = contacts(&packet);
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].name, "Marie Curie");
        assert_eq!(search(&read, "12 34")[0].0, "Marie Curie");
        assert!(search(&read, "paul").is_empty());
        // The whole list, as « Téléphone » shows it, with the addresses.
        assert_eq!(
            vcard::list(&read),
            [(
                "Marie Curie".to_owned(),
                vec!["+33 6 12 34 56 78".to_owned()],
                vec!["marie@example.org".to_owned()]
            )]
        );
    }
}
