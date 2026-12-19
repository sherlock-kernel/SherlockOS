//! « Compte Apple » on « Appareils Apple » (lot IC-05, ADR 0077, `docs/icloud.md`): Control
//! Room's view of `sherlockos-icloud` on the session bus (`org.sherlockos.ICloud1`). It reads the
//! account's properties, each call in a task with a time limit, and sends the form's Apple ID and
//! password, the code, the text message asked, « Réessayer », « Demander l'approbation sur
//! l'iPhone » (ADP's, lot IC-10) and « Se déconnecter ». The service
//! talks to Apple; nothing here does. The password is emptied from the form once sent.

use std::collections::HashMap;
use std::time::Duration;

use iced::Task;
use zbus::zvariant::OwnedValue;
use zeroize::Zeroize;

/// The service on the session bus.
const NAME: &str = "org.sherlockos.ICloud1";
const PATH: &str = "/org/sherlockos/ICloud1";
/// Its calendars and contacts, with the app-specific password (lot IC-11).
const DAV: &str = "org.sherlockos.ICloud1.Dav";

/// Longest wait for a call.
const TIMEOUT: Duration = Duration::from_secs(5);

/// The digits of a code.
pub const CODE_LENGTH: usize = 6;

/// What the service says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Read {
    /// `signed-out`, `signing-in`, `needs-code`, `ready`, `offline`, `needs-password`, `blocked`,
    /// `approving` (ADP's approval awaited, lot IC-10).
    pub state: String,
    pub apple_id: String,
    pub name: String,
    /// `icloud::Error::id`, empty for none.
    pub error: String,
    pub phones: Vec<(u32, String)>,
    /// `device`, `sms:<id>` or empty.
    pub code_sent: String,
    pub kept: bool,
}

impl Read {
    /// The number the text message went to, as Apple hides it.
    pub fn sms_number(&self) -> Option<&str> {
        let id: u32 = self.code_sent.strip_prefix("sms:")?.parse().ok()?;
        self.phones
            .iter()
            .find(|(phone, _)| *phone == id)
            .map(|(_, number)| number.as_str())
    }

    /// The phone the awaited code came to, 0 for a trusted device's.
    pub fn sms_phone(&self) -> u32 {
        self.code_sent
            .strip_prefix("sms:")
            .and_then(|id| id.parse().ok())
            .unwrap_or(0)
    }

    /// Signed in, whatever iCloud allows: « Se déconnecter » is offered.
    pub fn signed_in(&self) -> bool {
        matches!(
            self.state.as_str(),
            "ready" | "offline" | "needs-password" | "blocked" | "approving"
        )
    }
}

/// What the service says of calendars and contacts (lot IC-11).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Calendars {
    /// `off`, `connecting`, `ready`, `offline`.
    pub state: String,
    /// `wrong-password`, `revoked`, `refused`, `offline`, `unexpected`; empty for none.
    pub error: String,
    /// The calendars' names and colours.
    pub calendars: Vec<(String, String)>,
    /// How many contacts (lot IC-12).
    pub contacts: u32,
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// Read again: the page opens, or a tick while it is shown.
    Tick,
    Read(Option<Read>),
    AppleId(String),
    Password(String),
    SignIn,
    Code(String),
    SendCode,
    Sms(u32),
    Retry,
    /// « Demander l'approbation sur l'iPhone » (lot IC-10).
    Approve,
    /// « Se déconnecter » asked: the confirmation shows.
    AskSignOut,
    /// The confirmation, or « Annuler » (`false`).
    SignOut(bool),
    /// « Annuler » while a code is awaited: the sign-in is dropped.
    Cancel,
    /// A call ended.
    Done,
    /// Calendars and contacts read (lot IC-11).
    Calendars(Option<Calendars>),
    /// The app-specific password typed or pasted.
    AppPassword(String),
    /// « Créer un mot de passe pour app »: Apple's page in the browser.
    CreateAppPassword,
    /// « Connecter ».
    ConnectCalendars,
    /// « Déconnecter ».
    DisconnectCalendars,
}

