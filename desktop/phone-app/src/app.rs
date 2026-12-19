//! The state of « Téléphone »: the phone shown (the iPhone of `sherlockos-phone`, or the Android
//! phone of `sherlockos-android`), the section shown, what the services said last, the
//! conversation open and its messages, the fields being typed. Every request to a service runs
//! in a task, off the interface thread; a service's `Changed` reads both again.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use iced::{Event, Subscription, Task, event, keyboard, window};
use sherlock_ui::color::{Theme, ThemeFade};
use zbus::Connection;

use crate::instance::Open;
use crate::service::{self, Ask, CallState, Kind, Link, Person, Refusal, Snapshot, Text, Unread};

#[cfg(test)]
mod tests;

/// A section of the window, in the order of its column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Messages,
    Calls,
    Contacts,
}

impl Section {
    pub const ALL: [Self; 3] = [Self::Messages, Self::Calls, Self::Contacts];
}

/// What is known of the service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Service {
    /// Not read yet.
    Reading,
    /// Not running, or not answering, or no session bus.
    Absent,
    Ready(Box<Snapshot>),
}

/// What the right of « Messages » shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pane {
    /// Nothing chosen.
    Empty,
    /// A conversation, by its key.
    Conversation(String),
    /// « Nouveau message »: a recipient to choose, then the text.
    New,
}

/// Which list a contacts' search fills.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Search {
    /// The « À » field of a new message.
    Recipient,
    /// The numbers typed on the keypad.
    Keypad,
}

/// A request the service did not take, said where it was made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub ask: Ask,
    pub refusal: Refusal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowAction {
    Drag,
    Minimize,
    Maximize,
    Close,
}

/// The longest message the service sends (`bmessage::reply`), and the longest number dialled.
pub const MAX_TEXT: usize = 4096;
pub const MAX_NUMBER: usize = 32;
/// The tones of a call kept on screen.
const MAX_TONES: usize = 32;

#[iced_exwlshell::to_layer_message(multi)]
#[derive(Debug, Clone)]
pub enum Message {
    /// The bus reached, then the service read, and a conversation's messages.
    Connected(Result<Connection, String>),
    Changed,
    Read(Result<Box<Snapshot>, Unread>),
    /// The Android phone read: `None` without `sherlockos-android` or a paired phone.
    AndroidRead(Option<Box<Snapshot>>),
    /// A phone's card clicked in the column: that phone shown.
    Show(Kind),
    ThreadRead(String, Result<Vec<Text>, String>),
    Open(Section),
    /// « Messages »: a conversation opened, « Nouveau message », the text typed and sent, a
    /// failed one sent again.
    Conversation(String),
    NewMessage,
    Draft(String),
    SendDraft,
    Retry(u64),
    /// « Enregistrer » under an MMS's picture: the message and the part.
    SaveAttachment(u64, i64),
    /// The « À » field, a contact chosen in it, the choice undone.
    Recipient(String),
    Choose(String, String),
    Unchoose,
    /// A contacts' search answered, for the query it was asked with.
    Found(Search, String, Vec<(String, String)>),
    /// « Appels »: the number typed or keyed, a key erased, a number dialled.
    Dialled(String),
    Key(char),
    Erase,
    Call(String),
    Answer(String),
    Hangup(String),
    Mute(bool),
    /// « Couper la sonnerie »: the Android phone's ringer muted (lot AN-09).
    Silence,
    /// « Clavier » during a call, and a key of it.
    Keypad,
    Tone(char),
    AudioHere,
    /// « Contacts »: the whole list read for a phone and its count; the search typed, a
    /// contact chosen (its place in the list), a letter of the index, an address written to,
    /// Ctrl + F; « Message » on a number.
    ContactsRead(Kind, u32, Result<Vec<Person>, String>),
    ContactsQuery(String),
    PickContact(usize),
    Letter(char),
    Email(String),
    FindContact,
    MessageTo(String, String),
    /// The service's answer to a request.
    Done(Ask, Result<(), Refusal>),
    /// « Ouvrir les réglages du téléphone »: Control Room's page.
    OpenSettings,
    /// Another « Téléphone » was started: what it asked.
    Asked(Open),
    /// A second during a call: its duration.
    Tick(Instant),
    Theme(Theme),
    Frame(Instant),
    Window(WindowAction),
    WindowClosed(window::Id),
    Focus(sherlock_ui::focus::Direction),
    /// Escape: what is open closes.
    Back,
}

