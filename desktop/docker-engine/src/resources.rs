//! What Docker keeps besides the containers (lot L-20): its images, volumes and networks, read
//! from one `GET /system/df` and one `GET /networks`; one removed or the unused ones pruned; an
//! image pulled; a running container's processor and memory (`GET /containers/{id}/stats`).

use std::path::Path;
use std::time::Duration;

use serde_json::Value;

use crate::{Failure, MAX_CONTAINERS, clip, message, request, valid_id};

/// The longest wait for a removal or a prune, and between two lines of a pull.
const PRUNE_TIMEOUT: Duration = Duration::from_secs(120);
const PULL_TIMEOUT: Duration = Duration::from_secs(120);
/// Longest name, tag or driver kept.
const MAX_TEXT: usize = 128;
/// Most tags kept of an image.
const MAX_TAGS: usize = 8;

/// An image: its id (`sha256:` and 64 digits), its tags, its room and how many containers use
/// it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub id: String,
    /// `name:tag`, none for a dangling image.
    pub tags: Vec<String>,
    pub size: u64,
    /// When it was built, in seconds since 1970.
    pub created: i64,
    pub containers: u32,
}

/// A volume: its name, driver, room (`None` when Docker could not measure it) and how many
/// containers mount it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Volume {
    pub name: String,
    pub driver: String,
    pub size: Option<u64>,
    pub containers: u32,
    /// Its Compose project, when Compose made it.
    pub project: Option<String>,
}

/// A network: its id, name, driver and how many containers are on it. Docker's own (`bridge`,
/// `host`, `none`) cannot be removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Network {
    pub id: String,
    pub name: String,
    pub driver: String,
    pub containers: u32,
    pub builtin: bool,
}

/// What `/system/df` and `/networks` give, with the build cache's room.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Resources {
    pub images: Vec<Image>,
    pub volumes: Vec<Volume>,
    pub networks: Vec<Network>,
    pub cache: u64,
}

impl Resources {
    /// The room of the images (each layer once, as Docker counts it), of the volumes, of the
    /// cache.
    pub fn room(&self, layers: u64) -> (u64, u64, u64) {
        let volumes = self.volumes.iter().filter_map(|v| v.size).sum();
        (layers, volumes, self.cache)
    }
}

/// Docker's images, volumes and networks; `None` when it does not answer.
pub fn read(socket: &Path) -> Option<(Resources, u64)> {
    let df = match request(socket, "GET", "/system/df", super::DISK_TIMEOUT) {
        Ok((200, body)) => body,
        other => {
            tracing::warn!(?other, "docker did not say its room");
            return None;
        }
    };
    let networks = match request(socket, "GET", "/networks", super::READ_TIMEOUT) {
        Ok((200, body)) => networks(&body),
        _ => Vec::new(),
    };
    let (mut found, layers) = of_df(&df)?;
    found.networks = networks;
    Some((found, layers))
}

