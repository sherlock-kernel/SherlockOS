//! The desktop's folder chooser (xdg-desktop-portal's `FileChooser`, its GTK backend in
//! SherlockOS), as « Ajouter un jeu » asks it for a file (lot G-10): one folder, or one file
//! (« Tester un fichier suspect », lot L-18), the answer listened to before the question is
//! asked.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use iced::futures::StreamExt as _;
use zbus::zvariant::{OwnedValue, Value};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const FILE_CHOOSER: &str = "org.freedesktop.portal.FileChooser";
const REQUEST: &str = "org.freedesktop.portal.Request";

/// Asks the portal for one folder, titled `title`, opened on `start`; `None` when the user
/// cancels.
pub async fn folder(title: String, start: PathBuf) -> Result<Option<PathBuf>, String> {
    ask(title, start, true).await
}

/// Asks the portal for one file, as `folder` does.
pub async fn file(title: String, start: PathBuf) -> Result<Option<PathBuf>, String> {
    ask(title, start, false).await
}

async fn ask(title: String, start: PathBuf, directory: bool) -> Result<Option<PathBuf>, String> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let failed = |e: zbus::Error| e.to_string();
    let bus = zbus::Connection::session().await.map_err(failed)?;
    let token = format!(
        "sherlockos_lab_{}_{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    );
    let sender = bus
        .unique_name()
        .map(|n| n.trim_start_matches(':').replace('.', "_"))
        .ok_or("no name on the bus")?;
    let request = format!("{PORTAL_PATH}/request/{sender}/{token}");
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(REQUEST)
        .and_then(|r| r.member("Response"))
        .and_then(|r| r.path(request.as_str()))
        .map_err(failed)?
        .build();
    let mut answers = zbus::MessageStream::for_match_rule(rule, &bus, Some(1))
        .await
        .map_err(failed)?;
    // The portal wants the folder to open on as bytes ending in a zero.
    let mut start = start.into_os_string().into_encoded_bytes();
    start.push(0);
    let mut options: HashMap<&str, Value<'_>> = HashMap::new();
    options.insert("handle_token", Value::from(token.as_str()));
    options.insert("modal", Value::from(true));
    options.insert("directory", Value::from(directory));
    options.insert("current_folder", Value::from(start));
    bus.call_method(
        Some(PORTAL),
        PORTAL_PATH,
        Some(FILE_CHOOSER),
        "OpenFile",
        &("", title.as_str(), options),
    )
    .await
    .map_err(failed)?;
    let answer = answers.next().await.ok_or("no answer")?.map_err(failed)?;
    let (response, results): (u32, HashMap<String, OwnedValue>) =
        answer.body().deserialize().map_err(failed)?;
    if response != 0 {
        return Ok(None);
    }
    let uris: Vec<String> = results
        .get("uris")
        .and_then(|v| v.try_clone().ok())
        .and_then(|v| Vec::<String>::try_from(v).ok())
        .unwrap_or_default();
    Ok(uris.first().and_then(|uri| file_path(uri)))
}

/// The path of a local `file://` URI, its escapes decoded.
pub fn file_path(uri: &str) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt as _;
    let rest = uri.strip_prefix("file://")?;
    let path = rest.strip_prefix("localhost").unwrap_or(rest);
    if !path.starts_with('/') {
        return None;
    }
    let mut bytes = Vec::with_capacity(path.len());
    let mut chars = path.bytes();
    while let Some(b) = chars.next() {
        if b == b'%' {
            let high = char::from(chars.next()?).to_digit(16)?;
            let low = char::from(chars.next()?).to_digit(16)?;
            bytes.push(u8::try_from(high * 16 + low).ok()?);
        } else {
            bytes.push(b);
        }
    }
    (!bytes.contains(&0)).then(|| PathBuf::from(std::ffi::OsString::from_vec(bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_uris_only_their_escapes_decoded() {
        assert_eq!(
            file_path("file:///home/x/Mes%20projets"),
            Some(PathBuf::from("/home/x/Mes projets"))
        );
        assert_eq!(
            file_path("file://localhost/a/%C3%A9t%C3%A9"),
            Some(PathBuf::from("/a/été"))
        );
        for bad in [
            "https://x/a",
            "file://host/a",
            "file:///a%2",
            "file:///a%00b",
            "/a",
        ] {
            assert_eq!(file_path(bad), None, "{bad}");
        }
    }
}
