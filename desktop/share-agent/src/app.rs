//! The sheets of the agent (ADR 0072): before a window that cuts the Wi-Fi, for each request
//! (who sends, what, the preview, « Accepter » / « Refuser »), and before stopping with a file
//! under way. They are drawn as the password sheet is (`sherlock_ui::access`): glass over a
//! veil, a disc, a title, two buttons. One shows at a time; the others wait under it.
//!
//! The same window receives from Android devices (lot AN-13): a Quick Share request shows its
//! four digits, as large as a Bluetooth code, to be compared with the device's; when one card
//! cannot do both, a sheet asks which devices to receive from.
//!
//! Nothing is accepted by accident: « Accepter » and « Activer » answer only once the sheet has
//! shown for `access::ARMING`; Escape and the other button refuse at any time; a sheet that goes
//! (its request withdrawn, its time over) is a refusal, said by the agent.

use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use iced::keyboard::{self, key::Named};
use iced::widget::{Space, column, container, image, row, text};
use iced::window::{self, Id};
use iced::{Alignment, Element, Event, Length, Subscription, Task, event};
use iced_exwlshell::to_layer_message;
use owly_session::clean;
use owly_session::event::Request;
use sherlock_ui::access as look;
use sherlock_ui::animated::reveal;
use sherlock_ui::component as ui;
use sherlock_ui::focus;
use sherlock_ui::icon::Icon;
use sherlock_ui::motion::{self, Animation, Ease, Fade};
use sherlock_ui::share::{self as shown, text as texts};
use sherlock_ui::surface::{Elevation, shadowed};
use sherlock_ui::{color, metrics, typography};

use crate::controller::{Choice, Command, Show};
use crate::nearby;
use crate::outgoing::{Apple, Shown};

#[to_layer_message(multi)]
#[derive(Debug, Clone)]
pub enum Message {
    /// What the agent asks to show.
    Show(Show),
    /// A surface iced_exwlshell made.
    Surface(Id),
    /// « Activer », « Accepter », « Arrêter ».
    Primary,
    /// « Annuler », « Refuser », « Continuer », and Escape.
    Secondary,
    /// A device of the picker.
    Pick(String),
    /// A row of the sheet that asks which devices to receive from.
    Choose(Choice),
    Focus(focus::Direction),
    Frame(Instant),
    Theme(color::Theme),
}

/// The preview of a request.
#[derive(Debug, Clone)]
pub enum Preview {
    /// Being decoded.
    Coming,
    Shown(image::Handle),
    /// None was sent, or it did not decode.
    Unavailable,
}

/// A sheet.
#[derive(Debug, Clone)]
pub enum Card {
    Confirm {
        minutes: u64,
    },
    Request {
        request: Request,
        preview: Preview,
    },
    AskStop,
    /// The picker or the progress of a sending.
    Send(Shown),
    /// Which devices to receive from (lot AN-13), AirDrop's window lasting `minutes`.
    Choose {
        minutes: u64,
    },
    /// A Quick Share request.
    Nearby(nearby::Request),
}

impl Card {
    /// The answers of its two buttons, the main one first.
    fn answers(&self) -> (Option<Command>, Option<Command>) {
        match self {
            Card::Confirm { .. } => (Some(Command::Confirm(true)), Some(Command::Confirm(false))),
            Card::Request { request, .. } => (
                Some(Command::Answer {
                    id: request.id,
                    accept: true,
                }),
                Some(Command::Answer {
                    id: request.id,
                    accept: false,
                }),
            ),
            // « Continuer »: nothing to say.
            Card::AskStop => (Some(Command::StopConfirmed), None),
            // « Chercher de nouveau » once the looking ended; « Annuler ».
            // « Chercher les appareils Apple » too (lot AN-10): the same command.
            Card::Send(Shown::Picker {
                searching,
                apple,
                quick,
                ..
            }) => (
                (!searching && (*apple != Apple::None || *quick)).then_some(Command::SearchAgain),
                Some(Command::CancelSend),
            ),
            Card::Send(Shown::Progress { .. }) => (None, Some(Command::CancelSend)),
            // « Retour » to the list; « Annuler ».
            Card::Send(Shown::Code { .. }) => (Some(Command::HideCode), Some(Command::CancelSend)),
            // The rows choose; « Annuler ».
            Card::Choose { .. } => (None, Some(Command::Choose(Choice::Cancel))),
            Card::Nearby(request) => (
                Some(Command::NearbyAnswer {
                    id: request.id,
                    accept: true,
                }),
                Some(Command::NearbyAnswer {
                    id: request.id,
                    accept: false,
                }),
            ),
        }
    }

