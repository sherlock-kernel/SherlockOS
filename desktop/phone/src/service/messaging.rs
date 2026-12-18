//! Messages through MAP (lot PL-04, ADR 0078): a MAP session with the phone while it is
//! connected, each new message fetched, filed and shown, each reply pushed and followed.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::PoisonError;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use zbus::zvariant::OwnedValue;

use super::{Input, RETRY, Service};
use crate::bmessage::{self, Message};
use crate::bus::Part;
use crate::desktop::{self, Spec};
use crate::messages::Status;
use crate::obex;

/// The application of Messages on the iPhone, whose ANCS notifications get « Répondre ».
pub const SMS_APP: &str = "com.apple.MobileSMS";
/// The button that opens a conversation.
pub const REPLY: &str = "reply";
/// The buttons of a message's notification: with the desktop's reply field (lot AN-04b), a
/// click on the notification opens its conversation and « Répondre » answers in place;
/// without, « Répondre » opens the conversation.
pub fn reply_actions(inline: bool) -> Vec<(String, String)> {
    let label = sherlock_ui::phone::REPLY.get().to_owned();
    if inline {
        vec![
            ("default".to_owned(), String::new()),
            (desktop::INLINE_REPLY.to_owned(), label),
        ]
    } else {
        vec![(REPLY.to_owned(), label)]
    }
}

/// The program of « Téléphone », beside the session's (lot PL-07).
pub const APP_PROGRAM: &str = "sherlockos-phone-app";

/// A transfer of obexd under way.
#[derive(Debug, Clone)]
enum Transfer {
    /// A message fetched into a file; whether it is in the sent folder.
    Get { file: PathBuf, sent: bool },
    /// A reply pushed from a file, the store's message.
    Push { file: PathBuf, id: u64 },
}

/// What a desktop notification opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Opens {
    /// A conversation, by its key.
    Conversation(String),
    /// The conversation named or numbered so (an ANCS notification's title), else the list.
    Titled(String),
}

/// The MAP side of the service.
#[derive(Debug, Default)]
pub struct Messaging {
    /// The MAP session, and the address it is with.
    session: Option<(String, String)>,
    creating: bool,
    failed: Option<Instant>,
    transfers: HashMap<String, Transfer>,
    /// The desktop notifications that open a conversation.
    pub notes: HashMap<u32, Opens>,
}

impl Messaging {
    pub fn up(&self) -> bool {
        self.session.is_some()
    }

    pub fn due(&mut self, now: Instant) -> bool {
        let due = self
            .failed
            .is_some_and(|at| now.duration_since(at) >= RETRY);
        if due {
            self.failed = None;
        }
        due
    }
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn property<T: TryFrom<OwnedValue>>(
    properties: &HashMap<String, OwnedValue>,
    name: &str,
) -> Option<T> {
    properties
        .get(name)
        .and_then(|v| v.try_clone().ok())
        .and_then(|v| T::try_from(v).ok())
}

/// Starts `program` with `args`, found beside the session's programs or in the `PATH`; its end
/// is waited for on a thread of its own.
pub fn open(program: &str, args: &[&str]) {
    let path = std::env::var_os("SHERLOCKOS_BIN")
        .map(|dir| std::path::Path::new(&dir).join(program))
        .filter(|path| path.is_file())
        .unwrap_or_else(|| program.into());
    match std::process::Command::new(&path).args(args).spawn() {
        Ok(mut child) => {
            let _ = std::thread::Builder::new()
                .name("phone-open".into())
                .spawn(move || child.wait());
        }
        Err(error) => tracing::warn!(%error, program, "not started"),
    }
}

impl Service {
    /// The part's state for `Phone1`.
    pub(super) fn messages_part(&self) -> Part {
        if !self.config.messages {
            Part::Off
        } else if self.paths.folder.is_none() || self.view.adapter.is_none() {
            Part::Unavailable
        } else if self.messaging.up() {
            Part::On
        } else {
            Part::Waiting
        }
    }

    /// The MAP session made to match: opened while the phone is connected and messages are on,
    /// closed otherwise.
    pub(super) async fn reconcile_messages(&mut self) {
        let wanted = self
            .view
            .phone
            .as_ref()
            .filter(|p| {
                p.connected && p.paired && self.config.messages && self.paths.folder.is_some()
            })
            .map(|p| p.address.clone());
        let current = self
            .messaging
            .session
            .as_ref()
            .map(|(_, address)| address.clone());
        if wanted == current {
            return;
        }
        if let Some((path, _)) = self.messaging.session.take() {
            tracing::info!("MAP's session closed");
            obex::remove_session(&self.session, &path).await;
            for (_, transfer) in self.messaging.transfers.drain() {
                let (Transfer::Get { file, .. } | Transfer::Push { file, .. }) = transfer;
                let _ = std::fs::remove_file(file);
            }
        }
        let Some(address) = wanted else {
            return;
        };
        if self.messaging.creating || self.messaging.failed.is_some() {
            return;
        }
        self.messaging.creating = true;
        // On the connection's executor, not a thread of its own: the phone may take its time to
        // answer, the loop goes on meanwhile.
        let session = self.session.clone();
        let inputs = self.inputs.clone();
        self.session
            .executor()
            .spawn(
                async move {
                    let created = async {
                        let path = obex::create_session(&session, &address, "map").await?;
                        obex::set_folder(&session, &path, "telecom/msg").await?;
                        Ok::<_, zbus::Error>(path)
                    }
                    .await;
                    let _ = inputs.unbounded_send(Input::MapSession(
                        address,
                        created.map_err(|e| e.to_string()),
                    ));
                },
                "phone-map",
            )
            .detach();
    }

