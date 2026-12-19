//! The « Téléphone » page's Android branch (lot AN-05, ADR 0079). Without a paired phone, the
//! set-up in three steps: KDE Connect installed (two QR codes, F-Droid and Google Play), opened
//! on the same Wi-Fi (the phones heard, « Associer », « Ajouter par adresse IP »), the eight
//! characters checked on both screens. With a paired phone: its state and signal, « Ouvrir
//! Téléphone », « Faire sonner », « Oublier ce téléphone » (asked first); the parts with their
//! switches (`phone.conf`, shared with the iPhone's); the applications seen, each with « Muet ».
//! A phone asking to pair is shown in every case.

use iced::widget::{Column, column, container, row, space};
use iced::{Alignment, Element, Length};
use sherlock_ui::component as ui;
use sherlock_ui::icon::Icon;
use sherlock_ui::phone_settings as texts;
use sherlock_ui::{color, metrics, typography};

use super::phone::{Step, app_row, link, step};
use crate::android::{self, Device, Pairing, Problem};
use crate::app::{App, Change, Message, intern_name};
use crate::phone_link::{Msg, Part};
use crate::search::Setting;
use crate::settings::File;
use crate::view::error_line;

/// The side of a QR code, its quiet zone in.
const CODE_SIZE: f32 = 132.0;

fn android(message: android::Msg) -> Message {
    link(Msg::Android(message))
}

/// The Android phone's parts, in the page's order: the iPhone's but its contacts, and the
/// clipboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AndroidPart {
    Notifications,
    Messages,
    Calls,
    Clipboard,
}

impl AndroidPart {
    const ALL: [Self; 4] = [
        Self::Notifications,
        Self::Messages,
        Self::Calls,
        Self::Clipboard,
    ];

    fn on(self, config: &desktop_config::phone::Config) -> bool {
        match self {
            Self::Notifications => config.notifications,
            Self::Messages => config.messages,
            Self::Calls => config.calls,
            Self::Clipboard => config.clipboard,
        }
    }

    fn setting(self) -> Setting {
        match self {
            Self::Notifications => Setting::PhoneNotifications,
            Self::Messages => Setting::PhoneMessages,
            Self::Calls => Setting::PhoneCalls,
            Self::Clipboard => Setting::PhoneClipboard,
        }
    }

    fn change(self, on: bool) -> Change {
        match self {
            Self::Notifications => Change::LinkPart(Part::Notifications, on),
            Self::Messages => Change::LinkPart(Part::Messages, on),
            Self::Calls => Change::LinkPart(Part::Calls, on),
            Self::Clipboard => Change::LinkClipboard(on),
        }
    }

    fn said_on(self) -> &'static str {
        match self {
            Self::Notifications => texts::ANDROID_NOTIFICATIONS_ON.get(),
            Self::Messages => texts::ANDROID_MESSAGES_ON.get(),
            Self::Calls => texts::ANDROID_CALLS_ON.get(),
            Self::Clipboard => texts::ANDROID_CLIPBOARD_ON.get(),
        }
    }
}

/// A Samsung phone, by the name One UI gives it (« Galaxy S24 », « SM-S921B »).
fn samsung(name: &str) -> bool {
    let name = name.to_lowercase();
    name.contains("galaxy") || name.starts_with("sm-") || name.contains("samsung")
}