/// The images and volumes of a `/system/df` answer, the build cache's room, and the room of
/// the images' layers.
pub fn of_df(body: &[u8]) -> Option<(Resources, u64)> {
    let value: Value = serde_json::from_slice(body).ok()?;
    let number = |v: Option<&Value>| v.and_then(Value::as_i64).unwrap_or(0);
    let count = |v: Option<&Value>| u32::try_from(number(v).max(0)).unwrap_or(u32::MAX);
    let list = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let mut images: Vec<Image> = list("Images")
        .iter()
        .filter_map(|i| {
            let id = i.get("Id")?.as_str()?;
            if !valid_image_id(id) {
                return None;
            }
            let tags = i
                .get("RepoTags")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .filter(|t| *t != "<none>:<none>")
                .take(MAX_TAGS)
                .map(|t| clip(t, MAX_TEXT))
                .collect();
            Some(Image {
                id: id.to_owned(),
                tags,
                size: number(i.get("Size")).max(0) as u64,
                created: number(i.get("Created")),
                containers: count(i.get("Containers")),
            })
        })
        .take(MAX_CONTAINERS)
        .collect();
    // Tagged first, the latest first.
    images.sort_by_key(|i| (i.tags.is_empty(), -i.created));
    let mut volumes: Vec<Volume> = list("Volumes")
        .iter()
        .filter_map(|v| {
            let name = v.get("Name")?.as_str()?;
            let usage = v.get("UsageData");
            let size = usage.and_then(|u| u.get("Size")).and_then(Value::as_i64);
            Some(Volume {
                name: clip(name, MAX_TEXT),
                driver: clip(
                    v.get("Driver").and_then(Value::as_str).unwrap_or("local"),
                    MAX_TEXT,
                ),
                size: size.filter(|s| *s >= 0).map(|s| s as u64),
                containers: count(usage.and_then(|u| u.get("RefCount"))),
                project: v
                    .get("Labels")
                    .and_then(|l| l.get("com.docker.compose.project"))
                    .and_then(Value::as_str)
                    .map(|p| clip(p, MAX_TEXT)),
            })
        })
        .take(MAX_CONTAINERS)
        .collect();
    volumes.sort_by(|a, b| a.name.cmp(&b.name));
    let cache = list("BuildCache")
        .iter()
        .filter(|b| b.get("Shared").and_then(Value::as_bool) != Some(true))
        .map(|b| number(b.get("Size")).max(0) as u64)
        .sum();
    let layers = number(value.get("LayersSize")).max(0) as u64;
    Some((
        Resources {
            images,
            volumes,
            networks: Vec::new(),
            cache,
        },
        layers,
    ))
}

/// The networks of a `/networks` answer, Docker's own last.
pub fn networks(body: &[u8]) -> Vec<Network> {
    let Ok(Value::Array(list)) = serde_json::from_slice::<Value>(body) else {
        return Vec::new();
    };
    let mut found: Vec<Network> = list
        .iter()
        .filter_map(|n| {
            let id = n.get("Id")?.as_str()?;
            if !valid_id(id) {
                return None;
            }
            let name = n.get("Name")?.as_str()?;
            Some(Network {
                id: id.to_owned(),
                name: clip(name, MAX_TEXT),
                driver: clip(
                    n.get("Driver").and_then(Value::as_str).unwrap_or(""),
                    MAX_TEXT,
                ),
                containers: n
                    .get("Containers")
                    .and_then(Value::as_object)
                    .map_or(0, |c| u32::try_from(c.len()).unwrap_or(u32::MAX)),
                builtin: matches!(name, "bridge" | "host" | "none"),
            })
        })
        .take(MAX_CONTAINERS)
        .collect();
    found.sort_by(|a, b| (a.builtin, &a.name).cmp(&(b.builtin, &b.name)));
    found
}

/// An image's id as Docker gives it: `sha256:` and 64 lowercase hexadecimal digits.
pub fn valid_image_id(id: &str) -> bool {
    id.strip_prefix("sha256:").is_some_and(valid_id)
}

/// A volume's name as Docker allows it: `[a-zA-Z0-9][a-zA-Z0-9_.-]+`, 255 characters at most.
pub fn valid_volume_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    name.len() <= 255
        && bytes.next().is_some_and(|b| b.is_ascii_alphanumeric())
        && bytes.all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
}

/// An image to pull as one writes it: `[registry/]name[:tag]` or with `@sha256:…`, lowercase
/// letters, digits, `.`, `_`, `-`, `/`, `:` and `@` only (a reference goes into a query).
pub fn valid_reference(reference: &str) -> bool {
    !reference.is_empty()
        && reference.len() <= 255
        && !reference.starts_with(['-', '/', ':', '@', '.'])
        && reference
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-/:@".contains(&b))
}

/// What is removed or pruned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Removal {
    Image(String),
    Volume(String),
    Network(String),
    /// Every image no container uses, tagged or not (`docker image prune -a`).
    UnusedImages,
    /// The build cache.
    Cache,
    /// Every volume no container mounts, named ones too (`docker volume prune -a`).
    UnusedVolumes,
    /// Every network made by hand or by Compose that no container is on.
    UnusedNetworks,
}

