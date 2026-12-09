//! The Lab's sandboxes (lot L-12, ADR 0010): throwaway containers, made with the network cut
//! and no folder of the machine, known by their label. They are frozen and thawed, given the
//! network and cut from it again, and thrown away with their anonymous volumes.

use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};

use crate::{ACTION_TIMEOUT, Failure, READ_TIMEOUT, clip, message, send, valid_id};

/// The label of a sandbox: what tells it apart from the other containers.
pub const LABEL: &str = "org.sherlockos.lab.sandbox";
/// The images a sandbox is made from, the first by default: small, official, and kept by
/// their projects.
pub const BASES: [&str; 5] = [
    "debian:stable-slim",
    "ubuntu:24.04",
    "alpine:3",
    "python:3-slim",
    "node:22-slim",
];
/// The longest name; the memory (no swap besides) and the processes a sandbox may use.
pub const MAX_NAME: usize = 32;
const MEMORY: u64 = 2 << 30;
const PROCESSES: u32 = 512;
/// The network a sandbox is given: Docker's default bridge.
const NETWORK: &str = "bridge";
/// The longest wait for an image to come down.
const PULL_TIMEOUT: Duration = Duration::from_secs(600);

/// What a sandbox is asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// Frozen (`pause`): its processes stop where they are; thawed again.
    Freeze,
    Thaw,
    /// Given Docker's bridge, or cut from it.
    OpenNetwork,
    CutNetwork,
    /// Killed and removed with its anonymous volumes.
    ThrowAway,
}

/// A sandbox's name, as typed: 1 to `MAX_NAME` lowercase letters, digits and `-`, a letter or
/// a digit first. Docker accepts more; nothing else goes into a request.
pub fn valid_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes
        .next()
        .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        && name.len() <= MAX_NAME
        && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// What Docker is asked to make: a shell that waits, the label, the network cut, no folder
/// of the machine, no privilege gained, bounded memory and processes.
pub fn config(image: &str, name: &str) -> Value {
    json!({
        "Image": image,
        "Cmd": ["sleep", "infinity"],
        "Hostname": name,
        "Labels": { LABEL: "1" },
        "HostConfig": {
            "NetworkMode": "none",
            "Privileged": false,
            "Binds": [],
            "Mounts": [],
            "SecurityOpt": ["no-new-privileges:true"],
            "Memory": MEMORY,
            "MemorySwap": MEMORY,
            "PidsLimit": PROCESSES,
        },
    })
}

/// Makes the sandbox `name` from `image` (one of `BASES`) and starts it: its id. An image not
/// on the machine is pulled first.
pub fn create(socket: &Path, name: &str, image: &str) -> Result<String, Failure> {
    if !valid_name(name) || !BASES.contains(&image) {
        return Err(Failure::Refused(format!("invalid sandbox {name:?}")));
    }
    let body = config(image, name).to_string();
    let path = format!("/containers/create?name={name}");
    let mut answer = send(socket, "POST", &path, Some(&body), ACTION_TIMEOUT);
    if matches!(answer, Ok((404, _))) {
        pull(socket, image)?;
        answer = send(socket, "POST", &path, Some(&body), ACTION_TIMEOUT);
    }
    let id = match answer {
        Ok((201, body)) => serde_json::from_slice::<Value>(&body)
            .ok()
            .and_then(|v| v.get("Id")?.as_str().map(str::to_owned))
            .filter(|id| valid_id(id))
            .ok_or(Failure::Silent)?,
        other => return Err(failure(other)),
    };
    match send(
        socket,
        "POST",
        &format!("/containers/{id}/start"),
        None,
        READ_TIMEOUT * 6,
    ) {
        Ok((204 | 304, _)) => Ok(id),
        other => Err(failure(other)),
    }
}

