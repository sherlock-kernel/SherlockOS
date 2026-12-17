//! The access sheet (`sherlock-portal --ask`, lot UX-07a): a surface of the layer `overlay`
//! that covers the screen and takes the keyboard, a sheet of glass in its middle, as the
//! password sheet. It says who asks and what, in our words when the question is one we know
//! (the microphone, the camera, the speakers, the position), in the portal's otherwise.
//!
//! Nothing allows but a click on « Autoriser », and not at once (`look::ARMING`): the sheet
//! comes over what the user was doing. Escape refuses; Enter does nothing unless Tab put the
//! focus on a button.
//!
//! « Ouvrir avec » (lot UX-07c) is the same sheet with a list: the applications that can
//! open a file or a link, the last one chosen first under the eye. A click or the arrows
//! choose, « Ouvrir » or Enter opens, after the same delay; the sheet then writes
//! `open <id>`.

use std::time::{Duration, Instant};

use iced::keyboard::{self, key::Named};
use iced::widget::{Space, button, column, container, row, scrollable, svg, text};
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
use sherlock_ui::icon::Icon;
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
    /// « Ouvrir avec »: the application of this row is the chosen one.
    Choose(usize),
    /// An arrow: the choice moves by that many rows.
    Move(isize),
    /// Enter, away from a button: opens with the chosen application.
    Confirm,
}

/// The list of applications, for the scroll that follows the arrows.
const CHOICES: &str = "access-choices";

pub struct Sheet {
    pub request: Request,
    presence: Animation,
    origin: Instant,
    now: Duration,
    /// When the surface came, on the sheet's clock: the buttons answer `ARMING` later.
    since: Option<Duration>,
    /// The answer, once given: written when the sheet has left.
    answer: Option<bool>,
    /// « Ouvrir avec »: the row of the chosen application.
    selected: usize,
}

impl Sheet {
    pub fn new(request: Request) -> Self {
        // The last choice, when it is still offered; the first application otherwise.
        let selected = request
            .choices
            .iter()
            .position(|choice| choice.id == request.chosen)
            .unwrap_or(0);
        Self {
            selected,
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

    /// Whether the sheet is « Ouvrir avec »: a list to choose from.
    pub fn choosing(&self) -> bool {
        self.kind() == Kind::Open && !self.request.choices.is_empty()
    }

    /// The id of the chosen application, for « Ouvrir avec ».
    pub fn chosen(&self) -> Option<&str> {
        self.choosing()
            .then(|| self.request.choices.get(self.selected))
            .flatten()
            .map(|choice| choice.id.as_str())
    }

    /// What the sheet writes when it leaves: `allow`, `open <id>`, or nothing.
    pub fn word(&self) -> Option<String> {
        if self.answer != Some(true) {
            return None;
        }
        match self.kind() {
            Kind::Open => self.chosen().map(|id| format!("open {id}")),
            _ => Some(String::from("allow")),
        }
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
        if self.kind() == Kind::Open {
            // What is opened, named by the portal: a file's name, or nothing.
            return vec![texts::open_what(&self.request.subtitle)];
        }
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
        let ours = (
            texts::deny(self.kind()).get(),
            texts::allow(self.kind()).get(),
        );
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
                if self.answer.is_some() && self.presence.is_done(self.now, look::PRECISION) {
                    write_answer(self.word());
                    return iced::exit();
                }
            }
            Message::Allow
            | Message::Deny
            | Message::Confirm
            | Message::Choose(_)
            | Message::Move(_)
                if self.answer.is_some() => {}
            // « Ouvrir avec »: a click chooses, the arrows move the choice and the list
            // follows; Enter opens as « Ouvrir » does. Enter answers no permission.
            Message::Choose(row) if row < self.request.choices.len() => self.selected = row,
            Message::Move(by) if self.choosing() => {
                let last = self.request.choices.len().saturating_sub(1);
                self.selected = self.selected.saturating_add_signed(by).min(last);
                let y = look::choices_scroll(self.selected, self.request.choices.len());
                return iced::widget::operation::scroll_to(
                    iced::advanced::widget::Id::new(CHOICES),
                    scrollable::AbsoluteOffset {
                        x: None,
                        y: Some(y),
                    },
                );
            }
            Message::Confirm if self.choosing() && self.armed() => self.close(true),
            Message::Confirm | Message::Choose(_) | Message::Move(_) => {}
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
            .font(typography::title())
            .size(typography::title_small_size())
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
        let mut content = column![container(glyph).center_x(Length::Fill), head]
            .spacing(look::GAP + metrics::GAP_TIGHT);
        if self.choosing() {
            content = content.push(self.view_choices());
        }
        let content = content.push(buttons);
        let card = container(content)
            .width(look::WIDTH)
            .padding(look::PADDING)
            .style(theme::glass);
        // Glass, the desktop blurred behind it, over its shadow.
        let glass = sherlock_ui::glass::glass(card, metrics::PANEL_RADIUS);
        shadowed(glass, metrics::PANEL_RADIUS, Elevation::Panel).into()
    }
}

impl Sheet {
    /// The applications to choose from: an icon and a name a row, the chosen one marked;
    /// more than `look::CHOICES_SHOWN` scroll.
    fn view_choices(&self) -> Element<'_, Message> {
        let p = color::palette();
        let mut rows = column![].spacing(metrics::GAP_TIGHT);
        for (index, choice) in self.request.choices.iter().enumerate() {
            let chosen = index == self.selected;
            let picture: Element<'_, Message> = match choice.icon.is_empty() {
                false => sherlock_ui::raster::app_icon(
                    &svg::Handle::from_path(&choice.icon),
                    look::CHOICE_ICON,
                )
                .into(),
                // An application without an icon: the glyph of the applications.
                true => container(ui::icon(Icon::Grid, metrics::LIST_ICON, p.text_secondary))
                    .center(look::CHOICE_ICON)
                    .into(),
            };
            let name = match choice.name.is_empty() {
                true => choice.id.as_str(),
                false => choice.name.as_str(),
            };
            let mut line = row![picture, ui::ellipsis(name).width(Length::Fill)]
                .spacing(metrics::GAP_ICON)
                .align_y(Alignment::Center);
            if chosen {
                line = line.push(ui::icon(
                    Icon::Check,
                    metrics::ICON_SIZE_SMALL,
                    p.accent_text,
                ));
            }
            let entry = button(line)
                .padding(look::CHOICE_PADDING)
                .width(Length::Fill)
                .on_press_maybe(self.answer.is_none().then_some(Message::Choose(index)))
                .style(theme::menu_item);
            // It sinks under a press, as the kit's controls do (lot UX-32c).
            let entry = ui::pressable(entry, self.answer.is_none());
            rows = rows.push(container(entry).style(theme::list_row(chosen)));
        }
        let count = self.request.choices.len();
        scrollable(rows)
            .id(iced::advanced::widget::Id::new(CHOICES))
            .height(look::choices_height(count))
            .into()
    }
}