    fn same(&self, other: &Card) -> bool {
        match (self, other) {
            (Card::Request { request: a, .. }, Card::Request { request: b, .. }) => a.id == b.id,
            (Card::Nearby(a), Card::Nearby(b)) => a.id == b.id,
            (Card::Confirm { .. }, Card::Confirm { .. })
            | (Card::Choose { .. }, Card::Choose { .. })
            | (Card::AskStop, Card::AskStop)
            | (Card::Send(_), Card::Send(_)) => true,
            _ => false,
        }
    }
}

/// The sheets' surface and what it shows.
/// The QR code's side, its white margin outside (lot AN-15).
const CODE_SIZE: f32 = 208.0;

pub struct Sheet {
    commands: Sender<Command>,
    pub surface: Option<Id>,
    /// The surface has no alpha (software rendering): a plain background.
    pub opaque: bool,
    warming: Option<(Id, u8)>,
    /// The sheets, the one shown last.
    pub cards: Vec<Card>,
    /// When the sheet on top showed: its main button answers `ARMING` after.
    shown_at: Duration,
    opened: Animation,
    closing: Option<Fade>,
    origin: Instant,
    now: Duration,
    /// The QR code of the sheet `Shown::Code`, encoded once (lot AN-15).
    code: Option<(String, iced::widget::qr_code::Data)>,
}

impl Sheet {
    pub fn new(commands: Sender<Command>) -> Sheet {
        Sheet {
            commands,
            surface: None,
            opaque: false,
            warming: None,
            cards: Vec::new(),
            shown_at: Duration::ZERO,
            opened: Animation::new(look::OPEN_SPRING, 1.0, 1.0, Duration::ZERO),
            closing: None,
            origin: Instant::now(),
            now: Duration::ZERO,
            code: None,
        }
    }

    pub fn warm_up(&mut self) -> Task<Message> {
        let (id, task) = Message::layershell_open(launcher::warm_surface(crate::NAMESPACE));
        self.warming = Some((id, 0));
        task
    }

    fn clock(&mut self) -> Duration {
        self.now = self.now.max(self.origin.elapsed());
        self.now
    }

    /// The clock set by a test.
    pub fn at(&mut self, now: Duration) {
        self.now = now;
    }

    pub fn presence(&self) -> f32 {
        let opened = self.opened.value(self.now).clamp(0.0, 1.0) as f32;
        self.closing
            .map_or(opened, |fade| opened * fade.value(self.now))
    }

    pub fn scale(&self) -> f32 {
        match self.closing {
            Some(fade) => look::CLOSE_SCALE + (1.0 - look::CLOSE_SCALE) * fade.value(self.now),
            None => {
                let opened = self.opened.value(self.now) as f32;
                look::OPEN_SCALE + (1.0 - look::OPEN_SCALE) * opened
            }
        }
    }

    /// Whether the main button answers yet.
    pub fn armed(&self) -> bool {
        self.now.saturating_sub(self.shown_at) >= look::ARMING
    }