/// The card's state.
#[derive(Debug, Default)]
pub struct Icloud {
    /// `None` while the service does not answer.
    pub read: Option<Read>,
    /// A read came back, the service's or nothing: before, the bus may still be starting it.
    pub answered: bool,
    pub apple_id: String,
    pub password: String,
    pub code: String,
    /// « Se déconnecter » waits for its confirmation.
    pub asking_sign_out: bool,
    /// A call was sent and its answer is not read yet: the buttons wait.
    pub sent: bool,
    /// The buttons « SMS au •• 42 », one per number Apple gave.
    pub sms_labels: Vec<(u32, String)>,
    /// Calendars and contacts, `None` while the service does not say (lot IC-11).
    pub calendars: Option<Calendars>,
    /// The app-specific password in its field, emptied once sent.
    pub app_password: String,
}

impl Icloud {
    /// « Connecter » can be pressed: something that looks like an app-specific password, and
    /// no connection under way.
    pub fn calendars_ready(&self) -> bool {
        let letters = self
            .app_password
            .chars()
            .filter(char::is_ascii_alphabetic)
            .count();
        letters == 16 && self.calendars.as_ref().is_some_and(|c| c.state == "off")
    }

    /// The form can be sent: an Apple ID with an « @ » (or the account's own), a password.
    pub fn ready(&self) -> bool {
        let state = self.read.as_ref().map(|r| r.state.as_str());
        let id = match state {
            Some("needs-password") => true,
            _ => self.apple_id.trim().contains('@'),
        };
        id && !self.password.is_empty() && !self.sent && state.is_some_and(|s| s != "signing-in")
    }

    pub fn update(&mut self, message: Msg) -> Task<Msg> {
        match message {
            Msg::Tick | Msg::Done => Task::batch([
                Task::perform(read(), Msg::Read),
                Task::perform(read_calendars(), Msg::Calendars),
            ]),
            Msg::Calendars(calendars) => {
                if calendars.as_ref().is_some_and(|c| c.state != "off") {
                    self.app_password.zeroize();
                }
                self.calendars = calendars;
                Task::none()
            }
            Msg::AppPassword(mut typed) => {
                self.app_password.zeroize();
                if typed.chars().count() <= 64 {
                    self.app_password = typed.chars().filter(|c| !c.is_control()).collect();
                }
                typed.zeroize();
                Task::none()
            }
            Msg::CreateAppPassword => {
                crate::about::launch(
                    "xdg-open".into(),
                    vec![sherlock_ui::icloud::APP_PASSWORDS_PAGE.into()],
                );
                Task::none()
            }
            Msg::ConnectCalendars => {
                if !self.calendars_ready() {
                    return Task::none();
                }
                let password = std::mem::take(&mut self.app_password);
                if let Some(calendars) = self.calendars.as_mut() {
                    // Shown at once; the service says the rest.
                    calendars.state = "connecting".to_owned();
                    calendars.error.clear();
                }
                Task::perform(call(Call::Connect(password)), |()| Msg::Done)
            }
            Msg::DisconnectCalendars => Task::perform(call(Call::Disconnect), |()| Msg::Done),
            Msg::Read(read) => {
                self.answered = true;
                if let Some(read) = &read {
                    if read.state != "needs-code" {
                        self.code.clear();
                    }
                    if read.state == "ready" {
                        self.password.zeroize();
                    }
                    if read.signed_in() {
                        self.apple_id.clone_from(&read.apple_id);
                    }
                    if read.state != "ready" {
                        self.asking_sign_out &= read.signed_in();
                    }
                }
                self.sent = false;
                self.sms_labels = read
                    .iter()
                    .flat_map(|r| r.phones.iter())
                    .map(|(id, number)| (*id, sherlock_ui::icloud::sms_to(number)))
                    .collect();
                self.read = read;
                Task::none()
            }
            Msg::AppleId(id) => {
                self.apple_id = id.chars().filter(|c| !c.is_control()).take(254).collect();
                Task::none()
            }
            Msg::Password(mut password) => {
                self.password.zeroize();
                if password.len() <= 1024 {
                    self.password = std::mem::take(&mut password);
                }
                password.zeroize();
                Task::none()
            }
            Msg::SignIn => {
                if !self.ready() {
                    return Task::none();
                }
                let apple_id = match self.read.as_ref().filter(|r| r.state == "needs-password") {
                    Some(read) => read.apple_id.clone(),
                    None => self.apple_id.trim().to_owned(),
                };
                let password = std::mem::take(&mut self.password);
                self.sent = true;
                Task::perform(sign_in(apple_id, password), |()| Msg::Done)
            }
            Msg::Code(code) => {
                self.code = code
                    .chars()
                    .filter(char::is_ascii_digit)
                    .take(CODE_LENGTH)
                    .collect();
                // The sixth digit sends it, as on Apple's devices.
                match self.code.len() == CODE_LENGTH {
                    true => self.update(Msg::SendCode),
                    false => Task::none(),
                }
            }
            Msg::SendCode => {
                if self.code.len() != CODE_LENGTH || self.sent {
                    return Task::none();
                }
                let phone = self.read.as_ref().map_or(0, Read::sms_phone);
                let code = std::mem::take(&mut self.code);
                self.sent = true;
                Task::perform(call(Call::Code(code, phone)), |()| Msg::Done)
            }
            Msg::Sms(phone) => {
                self.code.clear();
                Task::perform(call(Call::Sms(phone)), |()| Msg::Done)
            }
            Msg::Retry => {
                self.sent = true;
                Task::perform(call(Call::Retry), |()| Msg::Done)
            }
            Msg::Approve => {
                let adp = self
                    .read
                    .as_ref()
                    .is_some_and(|r| r.state == "blocked" && sherlock_ui::icloud::is_adp(&r.error));
                if !adp || self.sent {
                    return Task::none();
                }
                self.sent = true;
                Task::perform(call(Call::Approve), |()| Msg::Done)
            }
            Msg::AskSignOut => {
                self.asking_sign_out = true;
                Task::none()
            }
            Msg::SignOut(false) => {
                self.asking_sign_out = false;
                Task::none()
            }
            Msg::SignOut(true) | Msg::Cancel => {
                self.asking_sign_out = false;
                self.password.zeroize();
                self.code.clear();
                Task::perform(call(Call::SignOut), |()| Msg::Done)
            }
        }
    }
}

