//! The clipboard history for the Super + V panel (lot D-42): `sherlock_clipboard_history_v1`,
//! offered to the clients of the shell socket only (ADR 0021). The panel lists the items, puts
//! one back on the clipboard (ADR 0030), pins, removes and clears.
//!
//! Version 2 (lot AN-07b): a service of the shell follows the text copied, whole, and gives one
//! (`sherlockos-android`, the clipboard shared with a paired phone, ADR 0079). The text goes
//! both ways in a file in memory: a Wayland message holds 4 KiB at most, a copy up to 1 MiB.

use std::{
    io::Write as _,
    os::fd::{AsFd as _, OwnedFd},
    sync::Arc,
};

use shell_protocol::clipboard::server::sherlock_clipboard_history_v1::{
    self, SherlockClipboardHistoryV1,
};
use smithay::reexports::{
    rustix,
    wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource},
};

use crate::{
    State,
    clipboard_history::{Changes, Entry, History, Kind, MAX_TEXT},
};

const VERSION: u32 = 2;

/// `TMPFS_MAGIC`: memfds and `/dev/shm` live there. A text given by a client is read only from
/// such a file: one on a network or FUSE file system could keep the compositor waiting.
const TMPFS_MAGIC: u64 = 0x0102_1994;

/// A file in memory holding `bytes`, read-only for the client it is sent to.
fn memory_file(name: &str, bytes: &[u8]) -> std::io::Result<std::fs::File> {
    let mut file = std::fs::File::from(rustix::fs::memfd_create(
        name,
        rustix::fs::MemfdFlags::CLOEXEC | rustix::fs::MemfdFlags::ALLOW_SEALING,
    )?);
    file.write_all(bytes)?;
    // Sealed: the client cannot change what the others read.
    rustix::fs::fcntl_add_seals(
        &file,
        rustix::fs::SealFlags::SHRINK | rustix::fs::SealFlags::GROW | rustix::fs::SealFlags::WRITE,
    )?;
    Ok(file)
}

/// The `size` bytes a client gives in `fd`: a regular file in memory, its size at least
/// `size`, `size` at most `MAX_TEXT`. Never waits: anything else is refused.
fn read_given(fd: OwnedFd, size: u32) -> Option<Vec<u8>> {
    let size = usize::try_from(size)
        .ok()
        .filter(|s| *s > 0 && *s <= MAX_TEXT)?;
    let stat = rustix::fs::fstat(&fd).ok()?;
    let regular =
        rustix::fs::FileType::from_raw_mode(stat.st_mode) == rustix::fs::FileType::RegularFile;
    let in_memory = rustix::fs::fstatfs(&fd)
        .ok()
        // Its type differs between architectures (i64 here, u32 on others).
        .is_some_and(|fs| fs.f_type as u64 == TMPFS_MAGIC);
    if !regular || !in_memory || u64::try_from(stat.st_size).ok()? < size as u64 {
        tracing::debug!(regular, in_memory, "clipboard: a text given refused");
        return None;
    }
    let mut bytes = vec![0; size];
    std::os::unix::fs::FileExt::read_exact_at(&std::fs::File::from(fd), &mut bytes, 0).ok()?;
    Some(bytes)
}

pub(super) fn create_global(dh: &DisplayHandle) {
    dh.create_global::<State, SherlockClipboardHistoryV1, ()>(VERSION, ());
}

/// The protocol's kind of an item.
fn wire_kind(kind: Kind) -> sherlock_clipboard_history_v1::Kind {
    use sherlock_clipboard_history_v1::Kind as Wire;
    match kind {
        Kind::Text => Wire::Text,
        Kind::Link => Wire::Link,
        Kind::Files => Wire::Files,
        Kind::Image => Wire::Image,
    }
}

/// Sends `entry`, and its thumbnail in a file of its own.
fn send_item(client: &SherlockClipboardHistoryV1, entry: &Entry) {
    let content = &entry.content;
    client.item(
        entry.id,
        wire_kind(content.kind),
        u32::from(entry.pinned),
        u32::try_from(entry.time).unwrap_or(u32::MAX),
        entry.app.clone(),
        content.preview.clone(),
    );
    let Some(png) = &content.thumbnail else {
        return;
    };
    let file = rustix::fs::memfd_create("clipboard-thumbnail", rustix::fs::MemfdFlags::CLOEXEC)
        .map(std::fs::File::from)
        .map_err(std::io::Error::from)
        .and_then(|mut file| {
            file.write_all(png)?;
            Ok(file)
        });
    match (file, u32::try_from(png.len())) {
        (Ok(file), Ok(size)) => client.thumbnail(entry.id, file.as_fd(), size),
        (Err(err), _) => tracing::debug!("clipboard thumbnail not sent: {err}"),
        (_, Err(_)) => {}
    }
}