/// The keys of the window: Tab and Shift + Tab move the focus, Escape closes what is open,
/// Ctrl + 1 to 3 open the sections, Ctrl + N « Nouveau message ».
pub fn key(event: keyboard::Event) -> Option<Message> {
    use keyboard::key::{Code, Named, Physical};
    use keyboard::{Event::KeyPressed, Key};
    let KeyPressed {
        key,
        modifiers,
        physical_key,
        ..
    } = &event
    else {
        return None;
    };
    let ctrl = modifiers.command();
    match (key, physical_key) {
        (Key::Named(Named::Escape), _) => Some(Message::Back),
        (_, Physical::Code(Code::Digit1)) if ctrl => Some(Message::Open(Section::Messages)),
        (_, Physical::Code(Code::Digit2)) if ctrl => Some(Message::Open(Section::Calls)),
        (_, Physical::Code(Code::Digit3)) if ctrl => Some(Message::Open(Section::Contacts)),
        (Key::Character(letter), _) if ctrl && letter.eq_ignore_ascii_case("n") => {
            Some(Message::NewMessage)
        }
        (Key::Character(letter), _) if ctrl && letter.eq_ignore_ascii_case("f") => {
            Some(Message::FindContact)
        }
        _ => sherlock_ui::focus::tab(event).map(Message::Focus),
    }
}

/// How a program is started: Control Room's page, beside the session's programs.
pub type Starter = fn(&str, &[&str]);

/// Starts `program` with `args` in a scope of its own, beside the session's programs
/// (`SHERLOCKOS_BIN`) when it is there, else from the `PATH`.
pub fn start(program: &str, args: &[&str]) {
    let path = std::env::var_os("SHERLOCKOS_BIN")
        .map(|dir| std::path::Path::new(&dir).join(program))
        .filter(|path| path.is_file())
        .unwrap_or_else(|| program.into());
    let mut command = mime_apps::launch::command(program, path);
    command.args(args);
    sherlock_ui::gpu::for_child(&mut command);
    match command.spawn() {
        Ok(mut child) => {
            let _ = std::thread::Builder::new()
                .name("phone-app-child".into())
                .spawn(move || child.wait());
        }
        Err(error) => tracing::warn!(%error, program, "not started"),
    }
}

/// Control Room and its page of Phone Link (lot PL-08).
pub const SETTINGS: (&str, [&str; 2]) = ("control-room", ["--page", "phone"]);

/// The application.
pub struct App {
    pub section: Section,
    /// `sherlockos-phone`: the iPhone, or a phone over Bluetooth.
    pub service: Service,
    /// The Android phone of `sherlockos-android`, with HFP's calls (`service::combine`).
    pub android: Option<Box<Snapshot>>,
    /// The phone shown.
    pub kind: Kind,
    pub pane: Pane,
    /// The messages of the conversation open, the oldest first, and its key.
    pub thread: Vec<Text>,
    pub thread_key: Option<String>,
    /// The text being written, in the conversation open or the new message.
    pub draft: String,
    /// The text of a reply under way, given back to the field if the service refuses it.
    pub sending: Option<String>,
    /// « Nouveau message »: what is typed in « À », the contacts it finds, the one chosen
    /// (name and number).
    pub to_query: String,
    pub to_found: Vec<(String, String)>,
    pub to: Option<(String, String)>,
    /// A new message sent to this number: its conversation opens once the service files it.
    pub pending: Option<String>,
    /// The keypad's number, and the contacts it matches.
    pub dialled: String,
    pub dial_found: Vec<(String, String)>,
    /// « Clavier » open during the call, and the tones sent.
    pub keypad: bool,
    pub tones: String,
    /// « Contacts »: the whole list, by section letter then name (`None` before it is read),
    /// the phone and the count it was read for, the search that filters it, the contact chosen
    /// (its place in the list; the first shown when none is).
    pub contacts: Option<Vec<Person>>,
    contacts_of: Option<(Kind, u32)>,
    pub contacts_query: String,
    pub contact: Option<usize>,
    /// When each call became active: its duration counts from it.
    pub started: HashMap<String, Instant>,
    pub now: Instant,
    /// The time of the last read, in seconds since 1970, and the zone's offset when it is
    /// fixed (the captures); the machine's otherwise.
    pub epoch: i64,
    pub offset: Option<i64>,
    pub failure: Option<Failure>,
    /// What starts Control Room: `start`, or a test's.
    pub starter: Starter,
    link: Link,
    bus: Option<Connection>,
    reading: bool,
    again: bool,
    /// The Android phone as its service said it, before `combine`; whether it was read once,
    /// a read under way and another asked meanwhile.
    android_said: Option<Box<Snapshot>>,
    android_known: bool,
    reading_android: bool,
    again_android: bool,
    /// The phone the user chose in the column, or a conversation opened asked for.
    chosen: Option<Kind>,
    /// The conversation last marked read here, and its unread count then: marked once per new
    /// message, never in a loop with a service that keeps the count.
    marked: Option<(String, u32)>,
    /// What the command line asked, done once the bus is reached.
    asked: Option<Open>,
    theme: ThemeFade,
    main: Option<window::Id>,
}