/// The session bus, with the time limit.
async fn bus() -> zbus::Result<zbus::Connection> {
    zbus::connection::Builder::session()?
        .method_timeout(TIMEOUT)
        .build()
        .await
}

/// The service's properties, when it runs: never started from here.
async fn read() -> Option<Read> {
    let bus = bus().await.ok()?;
    let dbus = zbus::fdo::DBusProxy::new(&bus).await.ok()?;
    let name = zbus::names::BusName::try_from(NAME).ok()?;
    // Started by the bus when it does not run yet (`session/org.sherlockos.ICloud1.service`): a
    // session older than the update that brought it, or one where it gave up.
    if let Ok(known) = zbus::names::WellKnownName::try_from(NAME) {
        let _ = dbus.start_service_by_name(known, 0).await;
    }
    if !dbus.name_has_owner(name).await.ok()? {
        return None;
    }
    let reply = bus
        .call_method(
            Some(NAME),
            PATH,
            Some("org.freedesktop.DBus.Properties"),
            "GetAll",
            &(NAME,),
        )
        .await
        .ok()?;
    let all: HashMap<String, OwnedValue> = reply.body().deserialize().ok()?;
    Some(from_properties(&all))
}

/// Calendars and contacts, when the service serves them.
async fn read_calendars() -> Option<Calendars> {
    let bus = bus().await.ok()?;
    let reply = bus
        .call_method(
            Some(NAME),
            PATH,
            Some("org.freedesktop.DBus.Properties"),
            "GetAll",
            &(DAV,),
        )
        .await
        .ok()?;
    let all: HashMap<String, OwnedValue> = reply.body().deserialize().ok()?;
    let listed = bus
        .call_method(Some(NAME), PATH, Some(DAV), "Calendars", &())
        .await
        .ok()?;
    let calendars: Vec<(String, String, String)> = listed.body().deserialize().ok()?;
    Some(calendars_from(&all, calendars))
}