/// The sheet's word on the standard output: `allow`, `open <id>`; nothing for a refusal.
fn write_answer(word: Option<String>) {
    use std::io::Write as _;
    if let Some(word) = word {
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "{word}");
        let _ = out.flush();
    }
}

pub fn on_event(event: Event, status: event::Status, _: Id) -> Option<Message> {
    let Event::Keyboard(event) = event else {
        return None;
    };
    if let keyboard::Event::KeyPressed {
        key: keyboard::Key::Named(named),
        ..
    } = &event
    {
        match named {
            Named::Escape => return Some(Message::Deny),
            Named::ArrowUp => return Some(Message::Move(-1)),
            Named::ArrowDown => return Some(Message::Move(1)),
            // Enter on a button is the button's; elsewhere it opens with the chosen
            // application, and answers no permission (`Sheet::update`).
            Named::Enter if status == event::Status::Ignored => return Some(Message::Confirm),
            _ => {}
        }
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
            default_font: typography::ui(),
            default_text_size: typography::ui_size().into(),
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
            default_font: typography::ui(),
            default_text_size: typography::ui_size().into(),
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
            ..Request::default()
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
        assert!(matches!(
            on_event(enter.clone(), event::Status::Ignored, Id::unique()),
            Some(Message::Confirm)
        ));
        let _ = sheet.update(Message::Confirm);
        assert_eq!(sheet.answer(), None, "Enter answers no permission");
        assert!(on_event(enter, event::Status::Captured, Id::unique()).is_none());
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
        // « Ouvrir avec » (lot UX-07c), in each theme: the last choice is the chosen one.
        capture(
            "access-sheet-open-dark",
            open_with(),
            Theme::Dark,
            Language::French,
        );
        capture(
            "access-sheet-open-light",
            open_with(),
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

    /// « Ouvrir avec » as the application chooser asks it (lot UX-07c): three applications
    /// with the kit's own icons, one without, the second chosen last time.
    fn open_with() -> Request {
        let icon = |name: &str| {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../sherlock-ui/icons/hicolor/scalable/apps")
                .join(name);
            assert!(path.is_file(), "{name}");
            path.display().to_string()
        };
        let choice = |id: &str, name: &str, icon: String| crate::access::Choice {
            id: id.to_owned(),
            name: name.to_owned(),
            icon,
        };
        Request {
            app_id: String::from("org.example.Appels"),
            kind: Some(Kind::Open),
            subtitle: String::from("rapport.pdf"),
            choices: vec![
                choice("evidence", "Evidence", icon("evidence.svg")),
                choice("sherlock-app", "Sherlock", icon("sherlock-app.svg")),
                choice("inquiry", "Inquiry", icon("inquiry.svg")),
                choice("org.example.Lecteur", "Lecteur de documents", String::new()),
            ],
            chosen: String::from("sherlock-app"),
            ..Request::default()
        }
    }

    fn key(named: Named, code: keyboard::key::Code) -> Event {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(named),
            modified_key: keyboard::Key::Named(named),
            physical_key: keyboard::key::Physical::Code(code),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::default(),
            text: None,
            repeat: false,
        })
    }

    /// Lot UX-07c: the applications are listed with the last choice chosen; a click or the
    /// arrows choose, « Ouvrir » and Enter open once the sheet has been seen, and the sheet's
    /// word names the application. Captures `access-sheet-open-dark` and `-light`.
    #[test]
    fn open_with_lists_the_applications_and_opens_with_the_chosen_one() {
        set_thread_language(Some(Language::French));
        let mut sheet = shown(open_with(), Duration::from_millis(100));
        assert!(sheet.choosing());
        assert_eq!(sheet.title(), "Ouvrir avec");
        assert_eq!(
            sheet.needed(),
            ["Choisis l'application qui ouvre «\u{a0}rapport.pdf\u{a0}»."]
        );
        assert_eq!(sheet.labels(), ("Annuler", "Ouvrir"));
        // The last choice is the chosen one; every application is a row.
        assert_eq!(sheet.chosen(), Some("sherlock-app"));
        {
            let mut ui =
                Simulator::with_size(settings(), (1280.0, 720.0), sheet.view(Id::unique()));
            for name in ["Evidence", "Sherlock", "Inquiry", "Lecteur de documents"] {
                assert!(ui.find(name).is_ok(), "{name}");
            }
            let _ = ui.click("Inquiry");
            assert!(matches!(
                ui.into_messages().next(),
                Some(Message::Choose(2))
            ));
        }
        let _ = sheet.update(Message::Choose(2));
        assert_eq!(sheet.chosen(), Some("inquiry"));
        // A row that is not there chooses nothing.
        let _ = sheet.update(Message::Choose(40));
        assert_eq!(sheet.chosen(), Some("inquiry"));
        // The arrows move the choice and stop at the ends.
        let down = on_event(
            key(Named::ArrowDown, keyboard::key::Code::ArrowDown),
            event::Status::Ignored,
            Id::unique(),
        );
        assert!(matches!(down, Some(Message::Move(1))), "{down:?}");
        let up = on_event(
            key(Named::ArrowUp, keyboard::key::Code::ArrowUp),
            event::Status::Ignored,
            Id::unique(),
        );
        assert!(matches!(up, Some(Message::Move(-1))), "{up:?}");
        let _ = sheet.update(Message::Move(1));
        assert_eq!(sheet.chosen(), Some("org.example.Lecteur"));
        let _ = sheet.update(Message::Move(1));
        assert_eq!(sheet.chosen(), Some("org.example.Lecteur"));
        for _ in 0..9 {
            let _ = sheet.update(Message::Move(-1));
        }
        assert_eq!(sheet.chosen(), Some("evidence"));
        // Not seen long enough: neither « Ouvrir » nor Enter opens; nothing is written.
        assert!(!sheet.armed());
        let _ = sheet.update(Message::Allow);
        let _ = sheet.update(Message::Confirm);
        assert_eq!(sheet.answer(), None);
        assert_eq!(sheet.word(), None);
        // Seen: Enter opens with the chosen application, and the word names it.
        let mut sheet = shown(open_with(), look::ARMING);
        let _ = sheet.update(Message::Move(1));
        let _ = sheet.update(Message::Confirm);
        assert_eq!(sheet.answer(), Some(true));
        assert_eq!(sheet.word().as_deref(), Some("open inquiry"));
        // The choice no longer moves once the answer is given.
        let _ = sheet.update(Message::Choose(0));
        assert_eq!(sheet.word().as_deref(), Some("open inquiry"));
        // « Ouvrir » does the same; « Annuler » and Escape write nothing.
        let mut sheet = shown(open_with(), look::ARMING);
        {
            let mut ui =
                Simulator::with_size(settings(), (1280.0, 720.0), sheet.view(Id::unique()));
            let _ = ui.click("Ouvrir");
            assert!(matches!(ui.into_messages().next(), Some(Message::Allow)));
        }
        let _ = sheet.update(Message::Allow);
        assert_eq!(sheet.word().as_deref(), Some("open sherlock-app"));
        let mut sheet = shown(open_with(), look::ARMING);
        let _ = sheet.update(Message::Deny);
        assert_eq!(sheet.answer(), Some(false));
        assert_eq!(sheet.word(), None);
        // A last choice that is no longer offered: the first application.
        let gone = Request {
            chosen: String::from("org.example.Parti"),
            ..open_with()
        };
        assert_eq!(Sheet::new(gone).chosen(), Some("evidence"));
        // No name of what is opened: the plain sentence. A permission writes its own word.
        let nameless = Request {
            subtitle: String::new(),
            ..open_with()
        };
        assert_eq!(
            Sheet::new(nameless).needed(),
            ["Choisis l'application à utiliser."]
        );
        let mut permission = shown(microphone(), look::ARMING);
        assert!(!permission.choosing());
        let _ = permission.update(Message::Allow);
        assert_eq!(permission.word().as_deref(), Some("allow"));
        set_thread_language(Some(Language::English));
        let sheet = shown(open_with(), look::ARMING);
        assert_eq!(sheet.title(), "Open with");
        assert_eq!(sheet.labels(), ("Cancel", "Open"));
        assert_eq!(
            sheet.needed(),
            ["Choose the application that opens “rapport.pdf”."]
        );
        set_thread_language(None);
    }
}
