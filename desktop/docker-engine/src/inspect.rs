//! What a container is (lot L-27): its image, command, when it was made, its exit, its
//! restart policy, ports, mounts and networks, and the names of its variables, never their
//! values (a password is often one). `GET /containers/{id}/json`.

use std::path::Path;

use serde_json::Value;

use crate::{Failure, READ_TIMEOUT, clip, message, request, valid_id};

/// A long command or path is cut there.
const MAX_TEXT: usize = 300;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Inspect {
    pub image: String,
    /// Its entrypoint and command, as one line.
    pub command: String,
    /// When it was made, `2026-12-15T21:00:00Z` as Docker writes it.
    pub created: String,
    /// Its exit code once it stopped.
    pub exit_code: Option<i64>,
    pub restart: String,
    /// Each mount: where it comes from (a folder or a volume's name), where it is seen, and
    /// whether it is written.
    pub mounts: Vec<(String, String, bool)>,
    pub networks: Vec<String>,
    /// The names of its variables, without their values.
    pub variables: Vec<String>,
}

/// The container `id` as Docker describes it.
pub fn inspect(socket: &Path, id: &str) -> Result<Inspect, Failure> {
    if !valid_id(id) {
        return Err(Failure::Gone);
    }
    match request(
        socket,
        "GET",
        &format!("/containers/{id}/json"),
        READ_TIMEOUT,
    ) {
        Ok((200, body)) => of_json(&body).ok_or(Failure::Silent),
        Ok((404, _)) => Err(Failure::Gone),
        Ok((status, body)) => Err(Failure::Refused(message(status, &body))),
        Err(_) => Err(Failure::Silent),
    }
}

/// An `Inspect` of the body Docker answered.
pub fn of_json(body: &[u8]) -> Option<Inspect> {
    let v: Value = serde_json::from_slice(body).ok()?;
    let text = |value: &Value| {
        value
            .as_str()
            .map(|s| clip(s, MAX_TEXT))
            .unwrap_or_default()
    };
    let words = |value: &Value| -> Vec<String> {
        match value {
            Value::Array(items) => items
                .iter()
                .filter_map(|i| i.as_str())
                .map(str::to_owned)
                .collect(),
            Value::String(one) => vec![one.clone()],
            _ => Vec::new(),
        }
    };
    let config = &v["Config"];
    let mut command = words(&config["Entrypoint"]);
    command.extend(words(&config["Cmd"]));
    let state = &v["State"];
    let running = state["Running"].as_bool().unwrap_or(false);
    let exit_code = (!running).then(|| state["ExitCode"].as_i64()).flatten();
    let mounts = v["Mounts"]
        .as_array()
        .map(|mounts| {
            mounts
                .iter()
                .map(|m| {
                    let from = match m["Type"].as_str() {
                        Some("volume") => text(&m["Name"]),
                        _ => text(&m["Source"]),
                    };
                    (
                        from,
                        text(&m["Destination"]),
                        m["RW"].as_bool().unwrap_or(false),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let mut networks: Vec<String> = v["NetworkSettings"]["Networks"]
        .as_object()
        .map(|n| n.keys().cloned().collect())
        .unwrap_or_default();
    networks.sort();
    let variables = words(&config["Env"])
        .iter()
        .filter_map(|pair| pair.split_once('=').map(|(name, _)| name.to_owned()))
        .collect();
    let policy = &v["HostConfig"]["RestartPolicy"];
    let restart = match policy["Name"].as_str() {
        Some("") | None => "no".to_owned(),
        Some(name) => name.to_owned(),
    };
    Some(Inspect {
        image: text(&config["Image"]),
        command: clip(&command.join(" "), MAX_TEXT),
        created: text(&v["Created"]),
        exit_code,
        restart,
        mounts,
        networks,
        variables,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_container_is_described_without_its_secrets() {
        let body = serde_json::json!({
            "Created": "2026-12-15T21:00:00.123Z",
            "Config": {
                "Image": "postgres:18",
                "Entrypoint": ["docker-entrypoint.sh"],
                "Cmd": ["postgres"],
                "Env": ["POSTGRES_PASSWORD=secret", "PATH=/usr/bin"],
            },
            "State": {"Running": false, "ExitCode": 137},
            "HostConfig": {"RestartPolicy": {"Name": "unless-stopped"}},
            "Mounts": [
                {"Type": "volume", "Name": "db-data", "Source": "/var/lib/docker/volumes/db-data/_data",
                 "Destination": "/var/lib/postgresql", "RW": true},
                {"Type": "bind", "Source": "/home/alex/init", "Destination": "/init", "RW": false},
            ],
            "NetworkSettings": {"Networks": {"site_default": {}, "bridge": {}}},
        });
        let said = of_json(body.to_string().as_bytes()).unwrap();
        assert_eq!(said.image, "postgres:18");
        assert_eq!(said.command, "docker-entrypoint.sh postgres");
        assert_eq!(said.exit_code, Some(137));
        assert_eq!(said.restart, "unless-stopped");
        assert_eq!(
            said.mounts,
            [
                ("db-data".into(), "/var/lib/postgresql".into(), true),
                ("/home/alex/init".into(), "/init".into(), false),
            ]
        );
        assert_eq!(said.networks, ["bridge", "site_default"]);
        assert_eq!(said.variables, ["POSTGRES_PASSWORD", "PATH"]);
        assert!(!format!("{said:?}").contains("secret"), "no value kept");
        assert_eq!(of_json(b"not json"), None);
    }
}