    fn animating(&self) -> bool {
        self.warming.is_some()
            || (self.surface.is_some()
                && (self.closing.is_some()
                    || !self.opened.is_done(self.now, look::PRECISION)
                    || !self.armed()))
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let frames = match self.animating() {
            true => window::frames().map(Message::Frame),
            false => Subscription::none(),
        };
        Subscription::batch([
            Subscription::run(crate::shown).map(Message::Show),
            event::listen_with(on_event),
            frames,
            Subscription::run(launcher::appearance).map(Message::Theme),
        ])
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Show(show) => return self.show(show),
            Message::Surface(id) if Some(id) == self.surface => {
                let now = self.clock();
                let from = if motion::reduced() { 1.0 } else { 0.0 };
                self.opened = Animation::new(look::OPEN_SPRING, from, 1.0, now);
                self.shown_at = now;
            }
            Message::Primary => {
                self.clock();
                // « Chercher de nouveau »: the picker stays.
                if let Some(Card::Send(_)) = self.cards.last() {
                    if self.armed()
                        && let Some(Command::SearchAgain) =
                            self.cards.last().and_then(|c| c.answers().0)
                    {
                        let _ = self.commands.send(Command::SearchAgain);
                    }
                    return Task::none();
                }
                // The rows choose, not Enter.
                if let Some(Card::Choose { .. }) = self.cards.last() {
                    return Task::none();
                }
                if self.armed()
                    && let Some(card) = self.cards.pop()
                {
                    if let Some(command) = card.answers().0 {
                        let _ = self.commands.send(command);
                    }
                    return self.changed();
                }
            }
            Message::Pick(id) => {
                self.clock();
                if self.armed() && matches!(self.cards.last(), Some(Card::Send(_))) {
                    let _ = self.commands.send(Command::Pick(id));
                }
            }
            Message::Choose(choice) => {
                self.clock();
                if self.armed() && matches!(self.cards.last(), Some(Card::Choose { .. })) {
                    self.cards.pop();
                    let _ = self.commands.send(Command::Choose(choice));
                    return self.changed();
                }
            }
            Message::Secondary => {
                if let Some(card) = self.cards.pop() {
                    if let Some(command) = card.answers().1 {
                        let _ = self.commands.send(command);
                    }
                    return self.changed();
                }
            }
            Message::Focus(direction) => return focus::advance(direction),
            Message::Frame(at) => return self.frame(at),
            Message::Theme(theme) => color::set_active(theme),
            _ => {}
        }
        Task::none()
    }

    /// What the agent asks.
    pub fn show(&mut self, show: Show) -> Task<Message> {
        match show {
            Show::Confirm { minutes } => self.push(Card::Confirm { minutes }),
            Show::AskStop => self.push(Card::AskStop),
            Show::Request(request) => self.push(Card::Request {
                request,
                preview: Preview::Coming,
            }),
            Show::Preview(id, picture) => {
                for card in &mut self.cards {
                    if let Card::Request { request, preview } = card
                        && request.id == id
                    {
                        *preview = match &picture {
                            Some(p) => Preview::Shown(image::Handle::from_rgba(
                                p.width,
                                p.height,
                                p.rgba.clone(),
                            )),
                            None => Preview::Unavailable,
                        };
                    }
                }
                Task::none()
            }
            Show::CloseConfirm => self.remove(|card| matches!(card, Card::Confirm { .. })),
            Show::Send(shown) => {
                // The same sheet changing (a device found, the progress) does not arm again.
                if let Some(Card::Send(kept)) = self
                    .cards
                    .iter_mut()
                    .find(|card| matches!(card, Card::Send(_)))
                {
                    // Another face (the list, the QR code, the progress) arms again.
                    let other_face =
                        std::mem::discriminant(&*kept) != std::mem::discriminant(&shown);
                    *kept = shown.clone();
                    self.encode(&shown);
                    if other_face {
                        self.shown_at = self.clock();
                    }
                    return Task::none();
                }
                self.encode(&shown);
                self.push(Card::Send(shown))
            }
            Show::CloseSend => self.remove(|card| matches!(card, Card::Send(_))),
            Show::CloseRequest(id) => self
                .remove(|card| matches!(card, Card::Request { request, .. } if request.id == id)),
            Show::Choose { minutes } => self.push(Card::Choose { minutes }),
            Show::CloseChoose => self.remove(|card| matches!(card, Card::Choose { .. })),
            Show::NearbyRequest(request) => self.push(Card::Nearby(request)),
            Show::CloseNearby(id) => {
                self.remove(|card| matches!(card, Card::Nearby(request) if request.id == id))
            }
        }
    }

    /// Encodes the QR code of `shown` once, when it is a new one.
    fn encode(&mut self, shown: &Shown) {
        let Shown::Code { url, .. } = shown else {
            return;
        };
        if self.code.as_ref().is_some_and(|(kept, _)| kept == url) {
            return;
        }
        self.code = iced::widget::qr_code::Data::with_error_correction(
            url.as_bytes(),
            iced::widget::qr_code::ErrorCorrection::Medium,
        )
        .ok()
        .map(|data| (url.clone(), data));
    }

    fn push(&mut self, card: Card) -> Task<Message> {
        self.cards.retain(|kept| !kept.same(&card));
        self.cards.push(card);
        self.changed()
    }

    fn remove(&mut self, gone: impl Fn(&Card) -> bool) -> Task<Message> {
        let before = self.cards.len();
        self.cards.retain(|card| !gone(card));
        if self.cards.len() == before {
            return Task::none();
        }
        self.changed()
    }

    /// The sheet on top changed: it arms again; the surface comes or goes.
    fn changed(&mut self) -> Task<Message> {
        let now = self.clock();
        self.shown_at = now;
        if self.cards.is_empty() {
            if self.surface.is_none() {
                return Task::none();
            }
            if motion::reduced() {
                return self.remove_surface();
            }
            if self.closing.is_none() {
                self.closing = Some(Fade::eased(1.0, 0.0, now, look::CLOSE, Ease::InQuad));
            }
            return Task::none();
        }
        self.closing = None;
        if self.surface.is_some() {
            return Task::none();
        }
        let (id, open) = Message::layershell_open(crate::surface());
        self.surface = Some(id);
        self.opaque = sherlock_ui::surface::gpu_drawn() == Some(false);
        open
    }

    fn remove_surface(&mut self) -> Task<Message> {
        self.closing = None;
        self.surface
            .take()
            .map_or_else(Task::none, |id| Task::done(Message::RemoveWindow(id)))
    }

    fn frame(&mut self, at: Instant) -> Task<Message> {
        self.now = self.now.max(at.saturating_duration_since(self.origin));
        if let Some((id, seen)) = self.warming {
            if seen >= 1 {
                self.warming = None;
                return Task::done(Message::RemoveWindow(id));
            }
            self.warming = Some((id, seen + 1));
        }
        if self.closing.is_some_and(|fade| fade.is_done(self.now)) && self.cards.is_empty() {
            return self.remove_surface();
        }
        Task::none()
    }

    pub fn view(&self, id: Id) -> Element<'_, Message> {
        if self.warming.is_some_and(|(warm, _)| warm == id) {
            return view_warm_up();
        }
        self.view_sheet()
    }

    pub fn view_sheet(&self) -> Element<'_, Message> {
        let shown = self.presence();
        let card: Element<'_, Message> = match self.cards.last() {
            Some(card) => self.view_card(card),
            None => Space::new().into(),
        };
        let card = reveal(card).opacity(shown).scale(self.scale(), (0.5, 0.5));
        let opaque = self.opaque;
        let backdrop = move |_: &iced::Theme| {
            let p = color::palette();
            let fill = if opaque {
                p.desktop
            } else {
                color::Color {
                    a: p.scrim.a * shown,
                    ..p.scrim
                }
            };
            container::Style {
                background: Some(iced::Background::Color(fill.exact())),
                ..container::Style::default()
            }
        };
        container(card)
            .center(Length::Fill)
            .padding(look::ROOM)
            .style(backdrop)
            .into()
    }

    pub fn view_card<'a>(&'a self, card: &'a Card) -> Element<'a, Message> {
        let armed = self.armed();
        if let Card::Send(shown) = card {
            return self.view_send(shown);
        }
        if let Card::Choose { minutes } = card {
            return self.view_choose(*minutes);
        }
        let (glyph, title, mut body, main, other) = match card {
            Card::Confirm { minutes } => (
                Icon::Network,
                texts::CONFIRM_TITLE.get().to_owned(),
                vec![ui::description(texts::confirm_body(*minutes)).into()],
                texts::ACTIVATE.get(),
                texts::CANCEL.get(),
            ),
            Card::Request { request, preview } => (
                Icon::Download,
                texts::request_title(&request.sender, request.items.len() + request.more),
                vec![view_preview(preview), view_items(request)],
                texts::ACCEPT.get(),
                texts::REFUSE.get(),
            ),
            Card::Nearby(request) => (
                Icon::Phone,
                texts::nearby_title(&request.sender, request.count),
                vec![
                    view_code(&request.pin),
                    ui::description(texts::CODE_CHECK.get())
                        .align_x(Alignment::Center)
                        .into(),
                    view_names(&request.items, 0),
                ],
                texts::ACCEPT.get(),
                texts::REFUSE.get(),
            ),
            Card::AskStop => (
                Icon::Download,
                texts::STOP_TITLE.get().to_owned(),
                vec![ui::description(texts::STOP_BODY.get()).into()],
                texts::STOP.get(),
                texts::CONTINUE.get(),
            ),
            Card::Send(_) | Card::Choose { .. } => return Space::new().into(),
        };
        if let Card::Request { .. } | Card::Nearby(_) = card {
            body.push(ui::description(texts::WHERE.get()).into());
        }
        let p = color::palette();
        let disc = container(ui::icon(glyph, look::GLYPH, p.accent_text))
            .center(look::ICON)
            .style(move |_: &iced::Theme| container::Style {
                background: Some(iced::Background::Color(p.field.into())),
                border: iced::border::rounded(look::ICON / 2.0),
                ..container::Style::default()
            });
        let title = text(title)
            .font(typography::title())
            .size(typography::title_small_size())
            .align_x(Alignment::Center)
            .width(Length::Fill);
        let mut content = column![container(disc).center_x(Length::Fill), title]
            .spacing(look::TITLE_GAP)
            .align_x(Alignment::Center);
        for part in body {
            content = content.push(container(part).center_x(Length::Fill));
        }
        let buttons = row![
            Space::new().width(Length::Fill),
            ui::secondary_button(other, Some(Message::Secondary)),
            ui::primary_button(main, armed.then_some(Message::Primary)),
        ]
        .spacing(metrics::BUTTON_STACK_GAP)
        .align_y(Alignment::Center);
        let content = column![content, buttons].spacing(look::GAP);
        let card = container(content)
            .width(look::WIDTH)
            .padding(look::PADDING)
            .style(sherlock_ui::theme::glass);
        let glass = sherlock_ui::glass::glass(card, metrics::PANEL_RADIUS);
        shadowed(glass, metrics::PANEL_RADIUS, Elevation::Panel).into()
    }
}