/// Asks Docker to remove or prune: the bytes it freed when it says so, else why not. A name
/// or id that Docker could not have given is refused before any request.
pub fn remove(socket: &Path, removal: &Removal) -> Result<u64, Failure> {
    let (method, path) = match removal {
        Removal::Image(id) if valid_image_id(id) => ("DELETE", format!("/images/{id}")),
        Removal::Volume(name) if valid_volume_name(name) => ("DELETE", format!("/volumes/{name}")),
        Removal::Network(id) if valid_id(id) => ("DELETE", format!("/networks/{id}")),
        Removal::UnusedImages => (
            "POST",
            "/images/prune?filters=%7B%22dangling%22%3A%5B%22false%22%5D%7D".to_owned(),
        ),
        Removal::Cache => ("POST", "/build/prune".to_owned()),
        Removal::UnusedVolumes => (
            "POST",
            "/volumes/prune?filters=%7B%22all%22%3A%5B%22true%22%5D%7D".to_owned(),
        ),
        Removal::UnusedNetworks => ("POST", "/networks/prune".to_owned()),
        _ => return Err(Failure::Gone),
    };
    let answer = request(socket, method, &path, PRUNE_TIMEOUT);
    let failure = match answer {
        Ok((200 | 204, body)) => return Ok(reclaimed(&body)),
        Ok((404, _)) => Failure::Gone,
        Ok((status, body)) => Failure::Refused(message(status, &body)),
        Err(_) => Failure::Silent,
    };
    tracing::warn!(?removal, ?failure, "docker did not remove it");
    Err(failure)
}

/// The `SpaceReclaimed` of a prune's answer.
fn reclaimed(body: &[u8]) -> u64 {
    serde_json::from_slice::<Value>(body)
        .ok()
        .and_then(|v| v.get("SpaceReclaimed")?.as_u64())
        .unwrap_or(0)
}

/// Pulls `reference` (`name` alone means its `latest`): done once Docker has it, else why not.
/// Docker answers 200 then streams its progress, an error as one of its lines; the image is
/// asked for afterwards, which says whether the pull went through.
pub fn pull(socket: &Path, reference: &str) -> Result<(), Failure> {
    if !valid_reference(reference) {
        return Err(Failure::Refused(reference.to_owned()));
    }
    let (name, tag) = split_reference(reference);
    let path = format!("/images/create?fromImage={name}&tag={tag}");
    let answer = request(socket, "POST", &path, PULL_TIMEOUT);
    match answer {
        Ok((200, body)) => {
            if let Some(error) = stream_error(&body) {
                return Err(Failure::Refused(error));
            }
        }
        Ok((status, body)) => return Err(Failure::Refused(message(status, &body))),
        // A progress longer than a body may be: whether the image came is asked below.
        Err(_) => {}
    }
    let image = match tag.starts_with("sha256:") {
        true => format!("/images/{name}@{tag}/json"),
        false => format!("/images/{name}:{tag}/json"),
    };
    match request(socket, "GET", &image, super::READ_TIMEOUT) {
        Ok((200, _)) => Ok(()),
        Ok((status, body)) => Err(Failure::Refused(message(status, &body))),
        Err(_) => Err(Failure::Silent),
    }
}

/// `name` and `tag` of a reference: `latest` when none is written; a digest kept whole as the
/// tag (Docker takes `tag=sha256:…`).
pub fn split_reference(reference: &str) -> (&str, &str) {
    if let Some((name, digest)) = reference.split_once('@') {
        return (name, digest);
    }
    // A `:` after the last `/` is a tag's; one before it is a registry's port.
    let after = reference.rfind('/').map_or(0, |i| i + 1);
    match reference[after..].rfind(':') {
        Some(i) => (&reference[..after + i], &reference[after + i + 1..]),
        None => (reference, "latest"),
    }
}

/// The first `error` of a pull's progress lines, one line bounded.
fn stream_error(body: &[u8]) -> Option<String> {
    body.split(|b| *b == b'\n')
        .filter_map(|line| serde_json::from_slice::<Value>(line).ok())
        .find_map(|v| v.get("error")?.as_str().map(|e| clip(e.trim(), 256)))
}