/// The calendars' properties and list, bounded.
pub fn calendars_from(
    all: &HashMap<String, OwnedValue>,
    calendars: Vec<(String, String, String)>,
) -> Calendars {
    let text = |key: &str| {
        all.get(key)
            .and_then(|v| String::try_from(v.clone()).ok())
            .map(|s| s.chars().take(64).collect())
            .unwrap_or_default()
    };
    Calendars {
        state: text("State"),
        error: text("Error"),
        calendars: calendars
            .into_iter()
            .take(200)
            .map(|(_, name, color)| {
                (
                    name.chars().take(128).collect(),
                    color.chars().take(9).collect(),
                )
            })
            .collect(),
        contacts: all
            .get("ContactCount")
            .and_then(|v| u32::try_from(v.clone()).ok())
            .unwrap_or(0),
    }
}

/// The properties read, bounded: a property missing or of another type is empty.
pub fn from_properties(all: &HashMap<String, OwnedValue>) -> Read {
    let text = |key: &str| {
        all.get(key)
            .and_then(|v| String::try_from(v.clone()).ok())
            .map(|s| s.chars().take(256).collect())
            .unwrap_or_default()
    };
    let phones = all
        .get("Phones")
        .and_then(|v| Vec::<(u32, String)>::try_from(v.clone()).ok())
        .unwrap_or_default()
        .into_iter()
        .take(10)
        .map(|(id, number)| (id, number.chars().take(32).collect()))
        .collect();
    Read {
        state: text("State"),
        apple_id: text("AppleId"),
        name: text("Name"),
        error: text("Error"),
        phones,
        code_sent: text("CodeSent"),
        kept: all
            .get("Kept")
            .and_then(|v| bool::try_from(v.clone()).ok())
            .unwrap_or(false),
    }
}

/// `SignIn(apple_id, password)`; the password is emptied once sent.
async fn sign_in(apple_id: String, mut password: String) {
    let called = async {
        let bus = bus().await?;
        bus.call_method(
            Some(NAME),
            PATH,
            Some(NAME),
            "SignIn",
            &(apple_id.as_str(), password.as_str()),
        )
        .await?;
        zbus::Result::Ok(())
    };
    let result = called.await;
    password.zeroize();
    if let Err(error) = result {
        tracing::warn!(%error, "the iCloud service: SignIn");
    }
}

enum Call {
    /// The app-specific password, emptied once sent.
    Connect(String),
    Disconnect,
    Code(String, u32),
    Sms(u32),
    Retry,
    Approve,
    SignOut,
}