impl Sheet {
    /// The picker of a sending, or its progress.
    fn view_send<'a>(&'a self, shown: &'a Shown) -> Element<'a, Message> {
        let armed = self.armed();
        let p = color::palette();
        let mut content = column![]
            .spacing(look::TITLE_GAP)
            .align_x(Alignment::Center);
        let title = |words: String| {
            text(words)
                .font(typography::title())
                .size(typography::title_small_size())
                .align_x(Alignment::Center)
                .width(Length::Fill)
        };
        let main: Option<(&str, Option<Message>)>;
        match shown {
            Shown::Picker {
                count,
                wifi_cut,
                phones,
                devices,
                searching,
                apple,
                nearby,
                quick,
            } => {
                content = content.push(title(texts::send_title(*count)));
                if *wifi_cut {
                    content = content.push(
                        ui::description(texts::SEND_WIFI.get())
                            .align_x(Alignment::Center)
                            .width(Length::Fill),
                    );
                }
                let mut list = column![].spacing(metrics::GAP_TIGHT).width(Length::Fill);
                // The Android phones linked first (lot AN-10), then the Apple devices found.
                let no_phone = phones.is_empty();
                let phones = phones.iter().map(|phone| {
                    let id = format!("{}{}", crate::outgoing::PHONE, phone.id);
                    (Icon::Phone, phone, id)
                });
                // Then the Android devices found through Quick Share (lot AN-14).
                let quicks = nearby
                    .iter()
                    .map(|device| (Icon::Phone, device, device.id.clone()));
                let apples = devices
                    .iter()
                    .map(|device| (Icon::Person, device, device.id.clone()));
                for (glyph, device, id) in phones.chain(quicks).chain(apples) {
                    let name = if device.name.is_empty() {
                        texts::SOMEONE.get().to_owned()
                    } else {
                        device.name.clone()
                    };
                    let row = row![
                        ui::icon(glyph, metrics::ICON_SIZE_SMALL, p.accent_text),
                        ui::body(name).wrapping(text::Wrapping::None),
                    ]
                    .spacing(metrics::GAP_ICON)
                    .align_y(Alignment::Center);
                    let pick = armed.then(|| Message::Pick(id));
                    // It sinks under a press, as the kit's controls do (lot UX-32c).
                    list = list.push(ui::pressable(
                        iced::widget::button(row)
                            .on_press_maybe(pick)
                            .width(Length::Fill)
                            .padding(metrics::GAP_INLINE / 2.0)
                            .style(sherlock_ui::theme::icon_button),
                        armed,
                    ));
                }
                if *searching {
                    list = list.push(
                        row![
                            ui::spinner(metrics::ICON_SIZE_SMALL),
                            ui::description(texts::SEND_SEARCHING.get()),
                        ]
                        .spacing(metrics::GAP_ICON)
                        .align_y(Alignment::Center),
                    );
                } else if *apple == Apple::Waiting {
                    list = list.push(ui::description(texts::SEARCH_APPLE_CUTS.get()));
                } else if devices.is_empty()
                    && nearby.is_empty()
                    && no_phone
                    && (*apple == Apple::Looked || *quick)
                {
                    list = list.push(ui::description(texts::SEND_NONE.get()));
                }
                // A phone that does not show itself scans a QR code instead (lot AN-15): the
                // way Samsung's phones receive from a computer.
                if *quick {
                    let row = row![
                        ui::icon(Icon::Grid, metrics::ICON_SIZE_SMALL, p.accent_text),
                        column![
                            ui::body(texts::CODE_ROW.get()).wrapping(text::Wrapping::None),
                            ui::description(texts::CODE_ROW_LINE.get()),
                        ],
                    ]
                    .spacing(metrics::GAP_ICON)
                    .align_y(Alignment::Center);
                    let pick = armed.then(|| Message::Pick(String::from(crate::nearby_send::CODE)));
                    list = list.push(ui::pressable(
                        iced::widget::button(row)
                            .on_press_maybe(pick)
                            .width(Length::Fill)
                            .padding(metrics::GAP_INLINE / 2.0)
                            .style(sherlock_ui::theme::icon_button),
                        armed,
                    ));
                }
                content = content.push(list);
                let again = match apple {
                    Apple::Waiting => Some(texts::SEARCH_APPLE.get()),
                    Apple::Looked => Some(texts::SEARCH_AGAIN.get()),
                    Apple::None if *quick => Some(texts::SEARCH_AGAIN.get()),
                    Apple::None => None,
                };
                main = again
                    .filter(|_| !searching)
                    .map(|label| (label, armed.then_some(Message::Primary)));
            }
            Shown::Code { count, url } => {
                content = content.push(title(texts::code_title(*count)));
                content = content.push(
                    ui::description(texts::CODE_HOW.get())
                        .align_x(Alignment::Center)
                        .width(Length::Fill),
                );
                if let Some((_, data)) = self.code.as_ref().filter(|(kept, _)| kept == url) {
                    // Dark cells on white in both themes: what cameras read best.
                    let code = iced::widget::qr_code(data).total_size(CODE_SIZE).style(
                        |_: &iced::Theme| iced::widget::qr_code::Style {
                            cell: iced::Color::BLACK,
                            background: iced::Color::WHITE,
                        },
                    );
                    content = content.push(
                        container(code)
                            .padding(metrics::GAP_INLINE)
                            .style(|_: &iced::Theme| container::Style {
                                background: Some(iced::Background::Color(iced::Color::WHITE)),
                                border: iced::Border::default()
                                    .rounded(sherlock_ui::auth::DETAILS_RADIUS),
                                ..container::Style::default()
                            })
                            .center_x(Length::Fill),
                    );
                }
                content = content.push(
                    row![
                        ui::spinner(metrics::ICON_SIZE_SMALL),
                        ui::description(texts::CODE_WAITING.get()),
                    ]
                    .spacing(metrics::GAP_ICON)
                    .align_y(Alignment::Center),
                );
                main = Some((texts::CODE_BACK.get(), armed.then_some(Message::Primary)));
            }
            Shown::Progress {
                name,
                accepted,
                sent,
                total,
                pin,
            } => {
                content = content.push(title(texts::progress_title(name)));
                let line = if *accepted {
                    texts::PROGRESS_SENDING.get().to_owned()
                } else {
                    texts::progress_waiting(name)
                };
                content = content.push(ui::description(line));
                // Quick Share's four digits, until the device's user answers (lot AN-14).
                if let Some(pin) = pin.as_deref().filter(|_| !*accepted) {
                    content = content.push(view_code(pin));
                    content = content.push(
                        ui::description(texts::CODE_CHECK.get())
                            .align_x(Alignment::Center)
                            .width(Length::Fill),
                    );
                }
                let done = if *total > 0 {
                    (*sent as f32 / *total as f32).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                content = content.push(ui::progress_bar(done));
                main = None;
            }
        }
        let disc = container(ui::icon(Icon::Globe, look::GLYPH, p.accent_text))
            .center(look::ICON)
            .style(move |_: &iced::Theme| container::Style {
                background: Some(iced::Background::Color(p.field.into())),
                border: iced::border::rounded(look::ICON / 2.0),
                ..container::Style::default()
            });
        let mut buttons = row![
            Space::new().width(Length::Fill),
            ui::secondary_button(texts::CANCEL.get(), Some(Message::Secondary)),
        ]
        .spacing(metrics::BUTTON_STACK_GAP)
        .align_y(Alignment::Center);
        if let Some((label, press)) = main {
            buttons = buttons.push(ui::primary_button(label, press));
        }
        let content =
            column![container(disc).center_x(Length::Fill), content, buttons].spacing(look::GAP);
        let card = container(content)
            .width(look::WIDTH)
            .padding(look::PADDING)
            .style(sherlock_ui::theme::glass);
        let glass = sherlock_ui::glass::glass(card, metrics::PANEL_RADIUS);
        shadowed(glass, metrics::PANEL_RADIUS, Elevation::Panel).into()
    }
}

impl Sheet {
    /// Which devices to receive from, when one card cannot do both (lot AN-13): a row each,
    /// what it does to the Wi-Fi under its name; « Annuler ».
    fn view_choose(&self, minutes: u64) -> Element<'_, Message> {
        let armed = self.armed();
        let p = color::palette();
        let title = text(texts::CHOOSE_TITLE.get())
            .font(typography::title())
            .size(typography::title_small_size())
            .align_x(Alignment::Center)
            .width(Length::Fill);
        let body = ui::description(texts::CHOOSE_BODY.get())
            .align_x(Alignment::Center)
            .width(Length::Fill);
        let choice = |glyph: Icon, name: &'static str, line: String, choice: Choice| {
            let words = column![
                ui::body(name).wrapping(text::Wrapping::None),
                ui::description(line).wrapping(text::Wrapping::None),
            ]
            .spacing(metrics::GAP_TIGHT / 2.0);
            let row = row![ui::icon(glyph, metrics::ICON_SIZE, p.accent_text), words]
                .spacing(metrics::GAP_ICON)
                .align_y(Alignment::Center);
            ui::pressable(
                iced::widget::button(row)
                    .on_press_maybe(armed.then_some(Message::Choose(choice)))
                    .width(Length::Fill)
                    .padding(metrics::GAP_INLINE / 2.0)
                    .style(sherlock_ui::theme::icon_button),
                armed,
            )
        };
        let list = column![
            choice(
                Icon::Phone,
                texts::CHOOSE_ANDROID.get(),
                texts::CHOOSE_ANDROID_LINE.get().to_owned(),
                Choice::Android,
            ),
            choice(
                Icon::Person,
                texts::CHOOSE_APPLE.get(),
                texts::choose_apple_line(minutes),
                Choice::Apple,
            ),
        ]
        .spacing(metrics::GAP_TIGHT)
        .width(Length::Fill);
        let disc = container(ui::icon(Icon::Download, look::GLYPH, p.accent_text))
            .center(look::ICON)
            .style(move |_: &iced::Theme| container::Style {
                background: Some(iced::Background::Color(p.field.into())),
                border: iced::border::rounded(look::ICON / 2.0),
                ..container::Style::default()
            });
        let buttons = row![
            Space::new().width(Length::Fill),
            ui::secondary_button(texts::CANCEL.get(), Some(Message::Secondary)),
        ]
        .align_y(Alignment::Center);
        let content = column![
            container(disc).center_x(Length::Fill),
            column![title, body, list]
                .spacing(look::TITLE_GAP)
                .align_x(Alignment::Center),
            buttons
        ]
        .spacing(look::GAP);
        let card = container(content)
            .width(look::WIDTH)
            .padding(look::PADDING)
            .style(sherlock_ui::theme::glass);
        let glass = sherlock_ui::glass::glass(card, metrics::PANEL_RADIUS);
        shadowed(glass, metrics::PANEL_RADIUS, Elevation::Panel).into()
    }
}

