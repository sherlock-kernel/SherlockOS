//! `org.freedesktop.impl.portal.Account` (lot UX-07b): the question `xdg-desktop-portal` asks
//! when an application wants to know who the user is (`GetUserInformation`): the login name,
//! the full name and the picture. GTK's backend drew it in a GTK dialog; it is now the access
//! sheet (`sherlock-portal --ask`, `asker.rs`), which says who asks, what would be told and
//! why the application says it asks.
//!
//! Who the user is comes from AccountsService, where Control Room writes the full name and
//! the picture, and it is read before anything is asked: the sheet shows what would be told.
//! Nothing is told unless the sheet said `allow`. A sheet that cannot show, or a user that
//! cannot be read, hands the call to GTK's backend, which stays installed.

use std::{
    path::{Path, PathBuf},
    process::{Child, Command},
    sync::{Arc, Mutex},
};

use sherlock_ui::access::Kind;
use zbus::{
    Connection,
    zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value},
};

use crate::access::{self, CANCELLED, FAILED, Options, Request, RequestObject, SUCCESS};

pub const INTERFACE: &str = "org.freedesktop.impl.portal.Account";

const ACCOUNTS: &str = "org.freedesktop.Accounts";
const ACCOUNTS_PATH: &str = "/org/freedesktop/Accounts";
const USER: &str = "org.freedesktop.Accounts.User";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

/// Who the session's user is, as an application is told.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct User {
    /// The login name.
    pub id: String,
    /// The full name; empty when the account has none.
    pub name: String,
    /// The picture's file; `None` without one.
    pub image: Option<PathBuf>,
}

impl User {
    /// How the sheet names who the application is told: the full name and the login name,
    /// or the login name alone.
    pub fn shown(&self) -> String {
        match self.name.is_empty() || self.name == self.id {
            true => self.id.clone(),
            false => format!("{} ({})", self.name, self.id),
        }
    }

    /// What the portal answers: `id`, `name` (the login name when the account has no full
    /// name), and `image`, a `file://` address, when the account has a picture.
    pub fn results(&self) -> Options {
        let name = match self.name.is_empty() {
            true => &self.id,
            false => &self.name,
        };
        let mut results = Options::new();
        let mut put = |key: &str, text: &str| {
            if let Ok(value) = OwnedValue::try_from(Value::from(text)) {
                results.insert(key.to_owned(), value);
            }
        };
        put("id", &self.id);
        put("name", name);
        if let Some(image) = &self.image {
            put("image", &file_uri(image));
        }
        results
    }
}

/// The `file://` address of `path`: every byte but letters, digits, `-`, `.`, `_`, `~` and
/// `/` is written `%XX`.
pub fn file_uri(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt as _;
    let mut uri = String::from("file://");
    for &byte in path.as_os_str().as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                uri.push(char::from(byte));
            }
            _ => uri.push_str(&format!("%{byte:02X}")),
        }
    }
    uri
}

/// The user this program runs as.
fn uid() -> Option<u32> {
    use std::os::unix::fs::MetadataExt as _;
    std::fs::metadata("/proc/self").ok().map(|own| own.uid())
}

async fn property(bus: &Connection, user: &OwnedObjectPath, name: &str) -> zbus::Result<String> {
    let reply = bus
        .call_method(
            Some(ACCOUNTS),
            user.as_str(),
            Some(PROPERTIES),
            "Get",
            &(USER, name),
        )
        .await?;
    let value: OwnedValue = reply.body().deserialize()?;
    Ok(String::try_from(value)?)
}

/// The user of number `uid`, as AccountsService on `bus` knows it. The picture is told only
/// when its file is there.
pub async fn user(bus: &Connection, uid: u32) -> zbus::Result<User> {
    let reply = bus
        .call_method(
            Some(ACCOUNTS),
            ACCOUNTS_PATH,
            Some(ACCOUNTS),
            "FindUserById",
            &(i64::from(uid),),
        )
        .await?;
    let path: OwnedObjectPath = reply.body().deserialize()?;
    let id = property(bus, &path, "UserName").await?;
    if id.is_empty() {
        return Err(zbus::Error::Failure(String::from("a user without a name")));
    }
    let name = property(bus, &path, "RealName").await.unwrap_or_default();
    let image = property(bus, &path, "IconFile")
        .await
        .ok()
        .map(PathBuf::from)
        .filter(|file| file.is_absolute() && file.is_file());
    Ok(User { id, name, image })
}

/// The backend: each question in a sheet of its own.
pub struct Account {
    /// The program that draws the sheet: this one, with `--ask`.
    sheet: PathBuf,
    /// The backend that takes what the sheet cannot ask.
    fallback: Option<String>,
    /// The bus AccountsService is on; `None`: the system bus, reached when a question comes.
    accounts: Option<Connection>,
}

impl Account {
    pub fn new(sheet: impl Into<PathBuf>, fallback: Option<&str>) -> Self {
        Self {
            sheet: sheet.into(),
            fallback: fallback.map(str::to_owned),
            accounts: None,
        }
    }

    /// The same, with AccountsService looked for on `bus`: the tests' private bus.
    #[must_use]
    pub fn on(mut self, bus: Connection) -> Self {
        self.accounts = Some(bus);
        self
    }

