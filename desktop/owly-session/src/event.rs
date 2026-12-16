//! The events of `owly receive --json` and `owly browse --json` (upstream's `docs/cli-json.md`),
//! read leniently: unknown events and extra fields are ignored, a malformed line is an error the
//! caller logs and skips.

use std::path::PathBuf;
use std::time::Duration;

use base64::Engine as _;
use serde_json::Value;

use crate::clean;

/// Largest preview kept, in bytes once decoded: the package's patch gives none larger.
pub const ICON_MAX: usize = 256 * 1024;

/// The longest a request is said to wait for its answer, whatever the sender says.
pub const REQUEST_TIMEOUT_MAX: Duration = Duration::from_secs(60);

/// Most paths or links kept from one event.
const PATHS_MAX: usize = 1000;

/// One event of `owly`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The radio is held (`radio up`), or the receiver listens (`receive`).
    Ready,
    /// A sender asks.
    Request(Request),
    /// The sender left, or Owly's own wait ran out: the request's sheet closes.
    Withdrawn { id: u64 },
    /// The files are whole in the folder.
    Received { id: u64, paths: Vec<PathBuf> },
    /// Links were accepted: shown, never opened.
    Urls { id: u64, urls: Vec<String> },
    /// The transfer failed.
    Failed { id: u64, reason: String },
    /// A device answered `browse`.
    Receiver(Device),
}

impl Event {
    /// Its name in Owly's output, for the logs.
    pub fn name(&self) -> &'static str {
        match self {
            Event::Ready => "ready",
            Event::Request(_) => "request",
            Event::Withdrawn { .. } => "withdrawn",
            Event::Received { .. } => "received",
            Event::Urls { .. } => "urls",
            Event::Failed { .. } => "failed",
            Event::Receiver(_) => "receiver",
        }
    }
}

/// A sender's request, cleaned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub id: u64,
    /// The sender's name; empty when it gave none worth showing.
    pub sender: String,
    /// The first `clean::ITEMS_MAX` file names or links.
    pub items: Vec<String>,
    /// How many more items there were.
    pub more: usize,
    /// How long Owly waits for the answer.
    pub timeout: Duration,
    /// The sender's preview, as it sent it (JPEG, PNG or JPEG 2000), not decoded.
    pub icon: Option<Vec<u8>>,
}

/// A device that can receive, from `browse`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// What `owly send --to` takes.
    pub id: String,
    /// Its name, cleaned; empty when it gave none.
    pub name: String,
}

