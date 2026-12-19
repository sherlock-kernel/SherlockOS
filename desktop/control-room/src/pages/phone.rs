//! The « Téléphone » page (lot PL-08, ADR 0078), Phone Link's set-up and settings as Microsoft's
//! Phone Link gives them. While no phone is chosen or the link is not up, a guided set-up in
//! numbered steps, each with its state: the iPhone chosen among the paired phones (or paired in
//! Bluetooth), the two switches to turn on on the iPhone, the parts as they come up. Once
//! linked: the phone and « Ouvrir Téléphone », each part with its state in words and its
//! switch. Then the iPhone's applications, each with « Muet », « Tout effacer » (asked first),
//! and iOS' limits. The iPhone's battery is not here: it goes to the desktop's « Batteries »
//! (lot PL-09).

use iced::widget::{Column, column, container, row, space, text};
use iced::{Alignment, Element, Length};
use sherlock_ui::component as ui;
use sherlock_ui::control_room as cr;
use sherlock_ui::i18n::Tr;
use sherlock_ui::icon::Icon;
use sherlock_ui::phone_settings as texts;
use sherlock_ui::theme::Tone;
use sherlock_ui::{color, metrics, typography};

use crate::app::{App, Change, Message, intern_name};
use crate::phone_link::{Branch, Msg, Part, Phone, State};
use crate::search::{Page, Setting};
use crate::settings::File;
use crate::view::error_line;

/// Where a step of the set-up is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    Done,
    ToDo,
    Waiting,
}

pub(super) fn link(message: Msg) -> Message {
    Message::PhoneLink(message)
}

/// The setting of `part`'s switch, as the search finds it.
pub(crate) fn setting(part: Part) -> Setting {
    match part {
        Part::Notifications => Setting::PhoneNotifications,
        Part::Messages => Setting::PhoneMessages,
        Part::Calls => Setting::PhoneCalls,
        Part::Contacts => Setting::PhoneContacts,
    }
}

/// A part's name in its card, shorter than in the search.
pub(crate) fn short_name(setting: Setting) -> Option<&'static str> {
    Some(match setting {
        Setting::PhoneNotifications => texts::NOTIFICATIONS.get(),
        Setting::PhoneMessages => texts::MESSAGES.get(),
        Setting::PhoneCalls => texts::CALLS.get(),
        Setting::PhoneContacts => texts::CONTACTS.get(),
        Setting::PhoneClipboard => texts::CLIPBOARD.get(),
        _ => return None,
    })
}