/// A container's counters at one moment: its processor time and the system's, in
/// nanoseconds, its processors, its memory and its bound, in bytes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stats {
    pub cpu: u64,
    pub system: u64,
    pub cpus: u32,
    pub memory: u64,
    pub limit: u64,
}

impl Stats {
    /// Its processor's use since `before`, in percent of one processor (as `docker stats`):
    /// `None` without two readings.
    pub fn cpu_since(&self, before: &Stats) -> Option<f32> {
        let cpu = self.cpu.checked_sub(before.cpu)?;
        let system = self.system.checked_sub(before.system)?;
        (system > 0).then(|| cpu as f32 / system as f32 * self.cpus.max(1) as f32 * 100.0)
    }
}

/// The counters of a running container, `None` when Docker gives none.
pub fn stats(socket: &Path, id: &str) -> Option<Stats> {
    if !valid_id(id) {
        return None;
    }
    let path = format!("/containers/{id}/stats?stream=false&one-shot=true");
    match request(socket, "GET", &path, super::READ_TIMEOUT) {
        Ok((200, body)) => stats_of(&body),
        _ => None,
    }
}

/// The counters of a `/containers/{id}/stats` answer. The memory leaves out the page cache
/// that can be dropped (`inactive_file`), as `docker stats` does.
pub fn stats_of(body: &[u8]) -> Option<Stats> {
    let value: Value = serde_json::from_slice(body).ok()?;
    let at = |path: &[&str]| {
        path.iter()
            .try_fold(&value, |v, key| v.get(key))
            .and_then(Value::as_u64)
    };
    let usage = at(&["memory_stats", "usage"]).unwrap_or(0);
    let cache = at(&["memory_stats", "stats", "inactive_file"])
        .or_else(|| at(&["memory_stats", "stats", "total_inactive_file"]))
        .unwrap_or(0);
    Some(Stats {
        cpu: at(&["cpu_stats", "cpu_usage", "total_usage"])?,
        system: at(&["cpu_stats", "system_cpu_usage"]).unwrap_or(0),
        cpus: at(&["cpu_stats", "online_cpus"]).map_or(1, |n| n as u32),
        memory: usage.saturating_sub(cache),
        limit: at(&["memory_stats", "limit"]).unwrap_or(0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u8) -> String {
        format!("{:064x}", n)
    }

    #[test]
    fn the_images_and_volumes_come_from_the_room_docker_says() {
        let body = serde_json::json!({
            "LayersSize": 3_000_000_000_u64,
            "Images": [
                { "Id": format!("sha256:{}", id(1)), "RepoTags": ["<none>:<none>"],
                  "Size": 10, "Created": 50, "Containers": 0 },
                { "Id": format!("sha256:{}", id(2)), "RepoTags": ["python:3.13-slim"],
                  "Size": 150_000_000, "Created": 100, "Containers": 2 },
                { "Id": format!("sha256:{}", id(3)), "RepoTags": ["node:22", "node:lts"],
                  "Size": 1_100_000_000, "Created": 200, "Containers": 0 },
                { "Id": "sha256:not-an-id", "RepoTags": ["evil"] },
            ],
            "Volumes": [
                { "Name": "site_db", "Driver": "local",
                  "Labels": { "com.docker.compose.project": "site" },
                  "UsageData": { "Size": 42_000_000, "RefCount": 1 } },
                { "Name": "abandoned", "Driver": "local",
                  "UsageData": { "Size": -1, "RefCount": 0 } },
            ],
            "BuildCache": [
                { "Size": 500, "Shared": false },
                { "Size": 700, "Shared": true },
            ],
        });
        let (found, layers) = of_df(body.to_string().as_bytes()).expect("df");
        assert_eq!(layers, 3_000_000_000);
        let tags: Vec<_> = found.images.iter().map(|i| i.tags.clone()).collect();
        assert_eq!(
            tags,
            [
                vec!["node:22", "node:lts"],
                vec!["python:3.13-slim"],
                vec![]
            ],
            "tagged first, the latest first; an id Docker could not give is dropped"
        );
        assert_eq!(found.images[1].containers, 2);
        assert_eq!(found.volumes[0].name, "abandoned");
        assert_eq!(found.volumes[0].size, None);
        assert_eq!(found.volumes[1].project.as_deref(), Some("site"));
        assert_eq!(found.cache, 500, "the cache an image shares is not counted");
        assert_eq!(found.room(layers), (3_000_000_000, 42_000_000, 500));
    }

    #[test]
    fn docker_s_own_networks_come_last_and_stay() {
        let body = serde_json::json!([
            { "Id": id(1), "Name": "bridge", "Driver": "bridge", "Containers": {} },
            { "Id": id(2), "Name": "site_default", "Driver": "bridge",
              "Containers": { "a": {}, "b": {} } },
            { "Id": "short", "Name": "evil" },
            { "Id": id(3), "Name": "host", "Driver": "host" },
        ]);
        let found = networks(body.to_string().as_bytes());
        let names: Vec<_> = found.iter().map(|n| (n.name.as_str(), n.builtin)).collect();
        assert_eq!(
            names,
            [("site_default", false), ("bridge", true), ("host", true)]
        );
        assert_eq!(found[0].containers, 2);
    }

    #[test]
    fn only_what_docker_could_have_named_goes_into_a_path() {
        assert!(valid_image_id(&format!("sha256:{}", id(9))));
        assert!(!valid_image_id(&id(9)));
        assert!(valid_volume_name("site_db-1.data"));
        for bad in ["", "-x", "../etc", "a/b", "a b", "a?b"] {
            assert!(!valid_volume_name(bad), "{bad}");
        }
        for good in [
            "python",
            "python:3.13-slim",
            "ghcr.io/org/app:v1",
            "localhost:5000/x",
        ] {
            assert!(valid_reference(good), "{good}");
        }
        for bad in ["", "-rm", "Python", "a b", "a&tag=x", "a?b", "/x"] {
            assert!(!valid_reference(bad), "{bad}");
        }
        let socket = Path::new("/nonexistent/docker.sock");
        assert_eq!(
            remove(socket, &Removal::Volume("../x".into())),
            Err(Failure::Gone)
        );
        assert_eq!(
            remove(socket, &Removal::Image("x".into())),
            Err(Failure::Gone)
        );
    }

    #[test]
    fn a_reference_is_split_at_its_tag_not_at_a_registry_s_port() {
        assert_eq!(split_reference("python"), ("python", "latest"));
        assert_eq!(split_reference("python:3.13"), ("python", "3.13"));
        assert_eq!(
            split_reference("localhost:5000/app"),
            ("localhost:5000/app", "latest")
        );
        assert_eq!(
            split_reference("localhost:5000/app:v2"),
            ("localhost:5000/app", "v2")
        );
        assert_eq!(
            split_reference("alpine@sha256:abc"),
            ("alpine", "sha256:abc")
        );
    }

    #[test]
    fn a_pull_s_error_is_one_of_its_progress_lines() {
        let body = b"{\"status\":\"Pulling from library/nope\"}\n\
                     {\"errorDetail\":{\"message\":\"x\"},\"error\":\"manifest unknown\"}\n";
        assert_eq!(stream_error(body).as_deref(), Some("manifest unknown"));
        assert_eq!(stream_error(b"{\"status\":\"Downloaded\"}\n"), None);
    }

    #[test]
    fn a_container_s_processor_is_measured_between_two_readings() {
        let body = |cpu: u64, system: u64| {
            serde_json::json!({
                "cpu_stats": { "cpu_usage": { "total_usage": cpu },
                               "system_cpu_usage": system, "online_cpus": 4 },
                "memory_stats": { "usage": 300_000_000_u64, "limit": 8_000_000_000_u64,
                                  "stats": { "inactive_file": 100_000_000_u64 } },
            })
            .to_string()
        };
        let first = stats_of(body(1_000, 10_000).as_bytes()).expect("stats");
        let second = stats_of(body(1_500, 12_000).as_bytes()).expect("stats");
        assert_eq!(second.memory, 200_000_000, "without the page cache");
        assert_eq!(second.limit, 8_000_000_000);
        assert_eq!(
            second.cpu_since(&first),
            Some(100.0),
            "a whole processor of four"
        );
        assert_eq!(first.cpu_since(&second), None);
    }
}