/// The four digits of a Quick Share request, as large as a Bluetooth code, to be compared at a
/// glance with the device's.
fn view_code<'a>(pin: &str) -> Element<'a, Message> {
    let p = color::palette();
    container(
        text(pin.to_owned())
            .font(typography::code_medium())
            .size(sherlock_ui::auth::bluetooth::code_size()),
    )
    .center_x(Length::Fill)
    .padding(sherlock_ui::auth::bluetooth::CODE_PADDING)
    .style(move |_: &iced::Theme| container::Style {
        background: Some(iced::Background::Color(p.field.into())),
        border: iced::border::rounded(sherlock_ui::auth::DETAILS_RADIUS),
        ..container::Style::default()
    })
    .into()
}

/// The preview, or the room it takes with what stands for it.
fn view_preview<'a>(preview: &Preview) -> Element<'a, Message> {
    let p = color::palette();
    let inside: Element<'a, Message> = match preview {
        // It fades with the card, drawn under its `Reveal` (lot D-79h).
        Preview::Shown(handle) => sherlock_ui::picture::picture(handle.clone(), shown::PREVIEW)
            .fit(iced::ContentFit::Contain)
            .into(),
        Preview::Coming => ui::spinner(metrics::ICON_SIZE_SMALL),
        Preview::Unavailable => ui::description(texts::NO_PREVIEW.get())
            .align_x(Alignment::Center)
            .into(),
    };
    container(inside)
        .center(shown::PREVIEW)
        .clip(true)
        .style(move |_: &iced::Theme| container::Style {
            background: Some(iced::Background::Color(p.field.into())),
            border: iced::border::rounded(shown::PREVIEW_RADIUS),
            ..container::Style::default()
        })
        .into()
}

