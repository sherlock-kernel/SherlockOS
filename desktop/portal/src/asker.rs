//! The access sheet (`sherlock-portal --ask`, lot UX-07a): a surface of the layer `overlay`
//! that covers the screen and takes the keyboard, a sheet of glass in its middle, as the
//! password sheet. It says who asks and what, in our words when the question is one we know
//! (the microphone, the camera, the speakers, the position), in the portal's otherwise.
//!
//! Nothing allows but a click on « Autoriser », and not at once (`look::ARMING`): the sheet
//! comes over what the user was doing. Escape refuses; Enter does nothing unless Tab put the
//! focus on a button.

use std::time::{Duration, Instant};

use iced::keyboard::{self, key::Named};
use iced::widget::{Space, column, container, row, text};
use iced::window::{self, Id};
use iced::{Alignment, Element, Event, Length, Subscription, Task, event};
use iced_exwlshell::reexport::{Anchor, KeyboardInteractivity, Layer, LayerSize};
use iced_exwlshell::settings::{ExWlSettings, LayerShellSettings, StartMode};
use iced_exwlshell::shell::{ShellInfo, ShellType};
use iced_exwlshell::to_layer_message;
use sherlock_ui::access::{self as look, Kind, text as texts};
use sherlock_ui::animated::reveal;
use sherlock_ui::component as ui;
use sherlock_ui::focus;
use sherlock_ui::motion::Animation;
use sherlock_ui::surface::{Elevation, shadowed};
use sherlock_ui::{color, metrics, theme, typography};

use crate::access::Request;
use crate::chooser::{Error, apply_theme, connect};

/// The namespace of the surface: the compositor blurs the desktop behind its glass.
pub const NAMESPACE: &str = "sherlock-portal-access";

#[to_layer_message(multi)]
#[derive(Debug, Clone)]
pub enum Message {
    Surface(Id),
    Frame(Instant),
    Allow,
    Deny,
    Focus(focus::Direction),
}

pub struct Sheet {
    pub request: Request,
    presence: Animation,
    origin: Instant,
    now: Duration,
    /// When the surface came, on the sheet's clock: the buttons answer `ARMING` later.
    since: Option<Duration>,
    /// The answer, once given: written when the sheet has left.
    answer: Option<bool>,
}

impl Sheet {
    pub fn new(request: Request) -> Self {
        Self {
            request,
            presence: Animation::new(look::OPEN_SPRING, 0.0, 0.0, Duration::ZERO),
            origin: Instant::now(),
            now: Duration::ZERO,
            since: None,
            answer: None,
        }
    }

    /// The clock set by a test.
    pub fn at(&mut self, now: Duration) {
        self.now = now;
    }

    fn clock(&mut self) -> Duration {
        self.now = self.now.max(self.origin.elapsed());
        self.now
    }

    pub fn presence(&self) -> f64 {
        self.presence.value(self.now)
    }

    /// Whether the buttons answer: the sheet has been there for `ARMING`.
    pub fn armed(&self) -> bool {
        self.since
            .is_some_and(|since| self.now.saturating_sub(since) >= look::ARMING)
    }

    fn animating(&self) -> bool {
        !self.presence.is_done(self.now, look::PRECISION) || !self.armed()
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let frames = match self.animating() {
            true => window::frames().map(Message::Frame),
            false => Subscription::none(),
        };
        Subscription::batch([event::listen_with(on_event), frames])
    }

    /// The application's name, or « Une application ».
    pub fn app(&self) -> String {
        sherlock_ui::screen_share::app_name(&self.request.app_id)
            .map_or_else(|| texts::SOME_APP.get().to_owned(), str::to_owned)
    }

    fn kind(&self) -> Kind {
        self.request.kind.unwrap_or(Kind::Other)
    }

    /// The title: ours for what we know, the portal's otherwise.
    pub fn title(&self) -> String {
        if let Some(title) = texts::title(self.kind()) {
            return title.get().to_owned();
        }
        match self.request.title.is_empty() {
            true => texts::TITLE.get().to_owned(),
            false => self.request.title.clone(),
        }
    }

    /// The sentences under the title: ours, or what the portal says.
    pub fn needed(&self) -> Vec<String> {
        if let Some(needed) = texts::needed(self.kind(), &self.app()) {
            let mut lines = vec![needed];
            if self.kind() == Kind::Account {
                // Who the application is told, then why it says it asks, as its own words.
                if !self.request.subtitle.is_empty() {
                    lines.push(texts::shared(&self.request.subtitle));
                }
                if !self.request.body.is_empty() {
                    lines.push(texts::reason(&self.request.body));
                }
            }
            return lines;
        }
        [&self.request.subtitle, &self.request.body]
            .into_iter()
            .filter(|line| !line.is_empty())
            .cloned()
            .collect()
    }