impl App {
    pub(crate) fn phone_page(&self, width: f32) -> Vec<Element<'_, Message>> {
        let state = &self.phone_link;
        let config = &self.settings.phone;
        let mut cards = vec![self.branch_card()];
        if state.branch(config) == Branch::Android {
            cards.extend(self.android_cards(width));
            return cards;
        }
        cards.extend(match state.linked() && state.chosen(config).is_some() {
            true => vec![
                self.phone_card(width),
                self.card(Some(texts::PARTS.get()), self.part_rows(width)),
            ],
            false => vec![self.setup_card(width)],
        });
        cards.push(self.apps_card(width));
        cards.push(self.clear_card(width));
        cards.push(self.card(
            Some(texts::LIMITS.get()),
            vec![
                Column::with_children(
                    texts::LIMIT_LINES
                        .iter()
                        .map(|line| ui::description(line.get()).into()),
                )
                .spacing(metrics::GAP_TIGHT * 2.0)
                .into(),
            ],
        ));
        cards
    }

    /// « iPhone » or « Android »: the branch of the page (lot AN-05).
    fn branch_card(&self) -> Element<'_, Message> {
        let branch = self.phone_link.branch(&self.settings.phone);
        let choices = [
            (Branch::IPhone, texts::BRANCH_IPHONE.get()),
            (Branch::Android, texts::BRANCH_ANDROID.get()),
        ]
        .into_iter()
        .map(|(b, label)| (label, b == branch, Some(link(Msg::Branch(b)))))
        .collect();
        self.card(None, vec![ui::segmented(choices)])
    }

    /// The iPhone: its menu among the paired phones, or its name alone.
    fn phone_choice(&self) -> Element<'_, Message> {
        let state = &self.phone_link;
        let choices = state.choices();
        let chosen = state.chosen(&self.settings.phone);
        match self.can_change(File::Phone) && !choices.is_empty() {
            true => self.dropdown(
                choices,
                chosen,
                |p: Phone| Message::Set(Change::LinkPhone(p.address)),
                cr::DELAY_WIDTH,
            ),
            false => ui::description(chosen.map(|p| p.name).unwrap_or_default()).into(),
        }
    }

    /// Linked: the phone, the link, « Ouvrir Téléphone ».
    fn phone_card(&self, width: f32) -> Element<'_, Message> {
        let choice = self.row(
            Setting::PhoneChoice,
            width,
            texts::CONNECTED.get(),
            self.phone_choice(),
            false,
        );
        let open = row![
            ui::primary_button(texts::OPEN_APP.get(), Some(link(Msg::OpenApp))),
            space::horizontal(),
        ];
        self.card(None, vec![choice, open.into()])
    }

    /// Each part: its state in words and its switch.
    fn part_rows(&self, width: f32) -> Vec<Element<'_, Message>> {
        let config = &self.settings.phone;
        let changeable = self.can_change(File::Phone);
        Part::ALL
            .into_iter()
            .map(|part| {
                let on = part.on(config);
                let said = match (on, &self.phone_link.read) {
                    (false, _) => texts::STATE_OFF.get().to_owned(),
                    (true, Some(read)) => part.said(read),
                    (true, None) => texts::STATE_SWITCHED_ON.get().to_owned(),
                };
                let switch = ui::toggle_to(
                    on,
                    changeable.then_some(Message::Set(Change::LinkPart(part, !on))),
                );
                self.row(setting(part), width, said, switch.into(), false)
            })
            .collect()
    }

    /// Not linked yet: the three steps, each with its state.
    fn setup_card(&self, width: f32) -> Element<'_, Message> {
        let state = &self.phone_link;
        let config = &self.settings.phone;
        let chosen = state.chosen(config);
        let read = state.read.as_ref();

        // 1. The iPhone, among the paired phones; or pair one in Bluetooth.
        let mut choose: Vec<Element<'_, Message>> = Vec::new();
        if state.phones.is_some() && state.choices().is_empty() {
            choose.push(ui::description(texts::NO_PHONE.get()).into());
        } else {
            choose.push(self.row(
                Setting::PhoneChoice,
                width,
                texts::STEP_CHOOSE_HELP.get(),
                self.phone_choice(),
                false,
            ));
        }
        choose.push(
            row![
                ui::secondary_button(
                    texts::OPEN_BLUETOOTH.get(),
                    Some(Message::Go(Page::Bluetooth))
                ),
                space::horizontal(),
            ]
            .into(),
        );
        let first = match chosen.is_some() {
            true => Step::Done,
            false => Step::ToDo,
        };

        // 2. On the iPhone: « Afficher les notifications », « Synchroniser les contacts ».
        let mut iphone: Vec<Element<'_, Message>> = vec![
            ui::description(texts::step_iphone_help(&state.computer)).into(),
            ui::description(texts::STEP_IPHONE_ASK.get()).into(),
        ];
        let refused = read.is_some_and(|r| r.contacts == State::Refused);
        if refused {
            iphone.push(error_line(texts::STATE_CONTACTS_REFUSED.get()));
        }
        // Done once the iPhone shares its notifications and does not refuse its contacts.
        let second = match read.is_some_and(|r| r.notifications == State::On) && !refused {
            true => Step::Done,
            false => Step::ToDo,
        };

        // 3. The link, and each part as it comes up.
        let mut parts: Vec<Element<'_, Message>> = Vec::new();
        let said = match (read, chosen.is_some()) {
            (None, _) if state.asked => Some(error_line(texts::SERVICE_STOPPED.get())),
            (_, false) => Some(ui::description(texts::STEP_LINK_HELP.get()).into()),
            (Some(r), true) if !r.connected => {
                Some(ui::description(texts::NOT_CONNECTED.get()).into())
            }
            _ => None,
        };
        parts.extend(said);
        parts.extend(self.part_rows(width));
        let third = match state.linked() {
            true => Step::Done,
            false if chosen.is_some() => Step::Waiting,
            false => Step::ToDo,
        };

        let steps = vec![
            step(1, first, texts::STEP_CHOOSE.get(), choose),
            step(2, second, texts::STEP_IPHONE.get(), iphone),
            step(3, third, texts::STEP_LINK.get(), parts),
        ];
        self.card_with_icon(Icon::Smartphone, texts::SETUP.get(), steps)
    }

    /// The iPhone's applications, each with « Muet ».
    fn apps_card(&self, width: f32) -> Element<'_, Message> {
        let config = &self.settings.phone;
        let changeable = self.can_change(File::Phone);
        let apps = self.phone_link.apps(config);
        let mut rows = vec![self.row(
            Setting::PhoneApps,
            width,
            texts::APPS_HELP.get(),
            space().into(),
            false,
        )];
        if apps.is_empty() {
            rows.push(ui::description(texts::APPS_NONE.get()).into());
        }
        for (id, name) in apps {
            let muted = config.is_muted(&id);
            let id = intern_name(&id);
            let help = match muted {
                true => texts::APP_MUTED.get(),
                false => texts::APP_SHOWN.get(),
            };
            let switch = ui::toggle_to(
                muted,
                changeable.then_some(Message::Set(Change::LinkMuted(id, !muted))),
            );
            rows.push(app_row(name, help, switch.into()));
        }
        self.card(None, rows)
    }

    /// « Tout effacer », asked first, and what it did.
    fn clear_card(&self, width: f32) -> Element<'_, Message> {
        let state = &self.phone_link;
        let running = state.read.is_some();
        let ask = (running && !state.clearing).then_some(link(Msg::AskClear));
        let mut rows = vec![self.row(
            Setting::PhoneClear,
            width,
            texts::CLEAR_HELP.get(),
            ui::danger_button(texts::CLEAR.get(), ask).into(),
            false,
        )];
        if state.clearing {
            rows.push(
                column![
                    ui::description(texts::CLEAR_QUESTION.get()),
                    row![
                        ui::danger_button(
                            texts::CLEAR_CONFIRM.get(),
                            Some(link(Msg::ConfirmClear(true)))
                        ),
                        ui::secondary_button(
                            texts::CANCEL.get(),
                            Some(link(Msg::ConfirmClear(false)))
                        ),
                    ]
                    .spacing(metrics::GAP_TIGHT * 3.0),
                ]
                .spacing(metrics::GAP_TIGHT * 2.0)
                .into(),
            );
        } else if state.cleared {
            rows.push(ui::description(texts::CLEARED.get()).into());
        }
        self.card(None, rows)
    }
}