impl App {
    /// « Téléphone » on the service of `link`, opened on what `open` asks.
    pub fn new(link: Link, open: Open) -> (Self, Task<Message>) {
        let mut app = Self::empty(link);
        app.asked = Some(open);
        let link = app.link.clone();
        let connect = Task::perform(
            async move { link.connect().await.map_err(|e| e.to_string()) },
            Message::Connected,
        );
        (app, connect)
    }

    /// The window before anything is read; nothing asked of any bus.
    pub fn empty(link: Link) -> Self {
        Self {
            section: Section::Messages,
            service: Service::Reading,
            android: None,
            kind: Kind::Iphone,
            pane: Pane::Empty,
            thread: Vec::new(),
            thread_key: None,
            draft: String::new(),
            sending: None,
            to_query: String::new(),
            to_found: Vec::new(),
            to: None,
            pending: None,
            dialled: String::new(),
            dial_found: Vec::new(),
            keypad: false,
            tones: String::new(),
            contacts: None,
            contacts_of: None,
            contacts_query: String::new(),
            contact: None,
            started: HashMap::new(),
            now: Instant::now(),
            epoch: appearance_config::epoch_now(),
            offset: None,
            failure: None,
            starter: start,
            link,
            bus: None,
            reading: false,
            again: false,
            android_said: None,
            android_known: false,
            reading_android: false,
            again_android: false,
            chosen: None,
            marked: None,
            asked: None,
            theme: ThemeFade::default(),
            main: None,
        }
    }

    /// Opens the window on Wayland (`shell::run`).
    pub fn open_window(
        &mut self,
        settings: iced_exwlshell::actions::IcedXdgWindowSettings,
    ) -> Task<Message> {
        let (id, open) = Message::base_window_open(settings);
        self.main = Some(id);
        open
    }

    pub fn title(&self) -> String {
        sherlock_ui::phone::app::NAME.get().to_owned()
    }

    /// What the service of the phone shown said last, when it did.
    pub fn snapshot(&self) -> Option<&Snapshot> {
        match self.kind {
            Kind::Android => self.android.as_deref(),
            Kind::Iphone => match &self.service {
                Service::Ready(snapshot) => Some(snapshot),
                _ => None,
            },
        }
    }

    /// The iPhone's card: `sherlockos-phone` with a phone, unless that phone is the Android
    /// phone over Bluetooth (`service::same_phone`), which shows once.
    pub fn iphone(&self) -> Option<&Snapshot> {
        let Service::Ready(s) = &self.service else {
            return None;
        };
        if s.phone.is_empty() && s.address.is_empty() {
            return None;
        }
        let same = self
            .android_said
            .as_deref()
            .is_some_and(|a| service::same_phone(s, a));
        (!same).then_some(s)
    }

    /// The phones of the column: the iPhone, then the Android phone.
    pub fn phones(&self) -> Vec<&Snapshot> {
        self.iphone()
            .into_iter()
            .chain(self.android.as_deref())
            .collect()
    }

    /// The phone to show: the one chosen while it is there (or not read yet), else the one
    /// there, else the connected one, else the iPhone.
    fn pick(&self) -> Kind {
        let iphone = self.iphone();
        let android = self.android.as_deref();
        let there = |kind: Kind| match kind {
            Kind::Iphone => iphone.is_some() || self.service == Service::Reading,
            Kind::Android => android.is_some() || !self.android_known,
        };
        if let Some(kind) = self.chosen
            && there(kind)
        {
            return kind;
        }
        match (iphone, android) {
            (_, None) => Kind::Iphone,
            (None, Some(_)) => Kind::Android,
            (Some(i), Some(a)) if a.connected && !i.connected => Kind::Android,
            (Some(_), Some(_)) => Kind::Iphone,
        }
    }

    /// The call shown: the one that rings first, else the one under way, else any.
    pub fn current_call(&self) -> Option<&service::Call> {
        let snapshot = self.snapshot()?;
        let live: Vec<_> = snapshot.live_calls().collect();
        live.iter()
            .find(|c| c.state.rings())
            .or_else(|| live.iter().find(|c| c.state == CallState::Active))
            .or_else(|| live.first())
            .copied()
    }