/// A line that is not an event of Owly's.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("malformed line from owly: {0}")]
pub struct Malformed(pub &'static str);

/// Reads one line. `Ok(None)` for an event this version does not know.
pub fn parse(line: &str) -> Result<Option<Event>, Malformed> {
    let value: Value = serde_json::from_str(line).map_err(|_| Malformed("not JSON"))?;
    let kind = value["event"].as_str().ok_or(Malformed("no event"))?;
    let id = || value["id"].as_u64().ok_or(Malformed("no id"));
    Ok(Some(match kind {
        "ready" => Event::Ready,
        "request" => Event::Request(request(&value, id()?)?),
        "withdrawn" => Event::Withdrawn { id: id()? },
        "received" => Event::Received {
            id: id()?,
            paths: strings(&value["paths"])?
                .into_iter()
                .take(PATHS_MAX)
                .map(PathBuf::from)
                .collect(),
        },
        "urls" => Event::Urls {
            id: id()?,
            urls: strings(&value["urls"])?
                .iter()
                .take(PATHS_MAX)
                .map(|url| clean::link(url))
                .filter(|url| !url.is_empty())
                .collect(),
        },
        "failed" => Event::Failed {
            id: id()?,
            reason: clean::cut(
                &clean::strip(value["reason"].as_str().unwrap_or_default()),
                clean::LINK_MAX,
            ),
        },
        "receiver" => {
            let id = value["id"].as_str().ok_or(Malformed("no device id"))?;
            if id.is_empty() || id.len() > 64 || id.chars().any(|c| c.is_control()) {
                return Err(Malformed("odd device id"));
            }
            Event::Receiver(Device {
                id: id.to_owned(),
                name: clean::name(value["name"].as_str().unwrap_or_default()),
            })
        }
        _ => return Ok(None),
    }))
}

fn strings(value: &Value) -> Result<Vec<&str>, Malformed> {
    value
        .as_array()
        .ok_or(Malformed("no list"))?
        .iter()
        .map(|item| item.as_str().ok_or(Malformed("not a string")))
        .collect()
}

fn request(value: &Value, id: u64) -> Result<Request, Malformed> {
    let all = strings(&value["items"])?;
    let items: Vec<String> = all
        .iter()
        .take(clean::ITEMS_MAX)
        .map(|item| {
            if item.contains("://") {
                clean::link(item)
            } else {
                clean::file_name(item)
            }
        })
        .collect();
    let timeout = value["timeout"]
        .as_u64()
        .map(Duration::from_secs)
        .unwrap_or(REQUEST_TIMEOUT_MAX)
        .min(REQUEST_TIMEOUT_MAX);
    let icon = value["icon"]
        .as_str()
        .filter(|text| text.len() <= ICON_MAX.div_ceil(3) * 4)
        .and_then(|text| base64::engine::general_purpose::STANDARD.decode(text).ok())
        .filter(|bytes| !bytes.is_empty() && bytes.len() <= ICON_MAX);
    Ok(Request {
        id,
        sender: clean::name(value["sender"].as_str().unwrap_or_default()),
        more: all.len().saturating_sub(items.len()),
        items,
        timeout,
        icon,
    })
}

/// The answer to request `id`, one line for the receiver's standard input.
pub fn answer(id: u64, accept: bool) -> String {
    format!("{{\"id\":{id},\"accept\":{accept}}}\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_documented_events_are_read() {
        let read = |line: &str| parse(line).ok().flatten();
        assert_eq!(read(r#"{"event":"ready"}"#), Some(Event::Ready));
        assert_eq!(
            read(r#"{"event":"withdrawn","id":7}"#),
            Some(Event::Withdrawn { id: 7 })
        );
        assert_eq!(
            read(r#"{"event":"received","id":7,"paths":["/home/u/T/photo.jpg"]}"#),
            Some(Event::Received {
                id: 7,
                paths: vec![PathBuf::from("/home/u/T/photo.jpg")]
            })
        );
        assert_eq!(
            read(r#"{"event":"urls","id":8,"urls":["https://example.org/a\u0007"]}"#),
            Some(Event::Urls {
                id: 8,
                urls: vec!["https://example.org/a".into()]
            })
        );
        assert_eq!(
            read(r#"{"event":"failed","id":9,"reason":"timed out"}"#),
            Some(Event::Failed {
                id: 9,
                reason: "timed out".into()
            })
        );
        assert_eq!(
            read(
                r#"{"event":"receiver","id":"0123456789ab","name":"Example iPhone","address":"[fe80::1%4]:8770"}"#
            ),
            Some(Event::Receiver(Device {
                id: "0123456789ab".into(),
                name: "Example iPhone".into()
            }))
        );
    }

    #[test]
    fn a_request_is_cleaned_bounded_and_its_preview_decoded() {
        let line = r#"{"event":"request","id":7,"sender":"Jane\u202e's iPhone","items":["../x/photo.jpg","https://example.org"],"timeout":15,"icon":"Zm9v","extra":1}"#;
        let Ok(Some(Event::Request(request))) = parse(line) else {
            panic!("not a request");
        };
        assert_eq!(request.id, 7);
        assert_eq!(request.sender, "Jane's iPhone");
        assert_eq!(request.items, ["photo.jpg", "https://example.org"]);
        assert_eq!(request.more, 0);
        assert_eq!(request.timeout, Duration::from_secs(15));
        assert_eq!(request.icon.as_deref(), Some(&b"foo"[..]));
    }

    #[test]
    fn a_requests_odd_parts_are_dropped_not_trusted() {
        let items: Vec<String> = (0..80).map(|n| format!("\"f{n}.jpg\"")).collect();
        let line = format!(
            r#"{{"event":"request","id":1,"items":[{}],"timeout":99999,"icon":"not base64!"}}"#,
            items.join(",")
        );
        let Ok(Some(Event::Request(request))) = parse(&line) else {
            panic!("not a request");
        };
        assert_eq!(request.items.len(), clean::ITEMS_MAX);
        assert_eq!(request.more, 30);
        assert_eq!(request.timeout, REQUEST_TIMEOUT_MAX);
        assert_eq!(request.icon, None);
        assert_eq!(request.sender, "");
        let big = "A".repeat(ICON_MAX * 2);
        let line = format!(r#"{{"event":"request","id":1,"items":[],"icon":"{big}"}}"#);
        let Ok(Some(Event::Request(request))) = parse(&line) else {
            panic!("not a request");
        };
        assert_eq!(request.icon, None);
    }

    #[test]
    fn malformed_lines_are_errors_and_unknown_events_ignored() {
        for line in [
            "",
            "not json",
            "[]",
            r#"{"id":1}"#,
            r#"{"event":"withdrawn"}"#,
            r#"{"event":"withdrawn","id":-1}"#,
            r#"{"event":"received","id":1,"paths":"x"}"#,
            r#"{"event":"request","id":1}"#,
            r#"{"event":"receiver","id":""}"#,
            r#"{"event":"receiver","id":"a\nb"}"#,
        ] {
            assert!(parse(line).is_err(), "{line}");
        }
        assert_eq!(parse(r#"{"event":"discovered","id":1}"#), Ok(None));
    }

    #[test]
    fn an_answer_is_one_line_of_owlys_shape() {
        assert_eq!(answer(7, true), "{\"id\":7,\"accept\":true}\n");
        assert_eq!(answer(0, false), "{\"id\":0,\"accept\":false}\n");
    }
}