/// The names of the items, one a line, the others counted.
fn view_items<'a>(request: &Request) -> Element<'a, Message> {
    view_names(&request.items, request.more)
}

/// Names, one a line, `ITEMS_SHOWN` at most; the others, and `more`, counted.
fn view_names<'a>(items: &[String], more: usize) -> Element<'a, Message> {
    let mut list = column![]
        .spacing(metrics::GAP_TIGHT)
        .align_x(Alignment::Center);
    for item in items.iter().take(shown::ITEMS_SHOWN) {
        list =
            list.push(ui::body(clean::cut(item, shown::ITEM_LINE)).wrapping(text::Wrapping::None));
    }
    let more = items.len().saturating_sub(shown::ITEMS_SHOWN) + more;
    if more > 0 {
        list = list.push(ui::description(texts::more(more)));
    }
    list.into()
}

/// What the surface that readies the renderer draws.
pub fn view_warm_up<'a>() -> Element<'a, Message> {
    let p = color::palette();
    let content = row![
        ui::icon(Icon::Download, look::GLYPH, p.accent_text),
        text(texts::CONFIRM_TITLE.get())
            .font(typography::title())
            .size(typography::title_small_size()),
        ui::description(texts::ACCEPT.get()),
    ];
    shadowed(content, 0.0, Elevation::Flat).into()
}

