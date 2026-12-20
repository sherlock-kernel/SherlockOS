//! A private bus for the tests, its own `dbus-daemon`, never the machine's; a fake of
//! `sherlockos-phone`'s `org.sherlockos.Phone1` on it; the window's tasks run as iced runs them.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#![allow(dead_code)]

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use iced::Task;
use iced::futures::StreamExt;
use iced_runtime::Action;
use phone_app::app::{App, Message};
use zbus::object_server::SignalEmitter;

/// A private bus, its socket in a folder of its own, killed on drop.
pub struct Bus {
    daemon: Child,
    pub address: String,
    dir: PathBuf,
    /// The connections of the fakes, closed before the daemon.
    pub served: Vec<zbus::blocking::Connection>,
}

impl Bus {
    pub fn start(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("phone-app-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("bus.conf");
        std::fs::write(
            &config,
            format!(
                "<busconfig><type>session</type><listen>unix:dir={}</listen>\
                 <auth>EXTERNAL</auth><policy context=\"default\">\
                 <allow send_destination=\"*\" eavesdrop=\"true\"/><allow eavesdrop=\"true\"/>\
                 <allow own=\"*\"/></policy></busconfig>",
                dir.display()
            ),
        )
        .unwrap();
        let mut daemon = Command::new("dbus-daemon")
            .arg(format!("--config-file={}", config.display()))
            .args(["--nofork", "--print-address"])
            .stdout(Stdio::piped())
            .spawn()
            .expect("dbus-daemon (package dbus-daemon) is needed by these tests");
        let mut address = String::new();
        let stdout = daemon.stdout.take().unwrap();
        BufReader::new(stdout).read_line(&mut address).unwrap();
        Self {
            daemon,
            address: address.trim().to_owned(),
            dir,
            served: Vec::new(),
        }
    }

    pub fn connect_blocking(&self) -> zbus::blocking::Connection {
        zbus::blocking::connection::Builder::address(self.address.as_str())
            .unwrap()
            .build()
            .unwrap()
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        self.served.clear();
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A conversation as `Conversations()` gives it.
pub type Row = (String, String, String, i64, String, bool, u32);
/// A message as `MessagesOf()` gives it.
pub type Line = (u64, i64, bool, String, String);
/// A call as `CallList()` gives it.
pub type CallRow = (String, String, String, String);

/// What the fake service holds and what it was asked, in order.
#[derive(Default)]
pub struct State {
    pub phone: String,
    pub address: String,
    pub connected: bool,
    pub parts: [String; 4],
    pub contacts_count: u32,
    pub muted: bool,
    pub audio_here: bool,
    pub conversations: Vec<Row>,
    pub messages: HashMap<String, Vec<Line>>,
    pub contacts: Vec<(String, String)>,
    pub calls: Vec<CallRow>,
    pub asked: Vec<String>,
}

/// The fake `org.sherlockos.Phone1`.
pub struct Fake(pub Arc<Mutex<State>>);

impl Fake {
    fn part(&self, index: usize) -> String {
        self.0.lock().unwrap().parts[index].clone()
    }

    fn log(&self, line: String) {
        self.0.lock().unwrap().asked.push(line);
    }
}

#[zbus::interface(name = "org.sherlockos.Phone1")]
impl Fake {
    #[zbus(property(emits_changed_signal = "false"))]
    fn phone(&self) -> String {
        self.0.lock().unwrap().phone.clone()
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn address(&self) -> String {
        self.0.lock().unwrap().address.clone()
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn connected(&self) -> bool {
        self.0.lock().unwrap().connected
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn notifications(&self) -> String {
        self.part(0)
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn messages(&self) -> String {
        self.part(1)
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn contacts(&self) -> String {
        self.part(2)
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn calls(&self) -> String {
        self.part(3)
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn contacts_count(&self) -> u32 {
        self.0.lock().unwrap().contacts_count
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn muted(&self) -> bool {
        self.0.lock().unwrap().muted
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn audio_here(&self) -> bool {
        self.0.lock().unwrap().audio_here
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn battery(&self) -> i32 {
        80
    }

    fn conversations(&self) -> Vec<Row> {
        self.0.lock().unwrap().conversations.clone()
    }

    fn messages_of(&self, key: &str) -> Vec<Line> {
        let state = self.0.lock().unwrap();
        state.messages.get(key).cloned().unwrap_or_default()
    }

    fn send(&self, number: &str, text: &str) -> zbus::fdo::Result<()> {
        if phone::number::dialable(number).is_none_or(|n| n.is_empty()) || text.is_empty() {
            return Err(zbus::fdo::Error::InvalidArgs("not a number".into()));
        }
        self.log(format!("Send {number} {text}"));
        let mut state = self.0.lock().unwrap();
        let key = phone::number::key(number);
        let id = 100 + state.asked.len() as u64;
        if !state.conversations.iter().any(|c| c.0 == key) {
            let row = (
                key.clone(),
                number.to_owned(),
                number.to_owned(),
                0,
                String::new(),
                true,
                0,
            );
            state.conversations.insert(0, row);
        }
        state.messages.entry(key).or_default().push((
            id,
            1_797_601_600,
            true,
            text.to_owned(),
            "sending".into(),
        ));
        Ok(())
    }

    fn retry(&self, id: u64) {
        self.log(format!("Retry {id}"));
    }

    fn mark_read(&self, key: &str) {
        self.log(format!("MarkRead {key}"));
        let mut state = self.0.lock().unwrap();
        if let Some(c) = state.conversations.iter_mut().find(|c| c.0 == key) {
            c.6 = 0;
        }
    }

    fn search_contacts(&self, query: &str) -> Vec<(String, String)> {
        // As the service searches: the name holding the query, or the number its digits (two
        // at least).
        let query = query.trim().to_lowercase();
        let digits = phone::number::digits(&query);
        let state = self.0.lock().unwrap();
        state
            .contacts
            .iter()
            .filter(|(name, number)| {
                query.is_empty()
                    || name.to_lowercase().contains(&query)
                    || (digits.len() >= 2 && phone::number::digits(number).contains(&digits))
            })
            .cloned()
            .collect()
    }

    fn list_contacts(&self) -> Vec<(String, Vec<String>, Vec<String>)> {
        let mut all = listed(&self.0.lock().unwrap().contacts);
        // An address, as the cards of an iPhone give them.
        if let Some(marie) = all.iter_mut().find(|(n, _, _)| n == "Marie Curie") {
            marie.2.push("marie@example.org".into());
        }
        all
    }

    fn contact_name(&self, _number: &str) -> String {
        String::new()
    }

    fn call_list(&self) -> Vec<CallRow> {
        self.0.lock().unwrap().calls.clone()
    }

    fn dial(&self, number: &str) {
        self.log(format!("Dial {number}"));
    }

    fn answer(&self, call: &str) {
        self.log(format!("Answer {call}"));
        let mut state = self.0.lock().unwrap();
        if let Some(c) = state.calls.iter_mut().find(|c| c.0 == call) {
            c.3 = "active".into();
        }
    }

    fn hangup(&self, call: &str) {
        self.log(format!("Hangup {call}"));
        self.0.lock().unwrap().calls.retain(|c| c.0 != call);
    }

    fn hangup_all(&self) {
        self.log("HangupAll".into());
    }

    fn send_tones(&self, tones: &str) {
        self.log(format!("SendTones {tones}"));
    }

    fn set_muted(&self, muted: bool) {
        self.log(format!("SetMuted {muted}"));
        self.0.lock().unwrap().muted = muted;
    }

    fn move_audio_here(&self) {
        self.log("MoveAudioHere".into());
        self.0.lock().unwrap().audio_here = true;
    }

    fn clear_all(&self) {
        self.log("ClearAll".into());
    }

    #[zbus(signal)]
    pub async fn changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

/// An iPhone connected, every part on, two conversations (one unread, with a reply that
/// failed), three contacts, no call.
pub fn iphone() -> State {
    let on = || "on".to_owned();
    let mut messages = HashMap::new();
    messages.insert(
        "612345678".to_owned(),
        vec![
            (
                1,
                1_797_590_000,
                false,
                "Tu passes ce soir ?".to_owned(),
                "received".to_owned(),
            ),
            (
                2,
                1_797_590_100,
                true,
                "Oui, vers 20 h".to_owned(),
                "sent".to_owned(),
            ),
            (
                7,
                1_797_590_200,
                true,
                "J'apporte le dessert".to_owned(),
                "failed".to_owned(),
            ),
            (
                8,
                1_797_601_000,
                false,
                "Parfait, à tout à l'heure".to_owned(),
                "received".to_owned(),
            ),
        ],
    );
    State {
        phone: "iPhone de Camille".into(),
        address: "AA:BB:CC:DD:EE:FF".into(),
        connected: true,
        parts: [on(), on(), on(), on()],
        contacts_count: 3,
        muted: false,
        audio_here: true,
        conversations: vec![
            (
                "612345678".into(),
                "+33612345678".into(),
                "Marie Curie".into(),
                1_797_601_000,
                "Parfait, à tout à l'heure".into(),
                false,
                2,
            ),
            (
                "698765432".into(),
                "+33698765432".into(),
                "Paul Langevin".into(),
                1_797_500_000,
                "Merci !".into(),
                true,
                0,
            ),
        ],
        messages,
        contacts: vec![
            ("Irène Joliot".into(), "+33 6 55 44 33 22".into()),
            ("Marie Curie".into(), "+33 6 12 34 56 78".into()),
            ("Paul Langevin".into(), "+33 6 98 76 54 32".into()),
        ],
        calls: Vec::new(),
        asked: Vec::new(),
    }
}

/// The fake served on `bus` under the service's name.
pub fn serve(bus: &mut Bus, state: State) -> Arc<Mutex<State>> {
    let state = Arc::new(Mutex::new(state));
    let connection = zbus::blocking::connection::Builder::address(bus.address.as_str())
        .unwrap()
        .name(phone::bus::NAME)
        .unwrap()
        .serve_at(phone::bus::PATH, Fake(state.clone()))
        .unwrap()
        .build()
        .unwrap();
    bus.served.push(connection);
    state
}

/// `Changed` from the fake, as the service sends it.
pub fn changed(bus: &Bus) {
    let connection = bus.served.last().unwrap();
    let emitter = SignalEmitter::new(connection.inner(), phone::bus::PATH).unwrap();
    zbus::block_on(Fake::changed(&emitter)).unwrap();
}

/// A message of the Android phone as `MessagesOf()` gives it, with its attachments.
pub type AndroidLine = (u64, i64, bool, String, String, Vec<(i64, String, Vec<u8>)>);
/// A line of `org.sherlockos.Android1`'s `Devices()`.
pub type DeviceRow = (String, String, String, String, bool, String);

/// What the fake `sherlockos-android` holds and what it was asked, in order.
#[derive(Default)]
pub struct AndroidState {
    pub devices: Vec<DeviceRow>,
    /// The phone `org.sherlockos.Android1.Phone` holds.
    pub device: String,
    pub messages: String,
    pub contacts_part: String,
    pub conversations: Vec<Row>,
    pub lines: HashMap<String, Vec<AndroidLine>>,
    pub contacts: Vec<(String, String)>,
    /// The phone's call (lot AN-09): number, name, `ringing` or `talking`, silenced.
    pub call: Option<(String, String, String, bool)>,
    pub recent: Vec<(String, String, String, i64)>,
    pub asked: Vec<String>,
}

/// The fake `org.sherlockos.Android1`: its devices.
pub struct FakeAndroid(pub Arc<Mutex<AndroidState>>);

#[zbus::interface(name = "org.sherlockos.Android1")]
impl FakeAndroid {
    fn devices(&self) -> Vec<DeviceRow> {
        self.0.lock().unwrap().devices.clone()
    }

    #[zbus(signal)]
    pub async fn changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

/// The fake `org.sherlockos.Android1.Phone`.
pub struct FakeAndroidPhone(pub Arc<Mutex<AndroidState>>);

impl FakeAndroidPhone {
    fn log(&self, line: String) {
        self.0.lock().unwrap().asked.push(line);
    }
}

#[zbus::interface(name = "org.sherlockos.Android1.Phone")]
impl FakeAndroidPhone {
    #[zbus(property(emits_changed_signal = "false"))]
    fn device(&self) -> String {
        self.0.lock().unwrap().device.clone()
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn messages(&self) -> String {
        self.0.lock().unwrap().messages.clone()
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn contacts(&self) -> String {
        self.0.lock().unwrap().contacts_part.clone()
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn contacts_count(&self) -> u32 {
        u32::try_from(self.0.lock().unwrap().contacts.len()).unwrap()
    }

    fn conversations(&self) -> Vec<Row> {
        self.0.lock().unwrap().conversations.clone()
    }

    fn messages_of(&self, key: &str) -> Vec<AndroidLine> {
        let state = self.0.lock().unwrap();
        state.lines.get(key).cloned().unwrap_or_default()
    }

    fn send(&self, number: &str, text: &str) -> zbus::fdo::Result<()> {
        let valid = number
            .split(',')
            .all(|n| phone::number::dialable(n).is_some_and(|n| !n.is_empty()));
        if !valid || text.trim().is_empty() {
            return Err(zbus::fdo::Error::InvalidArgs("not a number".into()));
        }
        self.log(format!("Send {number} {text}"));
        Ok(())
    }

    fn retry(&self, id: u64) {
        self.log(format!("Retry {id}"));
    }

    fn mark_read(&self, key: &str) {
        self.log(format!("MarkRead {key}"));
        let mut state = self.0.lock().unwrap();
        if let Some(c) = state.conversations.iter_mut().find(|c| c.0 == key) {
            c.6 = 0;
        }
    }

    fn save_attachment(&self, id: u64, part: i64) {
        self.log(format!("SaveAttachment {id} {part}"));
    }

    fn search_contacts(&self, query: &str) -> Vec<(String, String)> {
        let query = query.trim().to_lowercase();
        let state = self.0.lock().unwrap();
        state
            .contacts
            .iter()
            .filter(|(name, _)| query.is_empty() || name.to_lowercase().contains(&query))
            .cloned()
            .collect()
    }

    fn list_contacts(&self) -> Vec<(String, Vec<String>, Vec<String>)> {
        listed(&self.0.lock().unwrap().contacts)
    }

    #[allow(clippy::type_complexity)]
    fn call_list(&self) -> Vec<(String, String, String, bool, i64, Vec<u8>)> {
        let state = self.0.lock().unwrap();
        state
            .call
            .iter()
            .map(|(number, name, what, silenced)| {
                (
                    number.clone(),
                    name.clone(),
                    what.clone(),
                    *silenced,
                    1_797_601_000,
                    Vec::new(),
                )
            })
            .collect()
    }

    fn recent(&self) -> Vec<(String, String, String, i64)> {
        self.0.lock().unwrap().recent.clone()
    }

    fn silence_ringer(&self) -> zbus::fdo::Result<()> {
        let mut state = self.0.lock().unwrap();
        match state.call.as_mut() {
            Some(call) if call.2 == "ringing" => {
                call.3 = true;
                state.asked.push("SilenceRinger".into());
                Ok(())
            }
            _ => Err(zbus::fdo::Error::Failed("nothing rings".into())),
        }
    }

    #[zbus(signal)]
    pub async fn changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

/// A small picture, as the phone's thumbnails are: a PNG.
pub fn thumbnail() -> Vec<u8> {
    let picture = image::RgbaImage::from_fn(24, 24, |x, y| {
        image::Rgba([40 + 8 * x as u8, 90 + 6 * y as u8, 200, 255])
    });
    let mut bytes = std::io::Cursor::new(Vec::new());
    picture
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    bytes.into_inner()
}

/// The id of the fake Android phone.
pub const GALAXY: &str = "a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6";

/// An Android phone linked through KDE Connect: two conversations (one unread, one a group
/// whose last message is a photo), two contacts.
pub fn galaxy() -> AndroidState {
    let mut lines = HashMap::new();
    lines.insert(
        "android:612345678".to_owned(),
        vec![
            (
                1,
                1_797_500_000,
                false,
                "Coucou".to_owned(),
                "received".to_owned(),
                Vec::new(),
            ),
            (
                2,
                1_797_500_100,
                true,
                "Salut !".to_owned(),
                "sent".to_owned(),
                Vec::new(),
            ),
            (
                3,
                1_797_601_000,
                false,
                "Regarde".to_owned(),
                "received".to_owned(),
                vec![(901, "image/jpeg".to_owned(), thumbnail())],
            ),
        ],
    );
    AndroidState {
        devices: vec![(
            GALAXY.into(),
            "Galaxy S24".into(),
            "phone".into(),
            "paired".into(),
            true,
            String::new(),
        )],
        device: GALAXY.into(),
        messages: "on".into(),
        contacts_part: "on".into(),
        conversations: vec![
            (
                "android:612345678".into(),
                "06 12 34 56 78".into(),
                "Marie Curie".into(),
                1_797_601_000,
                "Regarde".into(),
                false,
                1,
            ),
            (
                "android:655443322,698765432".into(),
                "+33 6 98 76 54 32, 06 55 44 33 22".into(),
                "Paul Langevin, Irène Joliot".into(),
                1_797_590_000,
                "Photo".into(),
                false,
                0,
            ),
        ],
        lines,
        contacts: vec![
            ("Marie Curie".into(), "06 12 34 56 78".into()),
            ("Paul Langevin".into(), "+33 6 98 76 54 32".into()),
        ],
        call: None,
        recent: vec![
            (
                "+33 6 98 76 54 32".into(),
                "Paul Langevin".into(),
                "missed".into(),
                1_797_600_000,
            ),
            (
                "06 12 34 56 78".into(),
                "Marie Curie".into(),
                "incoming".into(),
                1_797_590_000,
            ),
        ],
        asked: Vec::new(),
    }
}

/// The fake `sherlockos-android` served on `bus` under its name.
pub fn serve_android(bus: &mut Bus, state: AndroidState) -> Arc<Mutex<AndroidState>> {
    let state = Arc::new(Mutex::new(state));
    let connection = zbus::blocking::connection::Builder::address(bus.address.as_str())
        .unwrap()
        .name(phone_app::service::android::NAME)
        .unwrap()
        .serve_at(
            phone_app::service::android::PATH,
            FakeAndroid(state.clone()),
        )
        .unwrap()
        .serve_at(
            phone_app::service::android::PATH,
            FakeAndroidPhone(state.clone()),
        )
        .unwrap()
        .build()
        .unwrap();
    bus.served.push(connection);
    state
}

/// What the fake Android service was asked since the last call.
pub fn android_asked(state: &Arc<Mutex<AndroidState>>) -> Vec<String> {
    std::mem::take(&mut state.lock().unwrap().asked)
}

/// Runs `task` as iced would, and the tasks of the messages it gives, until none is left.
pub fn drain(app: &mut App, task: Task<Message>) {
    let mut queue = vec![task];
    while let Some(task) = queue.pop() {
        let Some(stream) = iced_runtime::task::into_stream(task) else {
            continue;
        };
        let messages: Vec<Message> = zbus::block_on(
            stream
                .filter_map(|action| async move {
                    match action {
                        Action::Output(message) => Some(message),
                        _ => None,
                    }
                })
                .collect(),
        );
        for message in messages {
            queue.push(app.update(message));
        }
    }
}

/// `message`, and what it asks run.
pub fn act(app: &mut App, message: Message) {
    let task = app.update(message);
    drain(app, task);
}

/// What the fake was asked since the last call.
pub fn asked(state: &Arc<Mutex<State>>) -> Vec<String> {
    std::mem::take(&mut state.lock().unwrap().asked)
}

/// The fakes' contacts as `ListContacts` gives them: one per name, its numbers gathered, by
/// name.
fn listed(contacts: &[(String, String)]) -> Vec<(String, Vec<String>, Vec<String>)> {
    let mut all: Vec<(String, Vec<String>, Vec<String>)> = Vec::new();
    for (name, number) in contacts {
        match all.iter_mut().find(|(n, _, _)| n == name) {
            Some((_, numbers, _)) => numbers.push(number.clone()),
            None => all.push((name.clone(), vec![number.clone()], Vec::new())),
        }
    }
    all.sort_by_key(|(name, _, _)| name.to_lowercase());
    all
}