    pub(super) async fn map_session(&mut self, address: String, created: Result<String, String>) {
        self.messaging.creating = false;
        match created {
            Ok(path) => {
                tracing::info!(path, "MAP's session open: the phone's messages come");
                self.messaging.session = Some((path, address));
            }
            Err(error) => {
                tracing::warn!(%error, "MAP's session not opened");
                self.messaging.failed = Some(Instant::now());
            }
        }
        self.dirty = true;
        self.publish().await;
    }

    /// A signal of obexd: a new message, or a transfer that ended.
    pub(super) async fn obex(&mut self, message: zbus::Message) {
        let header = message.header();
        let member = header.member().map(|m| m.to_string()).unwrap_or_default();
        let path = header.path().map(|p| p.to_string()).unwrap_or_default();
        type Interfaces = HashMap<String, HashMap<String, OwnedValue>>;
        type Changed = (String, HashMap<String, OwnedValue>, Vec<String>);
        match member.as_str() {
            "InterfacesAdded" => {
                let Ok((object, interfaces)) = message
                    .body()
                    .deserialize::<(zbus::zvariant::OwnedObjectPath, Interfaces)>()
                else {
                    return;
                };
                if let Some(properties) = interfaces.get(obex::MESSAGE) {
                    self.new_message(object.as_str(), properties).await;
                }
            }
            "PropertiesChanged" => {
                let Ok((interface, changed, _)) = message.body().deserialize::<Changed>() else {
                    return;
                };
                if interface != obex::TRANSFER {
                    return;
                }
                if let Some(status) = property::<String>(&changed, "Status")
                    && !self.contacts_transfer(&path, &status).await
                {
                    self.transfer(&path, &status).await;
                }
            }
            _ => {}
        }
    }

    async fn new_message(&mut self, object: &str, properties: &HashMap<String, OwnedValue>) {
        let Some((session, _)) = &self.messaging.session else {
            return;
        };
        if !object.starts_with(&format!("{session}/")) {
            return;
        }
        let folder = property::<String>(properties, "Folder")
            .unwrap_or_default()
            .to_lowercase();
        let sent = folder.contains("sent");
        if !folder.contains("inbox") && !sent {
            return;
        }
        let Some(dir) = &self.paths.folder else {
            return;
        };
        let file = dir.name("message", "bmsg");
        match obex::get(&self.session, object, &file).await {
            Ok((transfer, status)) => {
                self.messaging
                    .transfers
                    .insert(transfer.clone(), Transfer::Get { file, sent });
                if status == "complete" || status == "error" {
                    self.transfer(&transfer, &status).await;
                }
            }
            Err(error) => {
                let _ = std::fs::remove_file(&file);
                tracing::warn!(%error, "a message of the phone not fetched");
            }
        }
    }

    async fn transfer(&mut self, path: &str, status: &str) {
        if status != "complete" && status != "error" {
            return;
        }
        let Some(transfer) = self.messaging.transfers.remove(path) else {
            return;
        };
        match transfer {
            Transfer::Get { file, sent } => {
                let read = if status == "complete" {
                    obex::take(&file, bmessage::MAX).map_err(|e| e.to_string())
                } else {
                    let _ = std::fs::remove_file(&file);
                    Err("the transfer failed".to_owned())
                };
                match read.and_then(|bytes| Message::parse(&bytes).map_err(|e| e.to_string())) {
                    Ok(message) => self.file_message(message, sent).await,
                    Err(error) => tracing::warn!(%error, "a message of the phone not read"),
                }
            }
            Transfer::Push { file, id } => {
                let _ = std::fs::remove_file(&file);
                let status = if status == "complete" {
                    Status::Sent
                } else {
                    Status::Failed
                };
                self.store().set_status(id, status);
                self.changed().await;
            }
        }
    }