/// Everything, to a client that just bound.
fn send_all(client: &SherlockClipboardHistoryV1, enabled: bool, history: &History) {
    client.state(u32::from(enabled));
    for entry in history.entries() {
        send_item(client, entry);
    }
    client.done();
}

impl State {
    /// Whether a service of the shell follows the text copied.
    pub(crate) fn clipboard_text_followed(&mut self) -> bool {
        self.shell.text_followers.retain(Resource::is_alive);
        !self.shell.text_followers.is_empty()
    }

    /// Gives the text copied to the services that follow it, but `except`, the one that gave
    /// it.
    pub(crate) fn tell_clipboard_text(
        &mut self,
        text: &Arc<[u8]>,
        time: u64,
        except: Option<&SherlockClipboardHistoryV1>,
    ) {
        if !self.clipboard_text_followed() {
            return;
        }
        let Ok(size) = u32::try_from(text.len()) else {
            return;
        };
        let file = match memory_file("clipboard-text", text) {
            Ok(file) => file,
            Err(err) => {
                tracing::debug!("clipboard text not sent: {err}");
                return;
            }
        };
        let time = u32::try_from(time).unwrap_or(u32::MAX);
        for client in &self.shell.text_followers {
            if Some(client) != except {
                client.text(file.as_fd(), size, time);
            }
        }
    }

    /// Tells the panels what changed in the history.
    pub(crate) fn tell_clipboard_clients(&mut self, changes: Changes) {
        let state = self.clipboard_state_changed();
        self.shell.clipboards.retain(Resource::is_alive);
        if changes.updated.is_empty() && changes.removed.is_empty() && state.is_none() {
            return;
        }
        for client in &self.shell.clipboards {
            if let Some(enabled) = state {
                client.state(u32::from(enabled));
            }
            for id in &changes.removed {
                client.removed(*id);
            }
            for id in &changes.updated {
                if let Some(entry) = self.clipboard.history.get(*id) {
                    send_item(client, entry);
                }
            }
            client.done();
        }
    }
}

impl GlobalDispatch<SherlockClipboardHistoryV1, ()> for State {
    fn bind(
        state: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        resource: New<SherlockClipboardHistoryV1>,
        _: &(),
        data_init: &mut DataInit<'_, Self>,
    ) {
        let client = data_init.init(resource, ());
        // Earlier changes go to the clients already there first.
        state.clipboard_changed();
        send_all(
            &client,
            state.clipboard_settings().history,
            state.clipboard_history(),
        );
        state.shell.clipboards.push(client);
    }

    fn can_view(client: Client, _: &()) -> bool {
        super::is_shell_client(&client)
    }
}

impl Dispatch<SherlockClipboardHistoryV1, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        resource: &SherlockClipboardHistoryV1,
        request: sherlock_clipboard_history_v1::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        use sherlock_clipboard_history_v1::Request;
        match request {
            Request::Destroy => {
                state.shell.clipboards.retain(|c| c != resource);
                state.shell.text_followers.retain(|c| c != resource);
            }
            Request::FollowText => {
                if !state.shell.text_followers.contains(resource) {
                    state.shell.text_followers.push(resource.clone());
                }
                // The clipboard's text now, if it is one, then every new one.
                if let Some((text, time)) = state.clipboard.last_text.clone()
                    && !state.is_locked()
                    && let (Ok(size), Ok(file)) = (
                        u32::try_from(text.len()),
                        memory_file("clipboard-text", &text),
                    )
                {
                    resource.text(file.as_fd(), size, u32::try_from(time).unwrap_or(u32::MAX));
                }
            }
            Request::SetText { fd, size, app } => {
                let app: String = app
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(crate::clipboard_history::MAX_APP)
                    .collect();
                if let Some(bytes) = read_given(fd, size)
                    && let Some((text, time)) = state.set_clipboard_text(bytes, app)
                {
                    state.tell_clipboard_text(&text, time, Some(resource));
                }
            }
            Request::Paste { id } => state.put_back(id),
            Request::SetPinned { id, pinned } => state.pin_clipboard_item(id, pinned != 0),
            Request::Remove { id } => state.remove_clipboard_item(id),
            Request::Clear => state.clear_clipboard_history(),
            _ => {}
        }
        state.clipboard_changed();
    }
}