    /// The buttons' labels, « Refuser » then « Autoriser »: ours for what we know, the
    /// portal's when it gives some.
    pub fn labels(&self) -> (&str, &str) {
        let ours = (texts::DENY.get(), texts::allow(self.kind()).get());
        if self.request.kind.is_some() {
            return ours;
        }
        fn or<'a>(given: &'a str, ours: &'a str) -> &'a str {
            match given.is_empty() {
                true => ours,
                false => given,
            }
        }
        (
            or(&self.request.deny, ours.0),
            or(&self.request.allow, ours.1),
        )
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Surface(_) => {
                let now = self.clock();
                self.presence = Animation::new(look::OPEN_SPRING, 0.0, 1.0, now);
                self.since = Some(now);
            }
            Message::Frame(at) => {
                self.now = self.now.max(at.saturating_duration_since(self.origin));
                if let Some(answer) = self.answer
                    && self.presence.is_done(self.now, look::PRECISION)
                {
                    write_answer(answer);
                    return iced::exit();
                }
            }
            Message::Allow | Message::Deny if self.answer.is_some() => {}
            // Refusing is never held back; allowing waits for the sheet to have been seen.
            Message::Allow if self.armed() => self.close(true),
            Message::Allow => {}
            Message::Deny => self.close(false),
            Message::Focus(direction) => return focus::advance(direction),
            _ => {}
        }
        Task::none()
    }

    /// The answer given, if any.
    pub fn answer(&self) -> Option<bool> {
        self.answer
    }

    /// Fades the sheet out; the answer is written at the last frame.
    fn close(&mut self, answer: bool) {
        let now = self.clock();
        self.presence.retarget(now, 0.0);
        self.answer = Some(answer);
    }

    pub fn view(&self, _id: Id) -> Element<'_, Message> {
        let shown = self.presence().clamp(0.0, 1.0) as f32;
        let scale = look::OPEN_SCALE + (1.0 - look::OPEN_SCALE) * shown;
        let card = reveal(self.view_card()).scale(scale, (0.5, 0.5));
        let veil = container(card)
            .center(Length::Fill)
            .padding(look::ROOM)
            .style(theme::scrim);
        reveal(veil).opacity(shown).into()
    }

    /// The card: the glyph of what is asked, the title, the sentences, the two buttons.
    pub fn view_card(&self) -> Element<'_, Message> {
        let p = color::palette();
        let glyph = container(ui::icon(self.kind().glyph(), look::GLYPH, p.accent_text))
            .center(look::ICON)
            .style(move |_: &iced::Theme| container::Style {
                background: Some(iced::Background::Color(p.field.into())),
                border: iced::border::rounded(look::ICON / 2.0),
                ..container::Style::default()
            });
        let title = text(self.title())
            .font(typography::TITLE)
            .size(typography::TITLE_SMALL_SIZE)
            .align_x(Alignment::Center)
            .width(Length::Fill);
        let mut head = column![title]
            .spacing(look::TITLE_GAP)
            .align_x(Alignment::Center);
        for line in self.needed() {
            head = head.push(
                ui::description(line)
                    .align_x(Alignment::Center)
                    .width(Length::Fill),
            );
        }
        let (deny, allow) = self.labels();
        let allowing = (self.armed() && self.answer.is_none()).then_some(Message::Allow);
        let denying = self.answer.is_none().then_some(Message::Deny);
        let buttons = row![
            Space::new().width(Length::Fill),
            ui::secondary_button(deny, denying),
            ui::primary_button(allow, allowing),
        ]
        .spacing(metrics::BUTTON_STACK_GAP)
        .align_y(Alignment::Center);
        let content = column![container(glyph).center_x(Length::Fill), head, buttons]
            .spacing(look::GAP + metrics::GAP_TIGHT);
        let card = container(content)
            .width(look::WIDTH)
            .padding(look::PADDING)
            .style(theme::glass);
        // Glass, the desktop blurred behind it, over its shadow.
        let glass = sherlock_ui::glass::glass(card, metrics::PANEL_RADIUS);
        shadowed(glass, metrics::PANEL_RADIUS, Elevation::Panel).into()
    }
}

/// `allow` on the standard output when the user allowed; nothing otherwise.
fn write_answer(allowed: bool) {
    use std::io::Write as _;
    if allowed {
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "allow");
        let _ = out.flush();
    }
}