    /// How long `call` has been active, when it is.
    pub fn duration(&self, call: &str) -> Option<Duration> {
        self.started
            .get(call)
            .map(|at| self.now.saturating_duration_since(*at))
    }

    /// The zone's offset at `epoch`.
    pub fn offset_at(&self, epoch: i64) -> i64 {
        self.offset
            .unwrap_or_else(|| crate::when::local_offset(epoch))
    }

    /// The number a reply goes to: the conversation's, or the new message's recipient (chosen,
    /// or a number typed in « À »).
    pub fn recipient(&self) -> Option<String> {
        match &self.pane {
            Pane::Conversation(key) => self
                .snapshot()?
                .conversation(key)
                .map(|c| c.number.clone())
                .filter(|n| !n.is_empty()),
            Pane::New => match &self.to {
                Some((_, number)) => Some(number.clone()),
                None => typed_number(&self.to_query),
            },
            Pane::Empty => None,
        }
    }

    /// Whether « Envoyer » can send now.
    pub fn can_send(&self) -> bool {
        let connected = self.snapshot().is_some_and(|s| s.connected);
        connected
            && self.sending.is_none()
            && !self.draft.trim().is_empty()
            && self.recipient().is_some()
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Connected(Ok(bus)) => {
                self.bus = Some(bus);
                let read = self.read();
                let android = self.read_android();
                let asked = match self.asked.take() {
                    Some(open) => self.open(open),
                    None => Task::none(),
                };
                return Task::batch([read, android, asked]);
            }
            Message::Connected(Err(error)) => {
                tracing::warn!(%error, "no session bus");
                self.service = Service::Absent;
            }
            Message::Changed => {
                return Task::batch([self.read(), self.read_android(), self.read_thread()]);
            }
            Message::Read(read) => return self.took(read),
            Message::AndroidRead(read) => return self.took_android(read),
            Message::Show(kind) => {
                self.chosen = Some(kind);
                return Task::batch(self.settle(kind));
            }
            Message::SaveAttachment(id, part) => {
                self.failure = None;
                return self.ask(Ask::SaveAttachment { id, part });
            }
            Message::ThreadRead(key, Ok(texts)) => {
                if self.pane == Pane::Conversation(key.clone()) {
                    self.thread = texts;
                    self.thread_key = Some(key);
                }
            }
            Message::ThreadRead(_, Err(error)) => {
                tracing::warn!(%error, "a conversation was not read");
            }
            Message::Open(section) => {
                self.section = section;
                self.failure = None;
            }
            Message::Conversation(key) => return self.open_conversation(key),
            Message::NewMessage => {
                self.section = Section::Messages;
                self.pane = Pane::New;
                self.thread.clear();
                self.thread_key = None;
                self.draft.clear();
                self.to = None;
                self.to_query.clear();
                self.failure = None;
                return self.search(Search::Recipient, String::new());
            }
            Message::Draft(text) => {
                if text.len() <= MAX_TEXT {
                    self.draft = text;
                }
            }
            Message::SendDraft => {
                if !self.can_send() {
                    return Task::none();
                }
                let Some(number) = self.recipient() else {
                    return Task::none();
                };
                let text = std::mem::take(&mut self.draft);
                self.sending = Some(text.clone());
                if self.pane == Pane::New {
                    self.pending = Some(number.clone());
                }
                self.failure = None;
                return self.ask(Ask::Send { number, text });
            }
            Message::Retry(id) => return self.ask(Ask::Retry(id)),
            Message::Recipient(query) => {
                self.to = None;
                self.to_query = query.chars().take(MAX_NUMBER * 2).collect();
                return self.search(Search::Recipient, self.to_query.clone());
            }
            Message::Choose(name, number) => {
                self.to_query = name.clone();
                self.to = Some((name, number));
            }
            Message::Unchoose => {
                self.to = None;
                self.to_query.clear();
                return self.search(Search::Recipient, String::new());
            }
            Message::Found(search, query, found) => match search {
                Search::Recipient if query == self.to_query => self.to_found = found,
                Search::Keypad if query == self.dialled => self.dial_found = found,
                _ => {}
            },
            Message::Dialled(typed) => {
                self.dialled = typed
                    .chars()
                    .filter(|c| dial_char(*c) || *c == ' ')
                    .take(MAX_NUMBER)
                    .collect();
                return self.search_keypad();
            }
            Message::Key(key) => {
                if dial_char(key) && self.dialled.chars().count() < MAX_NUMBER {
                    self.dialled.push(key);
                }
                return self.search_keypad();
            }
            Message::Erase => {
                self.dialled.pop();
                return self.search_keypad();
            }
            Message::Call(number) => {
                self.section = Section::Calls;
                self.failure = None;
                return match phone::number::dialable(&number).filter(|n| !n.is_empty()) {
                    Some(number) => self.ask(Ask::Dial(number)),
                    None => {
                        self.failure = Some(Failure {
                            ask: Ask::Dial(number),
                            refusal: Refusal::Invalid,
                        });
                        Task::none()
                    }
                };
            }
            Message::Answer(call) => {
                self.section = Section::Calls;
                return self.ask(Ask::Answer(call));
            }
            Message::Hangup(call) => return self.ask(Ask::Hangup(call)),
            Message::Mute(muted) => return self.ask(Ask::Mute(muted)),
            Message::Silence => return self.ask(Ask::Silence),
            Message::Keypad => self.keypad = !self.keypad,
            Message::Tone(tone) => {
                if !dial_char(tone) || tone == '+' {
                    return Task::none();
                }
                self.tones.push(tone);
                let extra = self.tones.chars().count().saturating_sub(MAX_TONES);
                self.tones = self.tones.chars().skip(extra).collect();
                return self.ask(Ask::Tones(tone.to_string()));
            }
            Message::AudioHere => return self.ask(Ask::AudioHere),
            Message::ContactsRead(kind, count, read) => self.contacts_read(kind, count, read),
            Message::ContactsQuery(query) => {
                self.contacts_query = query.chars().take(MAX_NUMBER * 2).collect();
                return crate::view::contacts::scroll_top();
            }
            Message::PickContact(at) => {
                if self.contacts.as_ref().is_some_and(|all| at < all.len()) {
                    self.contact = Some(at);
                }
            }
            Message::Letter(letter) => {
                let shown = self.shown_contacts();
                if let Some(at) = shown.iter().position(|(_, p)| {
                    // « # » comes last, after Z.
                    let l = crate::view::contacts::letter(&p.name);
                    l == '#' || (letter != '#' && l >= letter)
                }) {
                    let (picked, task) =
                        (shown[at].0, crate::view::contacts::scroll_to(&shown, at));
                    self.contact = Some(picked);
                    return task;
                }
            }
            Message::Email(address) => {
                let mailto = format!("mailto:{address}");
                (self.starter)("xdg-open", &[mailto.as_str()]);
            }
            Message::FindContact => {
                self.section = Section::Contacts;
                self.failure = None;
                return iced::widget::operation::focus(crate::view::contacts::SEARCH);
            }
            Message::MessageTo(name, number) => {
                let known = self
                    .snapshot()
                    .and_then(|s| s.conversation_with(&number))
                    .map(|c| c.key.clone());
                if let Some(key) = known {
                    return self.open_conversation(key);
                }
                let task = self.update(Message::NewMessage);
                self.to_query = name.clone();
                self.to = Some((name, number));
                return task;
            }
            Message::Done(ask, done) => return self.done(ask, done),
            Message::OpenSettings => {
                let (program, args) = SETTINGS;
                (self.starter)(program, &args);
            }
            Message::Asked(open) => return self.open(open),
            Message::Tick(now) => {
                self.now = now;
                self.epoch = appearance_config::epoch_now();
            }
            Message::Theme(theme) => self.theme.set(theme, Instant::now()),
            Message::Frame(now) => {
                self.theme.tick(now);
            }
            Message::Focus(direction) => return sherlock_ui::focus::advance_seen(direction),
            Message::Back => return self.back(),
            Message::WindowClosed(id) if self.main == Some(id) => return iced::exit(),
            Message::WindowClosed(_) => {}
            Message::Window(action) => {
                let Some(id) = self.main else {
                    return Task::none();
                };
                return match action {
                    WindowAction::Drag => window::drag(id),
                    WindowAction::Minimize => window::minimize(id, true),
                    WindowAction::Maximize => window::toggle_maximize(id),
                    WindowAction::Close => iced::exit(),
                };
            }
            _ => {}
        }
        Task::none()
    }

    /// What the command line, or another instance, asked.
    fn open(&mut self, open: Open) -> Task<Message> {
        match open {
            Open::Window => Task::none(),
            Open::Messages => {
                self.section = Section::Messages;
                Task::none()
            }
            Open::Call => {
                self.section = Section::Calls;
                Task::none()
            }
            Open::Conversation(key) => {
                let kind = Kind::of_key(&key);
                self.chosen = Some(kind);
                self.kind = kind;
                self.open_conversation(key)
            }
        }
    }

    /// The conversation `key` shown, read and marked read.
    fn open_conversation(&mut self, key: String) -> Task<Message> {
        self.section = Section::Messages;
        self.failure = None;
        if self.pane != Pane::Conversation(key.clone()) {
            self.pane = Pane::Conversation(key.clone());
            self.thread.clear();
            self.thread_key = None;
            self.draft.clear();
        }
        Task::batch([self.read_thread(), self.ask(Ask::MarkRead(key))])
    }

    /// Escape: « Nouveau message » closed, the keypad of the call closed.
    fn back(&mut self) -> Task<Message> {
        match self.section {
            Section::Messages if self.pane == Pane::New => self.pane = Pane::Empty,
            Section::Calls if self.keypad => self.keypad = false,
            _ => {}
        }
        Task::none()
    }

    /// Reads the service, once at a time: a change during a read reads again after it.
    fn read(&mut self) -> Task<Message> {
        let Some(bus) = self.bus.clone() else {
            return Task::none();
        };
        if self.reading {
            self.again = true;
            return Task::none();
        }
        self.reading = true;
        Task::perform(
            async move { service::read(&bus).await.map(Box::new) },
            Message::Read,
        )
    }

    /// Reads `sherlockos-android`, once at a time.
    fn read_android(&mut self) -> Task<Message> {
        let Some(bus) = self.bus.clone() else {
            return Task::none();
        };
        if self.reading_android {
            self.again_android = true;
            return Task::none();
        }
        self.reading_android = true;
        Task::perform(
            async move { service::read_android(&bus).await.map(Box::new) },
            Message::AndroidRead,
        )
    }

    /// Reads the messages of the conversation open.
    fn read_thread(&self) -> Task<Message> {
        let (Some(bus), Pane::Conversation(key)) = (self.bus.clone(), &self.pane) else {
            return Task::none();
        };
        let key = key.clone();
        Task::perform(
            async move {
                let texts = service::messages_of(&bus, &key).await;
                (key, texts)
            },
            |(key, texts)| Message::ThreadRead(key, texts),
        )
    }

    /// The phone's whole list of contacts read, when it is not yet for this phone and this
    /// count: at the first read, at a phone shown, at contacts added or forgotten.
    fn read_contacts(&mut self, snapshot: &Snapshot) -> Task<Message> {
        let of = (snapshot.kind, snapshot.contacts_count);
        if self.contacts_of == Some(of) {
            return Task::none();
        }
        let Some(bus) = self.bus.clone() else {
            return Task::none();
        };
        self.contacts_of = Some(of);
        let (kind, count) = of;
        Task::perform(
            async move { service::contacts(&bus, kind).await },
            move |read| Message::ContactsRead(kind, count, read),
        )
    }

    /// The list read: by section letter (« # » last, as on the iPhone), then by name, case
    /// and accents ignored; the contact chosen kept by its name.
    fn contacts_read(&mut self, kind: Kind, count: u32, read: Result<Vec<Person>, String>) {
        if kind != self.kind || self.contacts_of != Some((kind, count)) {
            return;
        }
        match read {
            Ok(mut all) => {
                let chosen = self
                    .contact
                    .and_then(|at| self.contacts.as_ref()?.get(at))
                    .map(|p| p.name.clone());
                all.sort_by_cached_key(|p| {
                    let letter = crate::view::contacts::letter(&p.name);
                    (letter == '#', letter, app_search::search::fold(&p.name))
                });
                self.contact = chosen.and_then(|name| all.iter().position(|p| p.name == name));
                self.contacts = Some(all);
            }
            Err(error) => {
                tracing::warn!(%error, "the contacts were not read");
                // Read again at the next change.
                self.contacts_of = None;
                if self.contacts.is_none() {
                    self.contacts = Some(Vec::new());
                }
            }
        }
    }

    /// The contacts the search keeps, with their place in the whole list: each whose name
    /// holds the query (case and accents ignored), whose number holds its digits (two at
    /// least), or whose address holds it.
    pub fn shown_contacts(&self) -> Vec<(usize, &Person)> {
        let Some(all) = &self.contacts else {
            return Vec::new();
        };
        let query = app_search::search::fold(self.contacts_query.trim());
        let digits = phone::number::digits(&query);
        all.iter()
            .enumerate()
            .filter(|(_, p)| {
                query.is_empty()
                    || app_search::search::fold(&p.name).contains(&query)
                    || (digits.len() >= 2
                        && p.numbers
                            .iter()
                            .any(|n| phone::number::digits(n).contains(&digits)))
                    || p.emails.iter().any(|e| e.to_lowercase().contains(&query))
            })
            .collect()
    }

    /// The contact on the right: the one chosen while the search keeps it, else the first
    /// shown.
    pub fn contact_shown(&self) -> Option<(usize, &Person)> {
        let shown = self.shown_contacts();
        self.contact
            .and_then(|at| shown.iter().find(|(i, _)| *i == at).copied())
            .or_else(|| shown.first().copied())
    }

    /// A contacts' search for `which`.
    fn search(&self, which: Search, query: String) -> Task<Message> {
        let asked = query.clone();
        self.search_as(which, query, asked)
    }

    /// A contacts' search for `which` among the shown phone's, answered as `query` but asked
    /// as `asked`.
    fn search_as(&self, which: Search, query: String, asked: String) -> Task<Message> {
        let Some(bus) = self.bus.clone() else {
            return Task::none();
        };
        let kind = self.kind;
        Task::perform(
            async move {
                let found = service::search(&bus, kind, &asked)
                    .await
                    .unwrap_or_default();
                Message::Found(which, query, found)
            },
            |message| message,
        )
    }

    /// The keypad's number looked for among the contacts, from two digits on, without its
    /// national or international prefix: `06 12` finds `+33 6 12 34 56 78`.
    fn search_keypad(&mut self) -> Task<Message> {
        let digits = phone::number::digits(&self.dialled);
        if digits.len() < 2 {
            self.dial_found.clear();
            return Task::none();
        }
        self.search_as(Search::Keypad, self.dialled.clone(), keypad_digits(&digits))
    }

    /// Asks the service of the phone that answers it; its answer comes back as `Done`.
    fn ask(&self, ask: Ask) -> Task<Message> {
        let Some(bus) = self.bus.clone() else {
            return Task::none();
        };
        let kind = ask.target(self.kind);
        Task::perform(
            async move {
                let done = service::ask(&bus, kind, &ask).await;
                (ask, done)
            },
            |(ask, done)| Message::Done(ask, done),
        )
    }

    fn done(&mut self, ask: Ask, done: Result<(), Refusal>) -> Task<Message> {
        if let Ask::Send { .. } = ask {
            let text = self.sending.take();
            if done.is_err() {
                self.pending = None;
                if self.draft.is_empty()
                    && let Some(text) = text
                {
                    self.draft = text;
                }
            }
        }
        match done {
            Ok(()) => {
                if let Ask::Dial(_) = ask {
                    self.dialled.clear();
                    self.dial_found.clear();
                }
                Task::batch([self.read(), self.read_android(), self.read_thread()])
            }
            Err(refusal) => {
                // Marking read is quiet: the next read shows the count anyway.
                if !matches!(ask, Ask::MarkRead(_)) {
                    self.failure = Some(Failure { ask, refusal });
                }
                Task::none()
            }
        }
    }

    /// `sherlockos-phone` read.
    fn took(&mut self, read: Result<Box<Snapshot>, Unread>) -> Task<Message> {
        self.reading = false;
        let had_service = matches!(self.service, Service::Ready(_));
        match read {
            Ok(snapshot) => self.service = Service::Ready(snapshot),
            Err(Unread::Absent) => self.service = Service::Absent,
            Err(Unread::Silent(error)) => {
                tracing::warn!(%error, "the phone's service did not answer");
                self.service = Service::Absent;
            }
        }
        // The service came back: its contacts are read again.
        if !had_service && self.kind == Kind::Iphone {
            self.contacts_of = None;
        }
        let mut tasks = self.settle(Kind::Iphone);
        if std::mem::take(&mut self.again) {
            tasks.push(self.read());
        }
        Task::batch(tasks)
    }

    /// `sherlockos-android` read.
    fn took_android(&mut self, read: Option<Box<Snapshot>>) -> Task<Message> {
        self.reading_android = false;
        self.android_known = true;
        self.android_said = read;
        let mut tasks = self.settle(Kind::Android);
        if std::mem::take(&mut self.again_android) {
            tasks.push(self.read_android());
        }
        Task::batch(tasks)
    }

    /// After a read of the service of `source`: the Android phone given HFP's calls, the phone
    /// shown chosen, the calls' durations followed; then, when `source` is the phone shown,
    /// what its read changes on screen: the conversation of a new message opened once it is
    /// filed, a message on screen marked read.
    fn settle(&mut self, source: Kind) -> Vec<Task<Message>> {
        self.epoch = appearance_config::epoch_now();
        let bluetooth = match &self.service {
            Service::Ready(s) => Some(s.as_ref()),
            _ => None,
        };
        self.android = self
            .android_said
            .as_deref()
            .map(|a| Box::new(service::combine(bluetooth, a)));
        let mut tasks = Vec::new();
        let kind = self.pick();
        if kind != self.kind {
            self.kind = kind;
            let kept = matches!(&self.pane, Pane::Conversation(key) if Kind::of_key(key) == kind);
            if !kept {
                self.pane = Pane::Empty;
                self.thread.clear();
                self.thread_key = None;
                self.draft.clear();
                self.to = None;
                self.to_query.clear();
                self.to_found.clear();
                self.pending = None;
            }
            self.dial_found.clear();
            self.contacts = None;
            self.contacts_of = None;
            self.contact = None;
            self.failure = None;
        }
        let Some(snapshot) = self.snapshot().cloned() else {
            return tasks;
        };
        tasks.push(self.read_contacts(&snapshot));
        let now = Instant::now();
        self.now = now;
        self.started.retain(|path, _| {
            snapshot
                .live_calls()
                .any(|c| &c.path == path && matches!(c.state, CallState::Active | CallState::Held))
        });
        for call in snapshot.live_calls() {
            if call.state == CallState::Active {
                self.started.entry(call.path.clone()).or_insert(now);
            }
        }
        if snapshot.live_calls().next().is_none() {
            self.keypad = false;
            self.tones.clear();
        }
        if source != self.kind {
            return tasks;
        }
        let pending = self
            .pending
            .as_deref()
            .and_then(|n| snapshot.conversation_with(n))
            .map(|c| c.key.clone());
        let gone = match &self.pane {
            Pane::Conversation(key) => snapshot.conversation(key).is_none(),
            _ => false,
        };
        // A message arriving in the conversation on screen is read.
        let seen = match &self.pane {
            Pane::Conversation(key) if self.section == Section::Messages => snapshot
                .conversation(key)
                .filter(|c| c.unread > 0)
                .filter(|c| self.marked.as_ref() != Some(&(c.key.clone(), c.unread)))
                .map(|c| (c.key.clone(), c.unread)),
            _ => None,
        };
        if let Some(key) = pending {
            self.pending = None;
            tasks.push(self.open_conversation(key));
        } else if gone && !self.thread.is_empty() {
            // Emptied by « Tout effacer »: nothing left to show.
            self.pane = Pane::Empty;
            self.thread.clear();
            self.thread_key = None;
        }
        if let Some((key, unread)) = seen {
            self.marked = Some((key.clone(), unread));
            tasks.push(self.ask(Ask::MarkRead(key)));
        }
        tasks
    }

    /// Whether a call is active: its duration counts each second.
    pub fn counting(&self) -> bool {
        !self.started.is_empty()
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let appearance = match appearance_config::path() {
            Some(path) => {
                Subscription::run_with(path, crate::shell::appearance).map(Message::Theme)
            }
            None => Subscription::none(),
        };
        let frames = match self.theme.running() {
            true => window::frames().map(Message::Frame),
            false => Subscription::none(),
        };
        let seconds = match self.counting() {
            true => Subscription::run_with((), crate::shell::seconds).map(Message::Tick),
            false => Subscription::none(),
        };
        let keys = event::listen_with(|event, _, _| match event {
            Event::Window(window::Event::CloseRequested) => {
                Some(Message::Window(WindowAction::Close))
            }
            Event::Keyboard(event) => key(event),
            _ => None,
        });
        Subscription::batch([
            appearance,
            frames,
            seconds,
            keys,
            Subscription::run_with(self.link.clone(), crate::service::watch)
                .map(|()| Message::Changed),
            Subscription::run(crate::instance::asked).map(Message::Asked),
            window::close_events().map(Message::WindowClosed),
        ])
    }
}

/// A character the keypad writes.
pub fn dial_char(c: char) -> bool {
    c.is_ascii_digit() || matches!(c, '+' | '*' | '#')
}

/// The digits of a number typed without its prefix: `0` of a national number, `00` of an
/// international one, so that they are found inside a number written either way.
pub fn keypad_digits(digits: &str) -> String {
    let bare = digits
        .strip_prefix("00")
        .or_else(|| digits.strip_prefix('0'))
        .unwrap_or(digits);
    if bare.len() >= 2 { bare } else { digits }.to_owned()
}

/// The number typed in « À », when it is one: digits (three at least), `+`, spaces.
pub fn typed_number(typed: &str) -> Option<String> {
    let typed = typed.trim();
    let only = typed
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '+' | ' ' | '.' | '-' | '(' | ')'));
    (only && phone::number::digits(typed).len() >= 3).then(|| typed.to_owned())
}