/// Pulls `image`: Docker answers 200 and says a failure in the lines that follow.
fn pull(socket: &Path, image: &str) -> Result<(), Failure> {
    let (repository, tag) = image.split_once(':').unwrap_or((image, "latest"));
    let path = format!("/images/create?fromImage={repository}&tag={tag}");
    let body = match send(socket, "POST", &path, None, PULL_TIMEOUT) {
        Ok((200, body)) => body,
        other => return Err(failure(other)),
    };
    let error = body.split(|b| *b == b'\n').find_map(|line| {
        let value = serde_json::from_slice::<Value>(line).ok()?;
        value.get("error")?.as_str().map(str::to_owned)
    });
    match error {
        Some(error) => Err(Failure::Refused(clip(
            error.lines().next().unwrap_or_default().trim(),
            256,
        ))),
        None => Ok(()),
    }
}

/// Asks Docker to `change` the sandbox `id` (64 hexadecimal digits, else nothing is asked).
pub fn change(socket: &Path, id: &str, change: Change) -> Result<(), Failure> {
    if !valid_id(id) {
        return Err(Failure::Gone);
    }
    let attach = json!({ "Container": id }).to_string();
    let detach = json!({ "Container": id, "Force": true }).to_string();
    let (method, path, body) = match change {
        Change::Freeze => ("POST", format!("/containers/{id}/pause"), None),
        Change::Thaw => ("POST", format!("/containers/{id}/unpause"), None),
        Change::OpenNetwork => {
            // Made in `none`, which shares no other network: left first. Already left, or
            // never in it, Docker refuses, and the bridge is joined all the same.
            let _ = send(
                socket,
                "POST",
                "/networks/none/disconnect",
                Some(&detach),
                ACTION_TIMEOUT,
            );
            ("POST", format!("/networks/{NETWORK}/connect"), Some(attach))
        }
        Change::CutNetwork => (
            "POST",
            format!("/networks/{NETWORK}/disconnect"),
            Some(detach),
        ),
        Change::ThrowAway => ("DELETE", format!("/containers/{id}?v=1&force=1"), None),
    };
    match send(socket, method, &path, body.as_deref(), ACTION_TIMEOUT) {
        Ok((200 | 204 | 304, _)) => Ok(()),
        other => {
            let failure = failure(other);
            tracing::warn!(sandbox = %id, ?change, ?failure, "docker did not do it");
            Err(failure)
        }
    }
}

/// Why an answer is not the one hoped for.
fn failure(answer: std::io::Result<(u16, Vec<u8>)>) -> Failure {
    match answer {
        Ok((404, _)) => Failure::Gone,
        Ok((status, body)) => Failure::Refused(message(status, &body)),
        Err(_) => Failure::Silent,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_checked_before_it_goes_into_a_path() {
        for good in ["essai", "essai-smithay", "a", "2026-api"] {
            assert!(valid_name(good), "{good}");
        }
        let long = "a".repeat(MAX_NAME + 1);
        for bad in [
            "",
            "-x",
            "Essai",
            "a b",
            "a/../b",
            "a?x=1",
            "é",
            "a_b",
            long.as_str(),
        ] {
            assert!(!valid_name(bad), "{bad}");
        }
    }

    #[test]
    fn a_sandbox_is_made_sealed() {
        let made = config("alpine:3", "essai");
        let host = &made["HostConfig"];
        assert_eq!(host["NetworkMode"], "none", "the network cut");
        assert_eq!(host["Privileged"], false);
        assert_eq!(host["Binds"], json!([]), "no folder of the machine");
        assert_eq!(host["Mounts"], json!([]));
        assert_eq!(host["SecurityOpt"], json!(["no-new-privileges:true"]));
        assert_eq!(host["Memory"], host["MemorySwap"]);
        assert_eq!(made["Labels"][LABEL], "1");
        let keys: Vec<&String> = host.as_object().unwrap().keys().collect();
        assert_eq!(keys.len(), 8, "nothing else asked: {keys:?}");
    }
}
