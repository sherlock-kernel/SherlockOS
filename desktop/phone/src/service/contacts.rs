//! Contacts through PBAP (lot PL-05, ADR 0078): at each connection of the phone, its phone book
//! pulled once through obexd, read and removed at once, **kept in memory only**; the names on
//! the conversations and, later, the calls.

use std::path::PathBuf;
use std::sync::PoisonError;
use std::time::Instant;

use zbus::zvariant::Value;

use super::{Input, Service};
use crate::bus::Part;
use crate::number::Book;
use crate::obex;
use crate::vcard;

/// A failed pull is tried again after this.
const AGAIN: std::time::Duration = std::time::Duration::from_secs(60);

/// The PBAP side of the service.
#[derive(Debug, Default)]
pub struct Contacts {
    /// The phone whose book is read (its address), once read.
    pub read_for: Option<String>,
    pulling: bool,
    /// The transfer under way: its path, its file, the session to remove.
    transfer: Option<(String, PathBuf, String)>,
    pub failed: Option<Instant>,
    /// The phone said no (« Synchroniser les contacts » off on the iPhone).
    pub refused: bool,
}

impl Contacts {
    pub fn due(&mut self, now: Instant) -> bool {
        let due = self
            .failed
            .is_some_and(|at| now.duration_since(at) >= AGAIN);
        if due {
            self.failed = None;
        }
        due
    }
}

impl Service {
    pub(super) fn contacts_part(&self) -> Part {
        if !self.config.contacts {
            Part::Off
        } else if self.paths.folder.is_none() || self.view.adapter.is_none() {
            Part::Unavailable
        } else if self.contacts.refused {
            Part::Refused
        } else if self.contacts.read_for.is_some() {
            Part::On
        } else {
            Part::Waiting
        }
    }

    /// The phone book pulled once per connection of the phone.
    pub(super) fn reconcile_contacts(&mut self) {
        let phone = self
            .view
            .phone
            .as_ref()
            .filter(|p| {
                p.connected && p.paired && self.config.contacts && self.paths.folder.is_some()
            })
            .map(|p| p.address.clone());
        let Some(address) = phone else {
            // Gone or off: read again at the next connection; off, forgotten.
            self.contacts.read_for = None;
            self.contacts.refused = false;
            if !self.config.contacts && !self.book.is_empty() {
                self.forget_contacts();
            }
            return;
        };
        if self.contacts.read_for.as_ref() == Some(&address)
            || self.contacts.pulling
            || self.contacts.failed.is_some()
        {
            return;
        }
        self.contacts.pulling = true;
        // On the connection's executor, not a thread of its own: the phone may take its time to
        // answer, the loop goes on meanwhile.
        let session = self.session.clone();
        let inputs = self.inputs.clone();
        self.session
            .executor()
            .spawn(
                async move {
                    let created = async {
                        let path = obex::create_session(&session, &address, "pbap").await?;
                        session
                            .call_method(
                                Some(obex::SERVICE),
                                path.as_str(),
                                Some(obex::PHONEBOOK),
                                "Select",
                                &("int", "pb"),
                            )
                            .await?;
                        Ok::<_, zbus::Error>(path)
                    }
                    .await;
                    let _ = inputs.unbounded_send(Input::PbapSession(
                        address,
                        created.map_err(|e| e.to_string()),
                    ));
                },
                "phone-pbap",
            )
            .detach();
    }

    /// The PBAP session is open: the whole book pulled, names and numbers only.
    pub(super) async fn pbap_session(&mut self, address: String, created: Result<String, String>) {
        let path = match created {
            Ok(path) => path,
            Err(error) => return self.contacts_failed(&address, &error).await,
        };
        let Some(folder) = &self.paths.folder else {
            return;
        };
        let file = folder.name("contacts", "vcf");
        let mut filters: std::collections::HashMap<&str, Value<'_>> = Default::default();
        filters.insert("Format", Value::from("vcard30"));
        filters.insert("Fields", Value::from(vec!["VERSION", "FN", "N", "TEL"]));
        let pulled = self
            .session
            .call_method(
                Some(obex::SERVICE),
                path.as_str(),
                Some(obex::PHONEBOOK),
                "PullAll",
                &(file.to_string_lossy().as_ref(), filters),
            )
            .await
            .and_then(|reply| {
                let (transfer, _): (
                    zbus::zvariant::OwnedObjectPath,
                    std::collections::HashMap<String, zbus::zvariant::OwnedValue>,
                ) = reply.body().deserialize()?;
                Ok(transfer.to_string())
            });
        match pulled {
            Ok(transfer) => {
                self.contacts.transfer = Some((transfer, file, path));
                self.contacts.read_for = Some(address);
            }
            Err(error) => {
                let _ = std::fs::remove_file(&file);
                obex::remove_session(&self.session, &path).await;
                self.contacts_failed(&address, &error.to_string()).await;
            }
        }
    }

    async fn contacts_failed(&mut self, address: &str, error: &str) {
        tracing::warn!(address, error, "the phone's contacts not read");
        self.contacts.pulling = false;
        self.contacts.failed = Some(Instant::now());
        // obexd says « Forbidden » when the iPhone's « Synchroniser les contacts » is off.
        self.contacts.refused = error.contains("Forbidden") || error.contains("Not Authorized");
        self.publish().await;
    }

    /// A transfer of obexd ended: the phone book's, if it is this one.
    pub(super) async fn contacts_transfer(&mut self, path: &str, status: &str) -> bool {
        if self
            .contacts
            .transfer
            .as_ref()
            .is_none_or(|(t, _, _)| t != path)
        {
            return false;
        }
        let Some((_, file, session)) = self.contacts.transfer.take() else {
            return false;
        };
        self.contacts.pulling = false;
        obex::remove_session(&self.session, &session).await;
        let read = if status == "complete" {
            obex::take(&file, vcard::MAX).map_err(|e| e.to_string())
        } else {
            let _ = std::fs::remove_file(&file);
            Err("the transfer failed".to_owned())
        };
        let contacts =
            read.and_then(|bytes| vcard::parse(&bytes).ok_or_else(|| "too large".to_owned()));
        match contacts {
            Ok(contacts) => {
                tracing::info!(contacts = contacts.len(), "the phone's contacts read");
                self.book = Book::new(&contacts);
                self.contacts.refused = false;
                let book = &self.book;
                self.store
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .name_with(|n| book.name(n).map(str::to_owned));
                *self
                    .contacts_list
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner) = contacts;
                self.changed().await;
            }
            Err(error) => {
                let address = self.contacts.read_for.take().unwrap_or_default();
                self.contacts_failed(&address, &error).await;
            }
        }
        self.publish().await;
        true
    }

    /// The contacts forgotten (« Tout effacer », the switch off).
    pub(super) fn forget_contacts(&mut self) {
        self.book = Book::default();
        self.contacts_list
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }
}