/// An application of the iPhone: its name, whether it is shown, « Muet » and its switch.
pub(super) fn app_row<'a>(
    name: String,
    help: &'a str,
    switch: Element<'a, Message>,
) -> Element<'a, Message> {
    let label = column![
        ui::body(name).font(typography::ui_medium()),
        ui::body(help)
            .size(typography::small_size())
            .color(color::palette().text_secondary),
    ]
    .width(Length::Fill);
    let line = row![label, ui::description(texts::MUTE.get()), switch,]
        .spacing(metrics::GAP_ROW)
        .align_y(Alignment::Center);
    row![space().height(metrics::SETTING_ROW_HEIGHT), line]
        .align_y(Alignment::Center)
        .into()
}

/// A step of the set-up: its number in a disc (a check once done), its title and its state,
/// then what to do.
pub(super) fn step<'a>(
    number: u8,
    state: Step,
    title: &'a str,
    lines: Vec<Element<'a, Message>>,
) -> Element<'a, Message> {
    let palette = color::palette();
    let (fill, ink) = match state {
        Step::Done => (palette.accent, palette.text_on_accent),
        Step::ToDo | Step::Waiting => (palette.neutral_soft, palette.text_primary),
    };
    let mark: Element<'a, Message> = match state {
        Step::Done => ui::icon(Icon::Check, metrics::ICON_SIZE * 0.8, ink).into(),
        Step::ToDo | Step::Waiting => text(number.to_string())
            .font(typography::ui_semibold())
            .size(typography::small_size())
            .color(ink)
            .into(),
    };
    let disc = container(mark)
        .center_x(STEP_DISC)
        .center_y(STEP_DISC)
        .style(move |_| iced::widget::container::Style {
            border: iced::border::rounded(STEP_DISC / 2.0),
            ..sherlock_ui::theme::veil(fill)
        });
    let (said, tone): (Tr, Tone) = match state {
        Step::Done => (texts::STEP_DONE, Tone::Success),
        Step::ToDo => (texts::STEP_TODO, Tone::Warning),
        Step::Waiting => (texts::STEP_WAITING, Tone::Neutral),
    };
    let head = row![
        ui::body(title)
            .font(typography::ui_semibold())
            .width(Length::Fill),
        ui::badge(said.get(), tone, false),
    ]
    .spacing(metrics::GAP_ROW)
    .align_y(Alignment::Center);
    let body = Column::new()
        .push(head)
        .extend(lines)
        .spacing(metrics::GAP_TIGHT * 3.0)
        .width(Length::Fill);
    row![disc, body]
        .spacing(metrics::GAP_ROW)
        .padding([metrics::GAP_ICON, 0.0])
        .align_y(Alignment::Start)
        .into()
}

/// The side of a step's disc.
const STEP_DISC: f32 = 24.0;