/// A call to the service; a failure is only logged: the next read shows the state.
async fn call(call: Call) {
    let called = async {
        let bus = bus().await?;
        match &call {
            Call::Connect(password) => {
                bus.call_method(
                    Some(NAME),
                    PATH,
                    Some(DAV),
                    "Connect",
                    &(password.as_str(),),
                )
                .await?
            }
            Call::Disconnect => {
                bus.call_method(Some(NAME), PATH, Some(DAV), "Disconnect", &())
                    .await?
            }
            Call::Code(code, phone) => {
                bus.call_method(
                    Some(NAME),
                    PATH,
                    Some(NAME),
                    "SendCode",
                    &(code.as_str(), *phone),
                )
                .await?
            }
            Call::Sms(phone) => {
                bus.call_method(Some(NAME), PATH, Some(NAME), "SendSms", &(*phone,))
                    .await?
            }
            Call::Retry => {
                bus.call_method(Some(NAME), PATH, Some(NAME), "Retry", &())
                    .await?
            }
            Call::Approve => {
                bus.call_method(Some(NAME), PATH, Some(NAME), "Approve", &())
                    .await?
            }
            Call::SignOut => {
                bus.call_method(Some(NAME), PATH, Some(NAME), "SignOut", &())
                    .await?
            }
        };
        zbus::Result::Ok(())
    };
    let result = called.await;
    if let Call::Connect(mut password) = call {
        password.zeroize();
    }
    if let Err(error) = result {
        tracing::warn!(%error, "the iCloud service");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(state: &str) -> Icloud {
        Icloud {
            read: Some(Read {
                state: state.to_owned(),
                ..Read::default()
            }),
            ..Icloud::default()
        }
    }

    #[test]
    fn the_form_waits_for_an_apple_id_and_a_password() {
        let mut icloud = with("signed-out");
        assert!(!icloud.ready());
        let _ = icloud.update(Msg::AppleId("ada@example.org".to_owned()));
        assert!(!icloud.ready());
        let _ = icloud.update(Msg::Password("secret".to_owned()));
        assert!(icloud.ready());
        // Sent: the password leaves the form.
        let _ = icloud.update(Msg::SignIn);
        assert!(icloud.password.is_empty() && icloud.sent && !icloud.ready());
        // Without the service, nothing is sent.
        let mut gone = Icloud::default();
        let _ = gone.update(Msg::AppleId("ada@example.org".to_owned()));
        let _ = gone.update(Msg::Password("secret".to_owned()));
        assert!(!gone.ready());
    }

    #[test]
    fn the_session_ended_asks_the_password_alone() {
        let mut icloud = with("needs-password");
        let _ = icloud.update(Msg::Password("secret".to_owned()));
        assert!(icloud.ready());
    }

    #[test]
    fn the_code_keeps_six_digits_and_the_sixth_sends_it() {
        let mut icloud = with("needs-code");
        let _ = icloud.update(Msg::Code("12a 3".to_owned()));
        assert_eq!(icloud.code, "123");
        assert!(!icloud.sent);
        let _ = icloud.update(Msg::Code("1234567".to_owned()));
        assert!(icloud.sent && icloud.code.is_empty());
    }

    #[test]
    fn the_text_message_s_number_is_found() {
        let read = Read {
            phones: vec![(1, "•• 12".to_owned()), (3, "•• 42".to_owned())],
            code_sent: "sms:3".to_owned(),
            ..Read::default()
        };
        assert_eq!(read.sms_number(), Some("•• 42"));
        assert_eq!(read.sms_phone(), 3);
        let device = Read {
            code_sent: "device".to_owned(),
            ..read
        };
        assert_eq!((device.sms_number(), device.sms_phone()), (None, 0));
    }

    #[test]
    fn connect_waits_for_sixteen_letters_and_empties_the_field() {
        let mut icloud = with("ready");
        let _ = icloud.update(Msg::Calendars(Some(Calendars {
            state: "off".to_owned(),
            ..Calendars::default()
        })));
        let _ = icloud.update(Msg::AppPassword("abcd-efgh-ijkl".to_owned()));
        assert!(!icloud.calendars_ready());
        let _ = icloud.update(Msg::AppPassword("abcd-efgh-ijkl-mnop".to_owned()));
        assert!(icloud.calendars_ready());
        let _ = icloud.update(Msg::ConnectCalendars);
        assert!(icloud.app_password.is_empty());
        assert_eq!(icloud.calendars.as_ref().unwrap().state, "connecting");
        assert!(!icloud.calendars_ready());
        // Connected: a password typed meanwhile is dropped.
        let _ = icloud.update(Msg::AppPassword("abcd-efgh-ijkl-mnop".to_owned()));
        let _ = icloud.update(Msg::Calendars(Some(Calendars {
            state: "ready".to_owned(),
            ..Calendars::default()
        })));
        assert!(icloud.app_password.is_empty());
    }

    #[test]
    fn the_approval_is_asked_only_while_adp_blocks_and_once() {
        let mut icloud = with("ready");
        let _ = icloud.update(Msg::Approve);
        assert!(!icloud.sent);
        for error in ["adp", "adp-denied", "adp-expired"] {
            let mut icloud = Icloud {
                read: Some(Read {
                    state: "blocked".to_owned(),
                    error: error.to_owned(),
                    ..Read::default()
                }),
                ..Icloud::default()
            };
            let _ = icloud.update(Msg::Approve);
            assert!(icloud.sent, "{error}");
        }
        let mut web = Icloud {
            read: Some(Read {
                state: "blocked".to_owned(),
                error: "web-access-off".to_owned(),
                ..Read::default()
            }),
            ..Icloud::default()
        };
        let _ = web.update(Msg::Approve);
        assert!(!web.sent);
        // Awaited, the account is still signed in: « Se déconnecter » stays.
        assert!(with("approving").read.unwrap().signed_in());
    }

    #[test]
    fn properties_of_another_type_are_left_empty() {
        let mut all = HashMap::new();
        all.insert("State".to_owned(), OwnedValue::from(7u32));
        all.insert(
            "AppleId".to_owned(),
            OwnedValue::try_from(zbus::zvariant::Value::from("a".repeat(1000))).unwrap(),
        );
        let read = from_properties(&all);
        assert_eq!(read.state, "");
        assert_eq!(read.apple_id.len(), 256);
    }
}