/// Escape is the other button, whatever has the focus; Tab moves the focus.
pub fn on_event(event: Event, _: event::Status, _: Id) -> Option<Message> {
    let Event::Keyboard(event) = event else {
        return None;
    };
    if let keyboard::Event::KeyPressed {
        key: keyboard::Key::Named(Named::Escape),
        ..
    } = event
    {
        return Some(Message::Secondary);
    }
    focus::tab(event).map(Message::Focus)
}

/// How long a test waits past the arming.
#[cfg(test)]
const ARMED: Duration = Duration::from_secs(1);

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn request(id: u64) -> Request {
        Request {
            id,
            sender: String::from("iPhone"),
            items: vec![String::from("photo.jpg")],
            more: 0,
            timeout: Duration::from_secs(15),
            icon: None,
        }
    }

    fn sheet() -> (Sheet, mpsc::Receiver<Command>) {
        let (commands, answers) = mpsc::channel();
        (Sheet::new(commands), answers)
    }

    #[test]
    fn accepting_waits_for_the_sheet_to_have_shown() {
        let (mut sheet, answers) = sheet();
        sheet.at(Duration::from_secs(10));
        let _ = sheet.show(Show::Request(request(7)));
        sheet.shown_at = Duration::from_secs(10);
        // A click already on its way accepts nothing.
        let _ = sheet.update(Message::Primary);
        assert!(answers.try_recv().is_err());
        assert_eq!(sheet.cards.len(), 1);
        sheet.at(Duration::from_secs(10) + ARMED);
        sheet.origin = Instant::now() - Duration::from_secs(10) - ARMED;
        let _ = sheet.update(Message::Primary);
        assert_eq!(
            answers.try_recv(),
            Ok(Command::Answer {
                id: 7,
                accept: true
            })
        );
        assert!(sheet.cards.is_empty());
    }

    #[test]
    fn escape_refuses_at_once() {
        let (mut sheet, answers) = sheet();
        let _ = sheet.show(Show::Confirm { minutes: 1 });
        let _ = sheet.update(Message::Secondary);
        assert_eq!(answers.try_recv(), Ok(Command::Confirm(false)));
        let _ = sheet.show(Show::Request(request(2)));
        let _ = sheet.update(Message::Secondary);
        assert_eq!(
            answers.try_recv(),
            Ok(Command::Answer {
                id: 2,
                accept: false
            })
        );
        // « Continuer » says nothing: the window goes on.
        let _ = sheet.show(Show::AskStop);
        let _ = sheet.update(Message::Secondary);
        assert!(answers.try_recv().is_err());
    }

    #[test]
    fn the_picker_picks_once_armed_and_cancels_at_once() {
        let (mut sheet, answers) = sheet();
        let device = owly_session::event::Device {
            id: String::from("abc"),
            name: String::from("iPhone"),
        };
        let picker = |devices: Vec<owly_session::event::Device>, searching| {
            Show::Send(Shown::Picker {
                count: 1,
                wifi_cut: true,
                phones: Vec::new(),
                devices,
                searching,
                apple: Apple::Looked,
                nearby: Vec::new(),
                quick: false,
            })
        };
        sheet.origin = Instant::now();
        let _ = sheet.show(picker(Vec::new(), true));
        let _ = sheet.show(picker(vec![device.clone()], true));
        assert_eq!(sheet.cards.len(), 1, "the same sheet, changed");
        let _ = sheet.update(Message::Pick(String::from("abc")));
        assert!(answers.try_recv().is_err(), "not armed yet");
        sheet.origin = Instant::now() - ARMED;
        let _ = sheet.update(Message::Pick(String::from("abc")));
        assert_eq!(answers.try_recv(), Ok(Command::Pick(String::from("abc"))));
        // « Chercher de nouveau » keeps the picker.
        let _ = sheet.show(picker(Vec::new(), false));
        let _ = sheet.update(Message::Primary);
        assert_eq!(answers.try_recv(), Ok(Command::SearchAgain));
        assert_eq!(sheet.cards.len(), 1);
        let _ = sheet.update(Message::Secondary);
        assert_eq!(answers.try_recv(), Ok(Command::CancelSend));
        assert!(sheet.cards.is_empty());
    }

    #[test]
    fn a_withdrawn_request_leaves_and_the_one_under_it_shows() {
        let (mut sheet, _answers) = sheet();
        let _ = sheet.show(Show::Request(request(1)));
        let _ = sheet.show(Show::AskStop);
        let _ = sheet.show(Show::Preview(1, None));
        assert!(matches!(
            sheet.cards.first(),
            Some(Card::Request {
                preview: Preview::Unavailable,
                ..
            })
        ));
        let _ = sheet.show(Show::CloseRequest(1));
        assert_eq!(sheet.cards.len(), 1);
        assert!(matches!(sheet.cards.last(), Some(Card::AskStop)));
        // The same sheet twice shows once.
        let _ = sheet.show(Show::AskStop);
        assert_eq!(sheet.cards.len(), 1);
    }
}