    fn store(&self) -> std::sync::MutexGuard<'_, crate::messages::Store> {
        self.store.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn file_message(&mut self, message: Message, sent: bool) {
        if message.text.is_empty() {
            return;
        }
        let time = now();
        if sent {
            let to = message.to.first().cloned().unwrap_or_default();
            self.store().sent_by_phone(&to, &message.text, time);
            self.changed().await;
            return;
        }
        let from = if message.from.is_empty() {
            sherlock_ui::phone::UNKNOWN.get().to_owned()
        } else {
            message.from.clone()
        };
        let name = self
            .contact_name(&from)
            .unwrap_or_else(|| message.name.clone());
        let (key, _) = self.store().received(&from, &name, &message.text, time);
        self.changed().await;
        // With ANCS up, the iPhone's own notification of Messages shows it, with « Répondre »:
        // nothing comes twice.
        if self.link.as_ref().is_some_and(|l| l.subscribed) {
            return;
        }
        let title = if name.is_empty() { from.clone() } else { name };
        let spec = Spec {
            replaces: 0,
            app_name: sherlock_ui::phone::MESSAGES.get().to_owned(),
            summary: title,
            body: crate::text::escape_markup(&message.text),
            actions: reply_actions(desktop::inline_reply(&self.session).await),
            urgency: 1,
            quiet: false,
            resident: false,
        };
        match desktop::notify(&self.session, &spec).await {
            Ok(id) => {
                self.messaging.notes.insert(id, Opens::Conversation(key));
            }
            Err(error) => tracing::warn!(%error, "a message's notification not shown"),
        }
    }

    /// The contact's name of `number`, once contacts are read (lot PL-05).
    pub(super) fn contact_name(&self, number: &str) -> Option<String> {
        self.book.name(number).map(str::to_owned)
    }

    /// A reply of `text` to `number` (or the message `retry` sent again).
    pub(super) async fn send(&mut self, number: &str, text: &str, retry: Option<u64>) {
        let id = match retry {
            Some(id) => {
                self.store().set_status(id, Status::Sending);
                id
            }
            None => self.store().sending(number, text, now()).1,
        };
        self.changed().await;
        let pushed = self.push(number, text).await;
        match pushed {
            Ok((transfer, file, status)) => {
                self.messaging
                    .transfers
                    .insert(transfer.clone(), Transfer::Push { file, id });
                if status == "complete" || status == "error" {
                    self.transfer(&transfer, &status).await;
                }
            }
            Err(error) => {
                tracing::warn!(%error, "a reply not sent");
                self.store().set_status(id, Status::Failed);
                self.changed().await;
            }
        }
    }

    async fn push(&self, number: &str, text: &str) -> Result<(String, PathBuf, String), String> {
        let (map, _) = self.messaging.session.as_ref().ok_or("no MAP session")?;
        let dir = self.paths.folder.as_ref().ok_or("no runtime folder")?;
        let written = bmessage::reply(number, text).map_err(|e| e.to_string())?;
        let file = dir
            .write("reply", "bmsg", written.as_bytes())
            .map_err(|e| e.to_string())?;
        match obex::push(&self.session, map, &file, "outbox").await {
            Ok((transfer, status)) => Ok((transfer, file, status)),
            Err(error) => {
                let _ = std::fs::remove_file(&file);
                Err(error.to_string())
            }
        }
    }

    /// The message `id` sent again.
    pub(super) async fn retry(&mut self, id: u64) {
        let again = self
            .store()
            .message(id)
            .filter(|(_, m)| m.status == Status::Failed)
            .map(|(c, m)| (c.number.clone(), m.text.clone()));
        if let Some((number, text)) = again {
            self.send(&number, &text, Some(id)).await;
        }
    }

    /// The text typed in the reply field of a message's notification (lot AN-04b), sent to its
    /// conversation's number; when the number is not known (an ANCS notification of someone
    /// not yet in the conversations), « Téléphone » opens on the list instead.
    pub(super) async fn replied(&mut self, id: u32, text: &str) {
        let Some(opens) = self.messaging.notes.remove(&id) else {
            return;
        };
        let number = match &opens {
            Opens::Conversation(key) => self.store().conversation(key).map(|c| c.number.clone()),
            Opens::Titled(title) => self.store().find(title).map(|c| c.number.clone()),
        };
        match number.filter(|n| !n.is_empty()) {
            Some(number) => self.send(&number, text, None).await,
            None => open(APP_PROGRAM, &["--messages"]),
        }
    }

    /// A button of a notification that opens « Téléphone »: whether it was one.
    pub(super) fn opened(&mut self, id: u32, key: &str) -> bool {
        let Some(opens) = self.messaging.notes.get(&id).cloned() else {
            return false;
        };
        if key != REPLY && key != "default" {
            return false;
        }
        let key = match opens {
            Opens::Conversation(key) => Some(key),
            Opens::Titled(title) => self.store().find(&title).map(|c| c.key.clone()),
        };
        match key {
            Some(key) => open(APP_PROGRAM, &["--conversation", &key]),
            None => open(APP_PROGRAM, &["--messages"]),
        }
        true
    }
}