impl App {
    /// The cards of the Android branch.
    pub(crate) fn android_cards(&self, width: f32) -> Vec<Element<'_, Message>> {
        let state = &self.phone_link.android;
        let Some(read) = state.read.as_ref() else {
            // Not read yet, or the service does not run.
            let mut rows = vec![ui::description(texts::ANDROID_HELP.get()).into()];
            if state.asked {
                rows.push(error_line(texts::ANDROID_STOPPED.get()));
            }
            return vec![self.card_with_icon(Icon::Smartphone, texts::ANDROID.get(), rows)];
        };
        let paired = read.paired();
        let mut cards = Vec::new();
        if paired.is_empty() {
            cards.push(self.android_setup(width));
            cards.push(self.android_limits());
        } else {
            for phone in &paired {
                cards.push(self.android_phone(width, phone));
            }
            cards.push(self.card(Some(texts::PARTS.get()), self.android_parts(width)));
            // A phone asking to pair, or one asked, while another is paired.
            let pending: Vec<Element<'_, Message>> = read
                .nearby()
                .into_iter()
                .filter(|d| d.pairing != Pairing::Nearby)
                .map(|d| self.nearby_row(d))
                .collect();
            if !pending.is_empty() {
                cards.insert(0, self.card(None, pending));
            }
            cards.push(self.android_apps(width));
            cards.push(self.android_limits());
        }
        cards
    }

    /// What stays closed (lot AN-16, ADR 0079): Samsung's and Microsoft's, said where a user
    /// would look for them.
    fn android_limits(&self) -> Element<'_, Message> {
        self.card(
            Some(texts::ANDROID_LIMITS.get()),
            vec![
                Column::with_children(
                    texts::ANDROID_LIMIT_LINES
                        .iter()
                        .map(|line| ui::description(line.get()).into()),
                )
                .spacing(metrics::GAP_TIGHT * 2.0)
                .into(),
            ],
        )
    }

    /// « Afficher l'écran » and « Sans fil » with scrcpy (lot AN-16).
    fn phone_screen_rows(&self, width: f32) -> Vec<Element<'_, Message>> {
        let state = &self.phone_link.android;
        let buttons = row![
            ui::secondary_button(
                texts::ANDROID_SCREEN_WIRELESS.get(),
                Some(android(android::Msg::Screen(true)))
            ),
            ui::secondary_button(
                texts::ANDROID_SCREEN_SHOW.get(),
                Some(android(android::Msg::Screen(false)))
            ),
        ]
        .spacing(metrics::GAP_TIGHT * 3.0);
        let mut rows = vec![
            self.row(
                Setting::PhoneScreen,
                width,
                texts::ANDROID_SCREEN_HELP.get(),
                buttons.into(),
                false,
            ),
            ui::description(texts::ANDROID_SCREEN_WIRELESS_HELP.get()).into(),
            ui::description(texts::ANDROID_SCREEN_DEVELOPER.get()).into(),
        ];
        match state.screen {
            Some(android::Screen::Shown) => {
                rows.push(ui::description(texts::ANDROID_SCREEN_SHOWN.get()).into());
            }
            Some(android::Screen::Missing) => {
                rows.push(error_line(texts::ANDROID_SCREEN_MISSING.get()));
            }
            None => {}
        }
        rows
    }

    /// No phone paired: the three steps.
    fn android_setup(&self, width: f32) -> Element<'_, Message> {
        let state = &self.phone_link.android;
        let read = state.read.as_ref();
        let heard = read.is_some_and(|r| !r.devices.is_empty());
        let under_way = read.is_some_and(|r| {
            r.devices
                .iter()
                .any(|d| matches!(d.pairing, Pairing::Requested | Pairing::Asked))
        });

        // 1. KDE Connect, from F-Droid or Google Play.
        let codes = row![
            self.store_code(
                self.android_codes.fdroid.as_ref(),
                texts::ANDROID_FDROID.get()
            ),
            self.store_code(self.android_codes.play.as_ref(), texts::ANDROID_PLAY.get()),
            space::horizontal(),
        ]
        .spacing(metrics::GAP_ROW * 2.0);
        let install = vec![
            ui::description(texts::ANDROID_STEP_INSTALL_HELP.get()).into(),
            codes.into(),
        ];
        let first = match heard {
            true => Step::Done,
            false => Step::ToDo,
        };

        // 2. On the same Wi-Fi: the phones heard, « Ajouter par adresse IP ».
        let computer = read.map(|r| r.computer.as_str()).unwrap_or_default();
        let computer = match computer.is_empty() {
            true => self.phone_link.computer.as_str(),
            false => computer,
        };
        let mut open: Vec<Element<'_, Message>> =
            vec![ui::description(texts::android_step_open_help(computer)).into()];
        open.extend(self.android_problem());
        let nearby = read.map(android::Read::nearby).unwrap_or_default();
        if nearby.is_empty() {
            open.push(
                row![
                    ui::spinner(metrics::ICON_SIZE_SMALL),
                    ui::description(texts::ANDROID_NEARBY_NONE.get()),
                ]
                .spacing(metrics::GAP_ICON)
                .align_y(Alignment::Center)
                .into(),
            );
        }
        open.extend(nearby.into_iter().map(|d| self.nearby_row(d)));
        open.extend(self.address_rows(width));
        open.push(ui::description(texts::ANDROID_SAMSUNG.get()).into());
        let second = match (heard, read.is_some_and(|r| r.listening)) {
            (true, _) => Step::Done,
            (false, true) => Step::Waiting,
            (false, false) => Step::ToDo,
        };

        // 3. The eight characters, on both screens.
        let code = vec![ui::description(texts::ANDROID_STEP_CODE_HELP.get()).into()];
        let third = match under_way {
            true => Step::Waiting,
            false => Step::ToDo,
        };

        let mut steps = vec![
            ui::description(texts::ANDROID_HELP.get()).into(),
            step(1, first, texts::ANDROID_STEP_INSTALL.get(), install),
            step(2, second, texts::ANDROID_STEP_OPEN.get(), open),
            step(3, third, texts::ANDROID_STEP_CODE.get(), code),
        ];
        if state.failed {
            steps.push(error_line(texts::ANDROID_FAILED.get()));
        }
        self.card_with_icon(Icon::Smartphone, texts::SETUP.get(), steps)
    }

    /// A QR code to a store, dark on white in both themes, with its name under it.
    fn store_code<'a>(
        &self,
        data: Option<&'a iced::widget::qr_code::Data>,
        name: &'a str,
    ) -> Element<'a, Message> {
        let Some(data) = data else {
            return ui::description(name).into();
        };
        let code = iced::widget::qr_code(data)
            .total_size(CODE_SIZE)
            .style(|_: &iced::Theme| iced::widget::qr_code::Style {
                cell: iced::Color::BLACK,
                background: iced::Color::WHITE,
            });
        let framed = container(code)
            .padding(metrics::GAP_TIGHT * 2.0)
            .style(|_: &iced::Theme| container::Style {
                background: Some(iced::Background::Color(iced::Color::WHITE)),
                border: iced::Border::default().rounded(metrics::GAP_TIGHT * 3.0),
                ..container::Style::default()
            });
        column![framed, ui::description(name)]
            .spacing(metrics::GAP_TIGHT * 2.0)
            .align_x(Alignment::Center)
            .into()
    }

    /// What stands in the way of the service, said in words.
    fn android_problem(&self) -> Option<Element<'_, Message>> {
        let read = self.phone_link.android.read.as_ref()?;
        let said = match read.problem {
            Some(Problem::PortBusy) => texts::ANDROID_PORT_BUSY,
            Some(Problem::KeyringLocked) => texts::ANDROID_KEYRING_LOCKED,
            Some(Problem::KeyringMissing) => texts::ANDROID_KEYRING_MISSING,
            None if read.listening && !read.private => texts::ANDROID_OPEN_NETWORK,
            None => return None,
        };
        Some(error_line(said.get()))
    }

    /// A phone heard: its name and where its pairing is, with its buttons.
    fn nearby_row<'a>(&self, device: &'a Device) -> Element<'a, Message> {
        let id = device.id.clone();
        let (said, buttons): (Option<String>, Vec<Element<'a, Message>>) = match device.pairing {
            Pairing::Nearby | Pairing::Paired => (
                None,
                vec![
                    ui::primary_button(
                        texts::ANDROID_PAIR.get(),
                        Some(android(android::Msg::Pair(id))),
                    )
                    .into(),
                ],
            ),
            Pairing::Requested => (
                Some(format!(
                    "{} {}",
                    texts::ANDROID_REQUESTED.get(),
                    texts::android_code(&device.key)
                )),
                vec![
                    ui::secondary_button(
                        texts::CANCEL.get(),
                        Some(android(android::Msg::Refuse(id))),
                    )
                    .into(),
                ],
            ),
            Pairing::Asked => (
                Some(format!(
                    "{} {}",
                    texts::ANDROID_ASKED.get(),
                    texts::android_code(&device.key)
                )),
                vec![
                    ui::secondary_button(
                        texts::ANDROID_REFUSE.get(),
                        Some(android(android::Msg::Refuse(id.clone()))),
                    )
                    .into(),
                    ui::primary_button(
                        texts::ANDROID_ACCEPT.get(),
                        Some(android(android::Msg::Accept(id))),
                    )
                    .into(),
                ],
            ),
        };
        let mut label = Column::new()
            .push(ui::body(device.name.as_str()).font(typography::ui_medium()))
            .width(Length::Fill);
        if let Some(said) = said {
            label = label.push(
                ui::body(said)
                    .size(typography::small_size())
                    .color(color::palette().text_secondary),
            );
        }
        let line = row![
            ui::icon(
                Icon::Smartphone,
                metrics::ICON_SIZE,
                color::palette().text_secondary
            ),
            label,
            iced::widget::Row::with_children(buttons).spacing(metrics::GAP_TIGHT * 3.0),
        ]
        .spacing(metrics::GAP_ROW)
        .align_y(Alignment::Center);
        row![space().height(metrics::SETTING_ROW_HEIGHT), line]
            .align_y(Alignment::Center)
            .into()
    }

    /// « Ajouter par adresse IP »: the row, then its field once opened.
    fn address_rows(&self, width: f32) -> Vec<Element<'_, Message>> {
        let state = &self.phone_link.android;
        let open = (!state.adding).then_some(android(android::Msg::ShowAddress));
        let mut rows = vec![self.row(
            Setting::PhoneAndroidAddress,
            width,
            texts::ANDROID_ADDRESS_HELP.get(),
            ui::secondary_button(texts::ANDROID_ADD_ADDRESS.get(), open).into(),
            false,
        )];
        if state.adding {
            let field = ui::text_field(
                texts::ANDROID_ADDRESS.get(),
                &state.address,
                Some(|typed| android(android::Msg::Address(typed))),
            )
            .on_submit(android(android::Msg::AddAddress))
            .width(Length::Fixed(240.0));
            let add =
                (!state.address.trim().is_empty()).then_some(android(android::Msg::AddAddress));
            rows.push(
                row![
                    field,
                    ui::primary_button(texts::ANDROID_ADDRESS_ADD.get(), add),
                    space::horizontal(),
                ]
                .spacing(metrics::GAP_TIGHT * 3.0)
                .align_y(Alignment::Center)
                .into(),
            );
            match state.hello {
                Some(true) => {
                    rows.push(ui::description(texts::ANDROID_ADDRESS_SENT.get()).into());
                }
                Some(false) => rows.push(error_line(texts::ANDROID_ADDRESS_WRONG.get())),
                None => {}
            }
        }
        rows
    }

    /// A paired phone: its state and signal, « Ouvrir Téléphone », « Faire sonner »,
    /// « Oublier ce téléphone ».
    fn android_phone<'a>(&'a self, width: f32, phone: &'a Device) -> Element<'a, Message> {
        let state = &self.phone_link.android;
        let read = state.read.as_ref();
        let said = match phone.linked {
            true => texts::ANDROID_LINKED.get().to_owned(),
            false => texts::ANDROID_UNLINKED.get().to_owned(),
        };
        let signal: Element<'a, Message> = match read
            .and_then(|r| r.signals.get(&phone.id))
            .filter(|_| phone.linked)
        {
            Some(signal) => {
                ui::description(texts::android_signal(&signal.network, signal.bars)).into()
            }
            None => space().into(),
        };
        let mut rows = vec![
            self.row(Setting::PhoneAndroid, width, said, signal, false),
            row![
                ui::primary_button(texts::OPEN_APP.get(), Some(link(Msg::OpenApp))),
                space::horizontal(),
            ]
            .into(),
        ];
        let ring = phone
            .linked
            .then(|| android(android::Msg::Ring(phone.id.clone())));
        rows.push(self.row(
            Setting::PhoneRing,
            width,
            texts::ANDROID_RING_HELP.get(),
            ui::secondary_button(texts::ANDROID_RING.get(), ring).into(),
            false,
        ));
        if state.rung.as_deref() == Some(phone.id.as_str()) {
            rows.push(ui::description(texts::ANDROID_RUNG.get()).into());
        }
        rows.extend(self.phone_screen_rows(width));
        // One UI puts KDE Connect to sleep: said for a Galaxy (lot AN-16).
        if samsung(&phone.name) {
            rows.push(ui::description(texts::ANDROID_SAMSUNG.get()).into());
        }
        let forgetting = state.forgetting.as_deref() == Some(phone.id.as_str());
        let ask = (!forgetting).then(|| android(android::Msg::AskForget(phone.id.clone())));
        rows.push(self.row(
            Setting::PhoneForget,
            width,
            texts::ANDROID_FORGET_HELP.get(),
            ui::danger_button(texts::ANDROID_FORGET.get(), ask).into(),
            false,
        ));
        if forgetting {
            rows.push(
                column![
                    ui::description(texts::android_forget_question(&phone.name)),
                    row![
                        ui::danger_button(
                            texts::ANDROID_FORGET_CONFIRM.get(),
                            Some(android(android::Msg::ConfirmForget(true)))
                        ),
                        ui::secondary_button(
                            texts::CANCEL.get(),
                            Some(android(android::Msg::ConfirmForget(false)))
                        ),
                    ]
                    .spacing(metrics::GAP_TIGHT * 3.0),
                ]
                .spacing(metrics::GAP_TIGHT * 2.0)
                .into(),
            );
        }
        if state.failed {
            rows.push(error_line(texts::ANDROID_FAILED.get()));
        }
        self.card_with_icon(Icon::Smartphone, phone.name.as_str(), rows)
    }

    /// Each part: its state in words and its switch.
    fn android_parts(&self, width: f32) -> Vec<Element<'_, Message>> {
        let config = &self.settings.phone;
        let changeable = self.can_change(File::Phone);
        let linked = self
            .phone_link
            .android
            .read
            .as_ref()
            .is_some_and(|r| r.paired().iter().any(|d| d.linked));
        AndroidPart::ALL
            .into_iter()
            .map(|part| {
                let on = part.on(config);
                let said = match (on, linked) {
                    (false, _) => texts::STATE_OFF.get(),
                    (true, true) => part.said_on(),
                    (true, false) => texts::ANDROID_WAITING.get(),
                };
                let switch =
                    ui::toggle_to(on, changeable.then_some(Message::Set(part.change(!on))));
                self.row(part.setting(), width, said, switch.into(), false)
            })
            .collect()
    }

    /// The applications seen, and those muted, each with « Muet ».
    fn android_apps(&self, width: f32) -> Element<'_, Message> {
        let config = &self.settings.phone;
        let changeable = self.can_change(File::Phone);
        let mut apps: Vec<(String, String)> = self
            .phone_link
            .android
            .read
            .iter()
            .flat_map(|r| r.apps.iter().cloned())
            .collect();
        for id in &config.muted {
            if !apps.iter().any(|(seen, _)| seen == id) {
                apps.push((id.clone(), id.clone()));
            }
        }
        apps.sort_by_key(|(id, name)| (name.to_lowercase(), id.clone()));
        apps.dedup_by(|a, b| a.0 == b.0);
        let mut rows = vec![self.row(
            Setting::PhoneApps,
            width,
            texts::ANDROID_APPS_HELP.get(),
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
}