    async fn user(&self) -> zbus::Result<User> {
        let uid = uid().ok_or_else(|| zbus::Error::Failure(String::from("no user number")))?;
        match &self.accounts {
            Some(bus) => user(bus, uid).await,
            None => user(&Connection::system().await?, uid).await,
        }
    }

    /// The same call to GTK's backend, its request closed with ours.
    async fn hand_over(
        &self,
        path: &OwnedObjectPath,
        app_id: &str,
        window: &str,
        options: Options,
        bus: &Connection,
    ) -> (u32, Options) {
        let Some(fallback) = &self.fallback else {
            return (FAILED, Options::new());
        };
        tracing::info!(fallback, "account question handed to GTK's backend");
        let object = RequestObject {
            slot: Arc::default(),
            closed: Arc::default(),
            fallback: Some(fallback.clone()),
        };
        let _ = bus.object_server().at(path, object).await;
        let reply = bus
            .call_method(
                Some(fallback.as_str()),
                crate::OBJECT_PATH,
                Some(INTERFACE),
                "GetUserInformation",
                &(path, app_id, window, options),
            )
            .await;
        let _ = bus.object_server().remove::<RequestObject, _>(path).await;
        match reply.and_then(|r| r.body().deserialize::<(u32, Options)>()) {
            Ok(answer) => answer,
            Err(err) => {
                tracing::warn!("account: GTK's backend failed too: {err}");
                (FAILED, Options::new())
            }
        }
    }
}

#[zbus::interface(name = "org.freedesktop.impl.portal.Account")]
impl Account {
    async fn get_user_information(
        &self,
        handle: ObjectPath<'_>,
        app_id: String,
        window: String,
        options: Options,
        #[zbus(connection)] bus: &Connection,
    ) -> (u32, Options) {
        let path = OwnedObjectPath::from(handle.clone());
        tracing::info!(app_id, "account information asked");
        // Who would be told, before anything is asked: the sheet shows it.
        let user = match self.user().await {
            Ok(user) => user,
            Err(err) => {
                tracing::warn!("account: the user is not read: {err}");
                return self.hand_over(&path, &app_id, &window, options, bus).await;
            }
        };
        let request = Request {
            app_id: app_id.clone(),
            kind: Some(Kind::Account),
            subtitle: user.shown(),
            // Why the application says it asks, in its own words.
            body: access::text(&options, "reason"),
            ..Request::default()
        };
        let slot: Arc<Mutex<Option<Child>>> = Arc::default();
        let object = RequestObject {
            slot: Arc::clone(&slot),
            closed: Arc::default(),
            fallback: None,
        };
        let closed = Arc::clone(&object.closed);
        if let Err(err) = bus.object_server().at(&path, object).await {
            tracing::warn!("account request {path}: {err}");
        }
        let mut command = Command::new(&self.sheet);
        command.arg("--ask");
        let outcome = blocking::unblock(move || access::ask_with(command, &request, &slot)).await;
        let _ = bus.object_server().remove::<RequestObject, _>(&path).await;
        if *access::lock(&closed) {
            return (CANCELLED, Options::new());
        }
        match outcome {
            Ok(true) => {
                tracing::info!(app_id, "account information told");
                (SUCCESS, user.results())
            }
            Ok(false) => {
                tracing::info!(app_id, "account information refused");
                (CANCELLED, Options::new())
            }
            Err(err) => {
                tracing::warn!("account: {err}");
                self.hand_over(&path, &app_id, &window, options, bus).await
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told<'a>(results: &'a Options, key: &str) -> Option<&'a str> {
        results
            .get(key)
            .and_then(|value| <&str>::try_from(value).ok())
    }

    #[test]
    fn the_sheet_names_who_is_told_and_the_answer_holds_the_three_fields() {
        let camille = User {
            id: String::from("camille"),
            name: String::from("Camille Martin"),
            image: Some(PathBuf::from("/var/lib/AccountsService/icons/camille")),
        };
        assert_eq!(camille.shown(), "Camille Martin (camille)");
        let results = camille.results();
        assert_eq!(told(&results, "id"), Some("camille"));
        assert_eq!(told(&results, "name"), Some("Camille Martin"));
        assert_eq!(
            told(&results, "image"),
            Some("file:///var/lib/AccountsService/icons/camille")
        );
        // No full name: the login name is the name; no picture: no address at all.
        let bare = User {
            id: String::from("camille"),
            ..User::default()
        };
        assert_eq!(bare.shown(), "camille");
        let results = bare.results();
        assert_eq!(told(&results, "name"), Some("camille"));
        assert!(!results.contains_key("image"));
        // A full name that is the login name is said once.
        let same = User {
            name: String::from("camille"),
            ..bare
        };
        assert_eq!(same.shown(), "camille");
    }

    #[test]
    fn a_file_s_address_writes_what_an_address_cannot_hold() {
        assert_eq!(
            file_uri(Path::new("/home/camille/.face")),
            "file:///home/camille/.face"
        );
        assert_eq!(
            file_uri(Path::new("/home/zoé/Images/ma photo #1?.png")),
            "file:///home/zo%C3%A9/Images/ma%20photo%20%231%3F.png"
        );
    }
}