pub fn on_event(event: Event, _: event::Status, _: Id) -> Option<Message> {
    let Event::Keyboard(event) = event else {
        return None;
    };
    if let keyboard::Event::KeyPressed {
        key: keyboard::Key::Named(Named::Escape),
        ..
    } = event
    {
        return Some(Message::Deny);
    }
    focus::tab(event).map(Message::Focus)
}

/// Runs the sheet for `request` until the user allows or refuses.
pub fn run(request: Request) -> Result<(), Error> {
    let connection = connect()?;
    apply_theme();
    let first = std::sync::Mutex::new(Some(Sheet::new(request)));
    let boot = move || {
        let sheet = first.lock().ok().and_then(|mut sheet| sheet.take());
        (
            sheet.unwrap_or_else(|| Sheet::new(Request::default())),
            Task::none(),
        )
    };
    let layer = LayerShellSettings {
        anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
        layer: Layer::Overlay,
        size: LayerSize::FILL,
        exclusive_zone: -1,
        keyboard_interactivity: KeyboardInteractivity::Exclusive,
        start_mode: StartMode::Active,
        ..LayerShellSettings::default()
    };
    iced_exwlshell::daemon(boot, || String::from(NAMESPACE), Sheet::update, Sheet::view)
        .theme(|_: &Sheet, _| Some(theme::theme()))
        .style(|_, _| iced::theme::Style {
            background_color: color::TRANSPARENT.into(),
            text_color: color::palette().text_primary.into(),
        })
        .subscription(Sheet::subscription)
        .on_new_shell(|info: ShellInfo| {
            (info.shell == ShellType::LayerShell).then_some(Message::Surface(info.window))
        })
        .settings(iced::Settings {
            fonts: typography::FONTS.map(std::borrow::Cow::Borrowed).to_vec(),
            default_font: typography::UI,
            default_text_size: typography::UI_SIZE.into(),
            ..iced::Settings::default()
        })
        .wl_settings(ExWlSettings {
            with_connection: Some(connection.into()),
            layer_settings: layer,
            ..ExWlSettings::default()
        })
        .run()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced_test::simulator::Simulator;
    use sherlock_ui::color::Theme;
    use sherlock_ui::i18n::{Language, set_thread_language};

    fn settings() -> iced::Settings {
        iced::Settings {
            fonts: typography::FONTS.map(std::borrow::Cow::Borrowed).to_vec(),
            default_font: typography::UI,
            default_text_size: typography::UI_SIZE.into(),
            ..iced::Settings::default()
        }
    }

    /// A fictitious application that asks for the microphone, as the portal asks it.
    fn microphone() -> Request {
        Request {
            app_id: String::from("org.example.Appels"),
            kind: Some(Kind::Microphone),
            title: String::from("Turn On Microphone?"),
            subtitle: String::from("Appels wants to use your microphone."),
            body: String::from("Access to your microphone can be changed at any time."),
            allow: String::new(),
            deny: String::new(),
        }
    }

    /// The sheet of `request`, its surface there since `seen`.
    fn shown(request: Request, seen: Duration) -> Sheet {
        let mut sheet = Sheet::new(request);
        let start = Duration::from_secs(5);
        sheet.at(start);
        let _ = sheet.update(Message::Surface(Id::unique()));
        sheet.at(start + seen);
        sheet
    }

    #[test]
    fn what_we_know_is_asked_in_our_words_and_the_rest_in_the_portal_s() {
        set_thread_language(Some(Language::French));
        let sheet = shown(microphone(), Duration::from_secs(2));
        assert_eq!(sheet.title(), "Accès au micro");
        assert_eq!(sheet.needed(), ["Appels demande à utiliser le micro."]);
        assert_eq!(sheet.labels(), ("Refuser", "Autoriser"));
        let mut ui = Simulator::with_size(settings(), (1280.0, 720.0), sheet.view(Id::unique()));
        for said in [
            "Accès au micro",
            "Appels demande à utiliser le micro.",
            "Refuser",
            "Autoriser",
        ] {
            assert!(ui.find(said).is_ok(), "{said}");
        }
        // Nothing of the portal's own sentence, in another voice and language.
        assert!(ui.find("Turn On Microphone?").is_err());
        drop(ui);
        for (kind, title, needed) in [
            (
                Kind::Camera,
                "Accès à la caméra",
                "Appels demande à utiliser la caméra.",
            ),
            (
                Kind::Speakers,
                "Accès aux haut-parleurs",
                "Appels demande à utiliser les haut-parleurs.",
            ),
            (
                Kind::Location,
                "Accès à ta position",
                "Appels demande à connaître ta position.",
            ),
        ] {
            let request = Request {
                kind: Some(kind),
                ..microphone()
            };
            let sheet = shown(request, Duration::ZERO);
            assert_eq!(
                (sheet.title().as_str(), sheet.needed()[0].as_str()),
                (title, needed)
            );
        }
        // An application without a name.
        let nameless = Request {
            app_id: String::new(),
            ..microphone()
        };
        assert_eq!(
            shown(nameless, Duration::ZERO).needed(),
            ["Une application demande à utiliser le micro."]
        );
        // A question we have no words for: the portal's title, its sentences and its labels.
        let other = Request {
            kind: None,
            title: String::from("Set Background?"),
            allow: String::from("Set"),
            ..microphone()
        };
        let sheet = shown(other, Duration::ZERO);
        assert_eq!(sheet.title(), "Set Background?");
        assert_eq!(
            sheet.needed(),
            [
                "Appels wants to use your microphone.",
                "Access to your microphone can be changed at any time."
            ]
        );
        assert_eq!(sheet.labels(), ("Refuser", "Set"));
        // And one that says nothing at all.
        let sheet = shown(Request::default(), Duration::ZERO);
        assert_eq!(sheet.title(), "Autorisation demandée");
        assert!(sheet.needed().is_empty());
        set_thread_language(None);
    }

    /// The sheet comes over what the user was doing: nothing allows before it was seen, and
    /// nothing but « Autoriser ».
    #[test]
    fn allowing_waits_for_the_sheet_to_be_seen_and_refusing_never_does() {
        set_thread_language(Some(Language::French));
        // Just there: « Autoriser » is not alive, whatever sends its message.
        let mut sheet = shown(microphone(), Duration::from_millis(100));
        assert!(!sheet.armed());
        {
            let mut ui =
                Simulator::with_size(settings(), (1280.0, 720.0), sheet.view(Id::unique()));
            let _ = ui.click("Autoriser");
            assert!(ui.into_messages().next().is_none(), "not alive yet");
        }
        let _ = sheet.update(Message::Allow);
        assert_eq!(sheet.answer(), None);
        // « Refuser » and Escape answer at once.
        {
            let mut ui =
                Simulator::with_size(settings(), (1280.0, 720.0), sheet.view(Id::unique()));
            let _ = ui.click("Refuser");
            assert!(matches!(ui.into_messages().next(), Some(Message::Deny)));
        }
        let escape = Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(Named::Escape),
            modified_key: keyboard::Key::Named(Named::Escape),
            physical_key: keyboard::key::Physical::Code(keyboard::key::Code::Escape),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::default(),
            text: None,
            repeat: false,
        });
        assert!(matches!(
            on_event(escape, event::Status::Ignored, Id::unique()),
            Some(Message::Deny)
        ));
        // Enter is no answer: only a button under the focus takes it.
        let enter = Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(Named::Enter),
            modified_key: keyboard::Key::Named(Named::Enter),
            physical_key: keyboard::key::Physical::Code(keyboard::key::Code::Enter),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::default(),
            text: None,
            repeat: false,
        });
        assert!(on_event(enter, event::Status::Ignored, Id::unique()).is_none());
        let _ = sheet.update(Message::Deny);
        assert_eq!(sheet.answer(), Some(false));
        // An answer given is the answer: nothing after it changes it.
        sheet.at(Duration::from_secs(60));
        let _ = sheet.update(Message::Allow);
        assert_eq!(sheet.answer(), Some(false));

        // Seen for the delay: the click allows.
        let mut sheet = shown(microphone(), look::ARMING);
        assert!(sheet.armed());
        {
            let mut ui =
                Simulator::with_size(settings(), (1280.0, 720.0), sheet.view(Id::unique()));
            let _ = ui.click("Autoriser");
            assert!(matches!(ui.into_messages().next(), Some(Message::Allow)));
        }
        let _ = sheet.update(Message::Allow);
        assert_eq!(sheet.answer(), Some(true));
        // A sheet whose surface never came allows nothing.
        let mut sheet = Sheet::new(microphone());
        sheet.at(Duration::from_secs(60));
        let _ = sheet.update(Message::Allow);
        assert_eq!(sheet.answer(), None);
        set_thread_language(None);
    }

    /// The sheet as it shows: `access-sheet-dark`, `access-sheet-light`, in English
    /// (`access-sheet-english-dark`), and a question in the portal's own words
    /// (`access-sheet-other-light`).
    #[test]
    fn captures_of_the_access_sheet() {
        let capture = |name: &str, request: Request, theme: Theme, language: Language| {
            color::set_active(theme);
            set_thread_language(Some(language));
            let sheet = shown(request, Duration::from_secs(4));
            let backdrop = container(sheet.view(Id::unique()))
                .width(Length::Fill)
                .height(Length::Fill)
                .style(theme::desktop);
            let mut ui = Simulator::with_size(settings(), (960.0, 600.0), backdrop);
            let snapshot = ui.snapshot(&theme::theme()).expect("snapshot");
            // Where `visual-check` reads the captures: the target's `tmp` folder.
            let dir = std::env::var_os("CARGO_TARGET_DIR")
                .map_or_else(
                    || std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target"),
                    std::path::PathBuf::from,
                )
                .join("tmp");
            std::fs::create_dir_all(&dir).expect("captures folder");
            let written = dir.join(format!("{name}-tiny-skia.png"));
            let _ = std::fs::remove_file(&written);
            snapshot
                .matches_image(dir.join(format!("{name}.png")))
                .expect("screenshot written");
            assert!(std::fs::metadata(&written).map_or(0, |m| m.len()) > 2_000);
        };
        capture(
            "access-sheet-dark",
            microphone(),
            Theme::Dark,
            Language::French,
        );
        capture(
            "access-sheet-light",
            Request {
                kind: Some(Kind::Camera),
                ..microphone()
            },
            Theme::Light,
            Language::French,
        );
        capture(
            "access-sheet-english-dark",
            Request {
                kind: Some(Kind::Location),
                ..microphone()
            },
            Theme::Dark,
            Language::English,
        );
        capture(
            "access-sheet-other-light",
            Request {
                kind: None,
                title: String::from("Set Background?"),
                subtitle: String::from("Appels wants to set the desktop background."),
                body: String::new(),
                allow: String::from("Set"),
                ..microphone()
            },
            Theme::Light,
            Language::French,
        );
        // The account's information (lot UX-07b), in each theme.
        capture(
            "access-sheet-account-dark",
            account("Pour ton profil"),
            Theme::Dark,
            Language::French,
        );
        capture(
            "access-sheet-account-light",
            account("Pour ton profil"),
            Theme::Light,
            Language::French,
        );
        color::set_active(Theme::Dark);
        set_thread_language(None);
    }

    /// The account's information, as the account backend asks it (lot UX-07b).
    fn account(reason: &str) -> Request {
        Request {
            app_id: String::from("org.example.Appels"),
            kind: Some(Kind::Account),
            subtitle: String::from("Camille Martin (camille)"),
            body: reason.to_owned(),
            ..Request::default()
        }
    }

    /// Lot UX-07b: the account's information is asked in our words, with who would be told
    /// and why the application says it asks; the button says « Partager ». Its captures are
    /// with the sheet's others: `access-sheet-account-dark`, `access-sheet-account-light`.
    #[test]
    fn the_account_s_information_says_who_is_told_and_why() {
        set_thread_language(Some(Language::French));
        let sheet = shown(account("Pour ton profil"), Duration::from_secs(2));
        assert_eq!(sheet.title(), "Informations de ton compte");
        assert_eq!(
            sheet.needed(),
            [
                "Appels demande ton nom et ta photo de profil.",
                "Sera partagé\u{a0}: Camille Martin (camille)",
                "Ce que dit l'application\u{a0}: «\u{a0}Pour ton profil\u{a0}»",
            ]
        );
        assert_eq!(sheet.labels(), ("Refuser", "Partager"));
        // No reason given: no line for it.
        let sheet = shown(account(""), Duration::from_secs(2));
        assert_eq!(sheet.needed().len(), 2);
        // The portal's labels are never taken for this question, ours are.
        let labelled = Request {
            allow: String::from("OK"),
            deny: String::from("No"),
            ..account("")
        };
        let sheet = shown(labelled, Duration::from_secs(2));
        assert_eq!(sheet.labels(), ("Refuser", "Partager"));
        set_thread_language(Some(Language::English));
        let sheet = shown(account("For your profile"), Duration::from_secs(2));
        assert_eq!(sheet.title(), "Your account's information");
        assert_eq!(sheet.labels(), ("Refuse", "Share"));
        assert_eq!(
            sheet.needed()[2],
            "What the application says: “For your profile”"
        );
        set_thread_language(None);
    }
}
