//! The « Appareils Apple » page: the Apple account first (lot IC-05, ADR 0077), then receiving
//! opened or stopped, what the card can and whether the Wi-Fi is cut meanwhile, the name the
//! devices see, who can send, and where the files go (lot AD-07, ADR 0072). Always in the
//! sidebar: the account needs no card; receiving shows only while the sharing agent says the
//! card can. Every change is the services', as from the quick settings.

use std::time::SystemTime;

use iced::widget::{Column, column, row, space};
use iced::{Alignment, Element, Length};
use sherlock_ui::component as ui;
use sherlock_ui::control_room::texts as t;
use sherlock_ui::icloud as ic;
use sherlock_ui::{color, metrics, typography};

use crate::app::{App, Message};
use crate::apple::Msg;
use crate::icloud::{Msg as Account, Read};
use crate::search::Setting;
use crate::view::{busy_line, error_line};

fn ac(message: Account) -> Message {
    Message::Icloud(message)
}

/// Buttons side by side, at the end of the line.
fn buttons(buttons: Vec<Element<'_, Message>>) -> Element<'_, Message> {
    let mut line = row![space::horizontal()]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center);
    for button in buttons {
        line = line.push(button);
    }
    line.into()
}

/// What the receiving window is, and its button: « Recevoir », or « Arrêter » while it is open.
fn receive(read: Option<&crate::apple::Read>) -> (String, ui::Control<'static, Message>) {
    let busy = read.is_some_and(crate::apple::Read::busy);
    let status = match read.filter(|_| busy) {
        Some(read) => match read.left(SystemTime::now()) {
            Some(left) => t::apple_open(left.div_ceil(60)),
            None => t::APPLE_BUSY.get().to_owned(),
        },
        None => t::APPLE_CLOSED.get().to_owned(),
    };
    let button = match busy {
        true => ui::secondary_button(t::APPLE_STOP.get(), Some(Message::Apple(Msg::Stop))),
        false => ui::primary_button(
            t::APPLE_RECEIVE_NOW.get(),
            Some(Message::Apple(Msg::Receive)),
        ),
    };
    (status, button)
}

/// A way to receive: its name, what to do, and its button when it has one.
fn option<'a>(
    name: &'a str,
    help: String,
    control: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let label = column![
        ui::body(name).font(typography::ui_medium()),
        ui::body(help)
            .size(typography::small_size())
            .color(color::palette().text_secondary),
    ]
    .width(Length::Fill);
    let mut line = row![label]
        .spacing(metrics::GAP_ROW)
        .align_y(Alignment::Center);
    if let Some(control) = control {
        line = line.push(control);
    }
    line.padding([metrics::GAP_ICON, 0.0]).into()
}

impl App {
    pub(crate) fn apple_page(&self, width: f32) -> Vec<Element<'_, Message>> {
        // Signed in, the row names the account: the card needs no title of its own.
        let signed_in = self.icloud.read.as_ref().is_some_and(Read::signed_in);
        let title = (!signed_in).then(|| ic::ACCOUNT.get());
        let mut cards = vec![self.card(title, self.account(width))];
        let Some(read) = self.apple.read.as_ref().filter(|_| self.apple.found()) else {
            cards.push(self.card(Some(t::APPLE_RECEIVE_CARD.get()), self.without_airdrop()));
            return cards;
        };
        let (status, button) = receive(Some(read));
        let wifi = match read.card.as_str() {
            "ready-wifi-cut" => t::APPLE_WIFI_CUT.get(),
            _ => t::APPLE_WIFI_KEPT.get(),
        };
        let receive = vec![
            self.row(Setting::AppleReceive, width, status, button.into(), false),
            ui::description(wifi).into(),
        ];
        let this = vec![
            self.row(
                Setting::AppleName,
                width,
                t::APPLE_NAME_HELP.get(),
                ui::description(self.apple.name.as_str()).into(),
                false,
            ),
            self.row(
                Setting::AppleWho,
                width,
                t::APPLE_WHO_HELP.get(),
                ui::description(t::APPLE_EVERYONE.get()).into(),
                false,
            ),
            self.row(
                Setting::AppleFolder,
                width,
                t::APPLE_FOLDER_HELP.get(),
                // « Bureau » when the owner chose it on « Bureau » (lot DK-05).
                ui::description(match self.settings.desktop.airdrop_on_desktop {
                    true => t::APPLE_DESKTOP.get(),
                    false => t::APPLE_DOWNLOADS.get(),
                })
                .into(),
                false,
            ),
        ];
        cards.push(self.card(Some(t::APPLE_RECEIVE_CARD.get()), receive));
        cards.push(self.card(Some(t::APPLE_THIS_CARD.get()), this));
        cards
    }

    /// « Réception » without a card that can do AirDrop: why, plainly, then what works instead
    /// (macOS and Quick Share for Windows only say it is not supported): « Recevoir » for an
    /// Android phone through Quick Share, which needs no such card (lot AN-13), and iCloud Drive
    /// for an iPhone.
    fn without_airdrop(&self) -> Vec<Element<'_, Message>> {
        let read = self.apple.read.as_ref();
        let (status, button) = receive(read);
        // « Fermée » would repeat the help: the window is said only while it is open.
        let android = match read.is_some_and(crate::apple::Read::busy) {
            true => format!("{} {status}", t::APPLE_FROM_ANDROID_HELP.get()),
            false => t::APPLE_FROM_ANDROID_HELP.get().to_owned(),
        };
        vec![
            ui::description(t::APPLE_NONE).into(),
            option(t::APPLE_FROM_ANDROID.get(), android, Some(button.into())),
            option(
                t::APPLE_FROM_IPHONE.get(),
                t::APPLE_FROM_IPHONE_HELP.get().to_owned(),
                None,
            ),
        ]
    }

    /// « Compte Apple »: the form, the code, or the account signed in, as the iCloud service
    /// says (lot IC-05).
    fn account(&self, width: f32) -> Vec<Element<'_, Message>> {
        let icloud = &self.icloud;
        let Some(read) = icloud.read.as_ref() else {
            // The bus starts the service on the first read (`org.sherlockos.ICloud1.service`):
            // it did not answer only when it could not start.
            if !icloud.answered {
                return vec![busy_line(ic::STARTING.get())];
            }
            return vec![
                error_line(ic::NOT_RUNNING.get()),
                buttons(vec![
                    ui::secondary_button(ic::RETRY.get(), Some(ac(Account::Tick))).into(),
                ]),
            ];
        };
        let mut lines: Vec<Element<'_, Message>> = Vec::new();
        let error = ic::error(&read.error);
        match read.state.as_str() {
            "needs-code" => {
                let said = match read.sms_number() {
                    Some(number) => ic::code_sms(number),
                    None if read.code_sent == "device" => ic::CODE_DEVICE.get().to_owned(),
                    None => ic::CODE_CHOOSE.get().to_owned(),
                };
                lines.push(ui::description(said).into());
                if read.code_sent.is_empty() {
                    lines.extend(error.map(error_line));
                    let mut sms: Vec<Element<'_, Message>> = icloud
                        .sms_labels
                        .iter()
                        .map(|(id, label)| {
                            ui::secondary_button(label, Some(ac(Account::Sms(*id)))).into()
                        })
                        .collect();
                    sms.push(
                        ui::secondary_button(ic::CANCEL.get(), Some(ac(Account::Cancel))).into(),
                    );
                    lines.push(buttons(sms));
                    return lines;
                }
                let field = ui::text_field(
                    ic::CODE.get(),
                    &icloud.code,
                    Some(|code| ac(Account::Code(code))),
                )
                .on_submit(ac(Account::SendCode));
                lines.push(field.into());
                if icloud.sent {
                    lines.push(busy_line(ic::SIGNING_IN.get()));
                }
                lines.extend(error.map(error_line));
                let mut row_buttons: Vec<Element<'_, Message>> = icloud
                    .sms_labels
                    .iter()
                    .filter(|(id, _)| *id != read.sms_phone())
                    .take(2)
                    .map(|(id, label)| {
                        ui::secondary_button(label, Some(ac(Account::Sms(*id)))).into()
                    })
                    .collect();
                row_buttons
                    .push(ui::secondary_button(ic::CANCEL.get(), Some(ac(Account::Cancel))).into());
                let ready = icloud.code.len() == crate::icloud::CODE_LENGTH && !icloud.sent;
                row_buttons.push(
                    ui::primary_button(ic::CHECK_CODE.get(), ready.then(|| ac(Account::SendCode)))
                        .into(),
                );
                lines.push(buttons(row_buttons));
            }
            "ready" | "offline" | "blocked" | "needs-password" | "approving" => {
                lines.push(self.row(
                    Setting::AppleAccount,
                    width,
                    who(read),
                    ui::description(ic::SIGNED_IN.get()).into(),
                    false,
                ));
                match read.state.as_str() {
                    "ready" => lines.push(ui::description(ic::IN_EVIDENCE.get()).into()),
                    "offline" => lines.push(ui::description(ic::OFFLINE.get()).into()),
                    "needs-password" => {
                        lines.push(ui::description(ic::SESSION_ENDED.get()).into());
                        lines.push(self.password_field());
                    }
                    // ADP's approval awaited on the iPhone (lot IC-10).
                    "approving" => {
                        lines.push(busy_line(ic::APPROVING.get()));
                        lines.push(ui::description(ic::APPROVING_NOTE.get()).into());
                    }
                    _ => {}
                }
                lines.extend(error.map(error_line));
                // ADP: the approval asked from here, or the protection turned off.
                let adp = read.state == "blocked" && ic::is_adp(&read.error);
                if adp {
                    lines.push(ui::description(ic::ADP_OFF.get()).into());
                }
                if !read.kept && read.state != "needs-password" {
                    lines.push(ui::description(ic::NOT_KEPT.get()).into());
                }
                if icloud.asking_sign_out {
                    lines.push(ui::description(ic::SIGN_OUT_ASK.get()).into());
                    lines.push(buttons(vec![
                        ui::secondary_button(ic::CANCEL.get(), Some(ac(Account::SignOut(false))))
                            .into(),
                        ui::danger_button(ic::SIGN_OUT.get(), Some(ac(Account::SignOut(true))))
                            .into(),
                    ]));
                    return lines;
                }
                let mut row_buttons: Vec<Element<'_, Message>> = vec![
                    ui::secondary_button(ic::SIGN_OUT.get(), Some(ac(Account::AskSignOut))).into(),
                ];
                match read.state.as_str() {
                    "blocked" if adp => {
                        let free = !icloud.sent;
                        row_buttons.push(
                            ui::secondary_button(ic::RETRY.get(), free.then(|| ac(Account::Retry)))
                                .into(),
                        );
                        let approve = ui::primary_button(
                            ic::APPROVE.get(),
                            free.then(|| ac(Account::Approve)),
                        );
                        // Narrow, the long button gets a line of its own, above the others.
                        if width < sherlock_ui::control_room::STACK_WIDTH {
                            lines.push(buttons(vec![approve.into()]));
                        } else {
                            row_buttons.push(approve.into());
                        }
                    }
                    "blocked" | "offline" => row_buttons.push(
                        ui::primary_button(
                            ic::RETRY.get(),
                            (!icloud.sent).then(|| ac(Account::Retry)),
                        )
                        .into(),
                    ),
                    "needs-password" => row_buttons.push(
                        ui::primary_button(
                            ic::SIGN_IN.get(),
                            icloud.ready().then(|| ac(Account::SignIn)),
                        )
                        .into(),
                    ),
                    _ => {}
                }
                lines.push(buttons(row_buttons));
                lines.extend(self.calendars(width));
            }
            // Signed out, or signing in.
            _ => {
                lines.push(ui::description(ic::ACCOUNT_ABOUT.get()).into());
                let mut fields = Column::new().spacing(metrics::GAP_ICON);
                fields = fields.push(ui::text_field(
                    ic::APPLE_ID.get(),
                    &icloud.apple_id,
                    Some(|id| ac(Account::AppleId(id))),
                ));
                fields = fields.push(self.password_field());
                lines.push(fields.into());
                lines.push(ui::description(ic::PASSWORD_NOTE.get()).into());
                if read.state == "signing-in" || icloud.sent {
                    lines.push(busy_line(ic::SIGNING_IN.get()));
                }
                lines.extend(error.map(error_line));
                lines.push(buttons(vec![
                    ui::primary_button(
                        ic::SIGN_IN.get(),
                        icloud.ready().then(|| ac(Account::SignIn)),
                    )
                    .into(),
                ]));
            }
        }
        lines
    }

    /// « Calendriers et contacts » (lot IC-11): why an app-specific password, Apple's page to
    /// make one, the field to paste it and « Connecter »; once connected, the calendars and
    /// « Déconnecter ».
    fn calendars(&self, width: f32) -> Vec<Element<'_, Message>> {
        let icloud = &self.icloud;
        let Some(calendars) = icloud.calendars.as_ref() else {
            return Vec::new();
        };
        let mut lines: Vec<Element<'_, Message>> = Vec::new();
        let error = ic::calendars_error(&calendars.error);
        match calendars.state.as_str() {
            "ready" | "offline" => {
                lines.push(
                    self.row(
                        Setting::AppleCalendars,
                        width,
                        ic::calendars_and_contacts(calendars.calendars.len(), calendars.contacts),
                        ui::secondary_button(
                            ic::CALENDARS_DISCONNECT.get(),
                            Some(ac(Account::DisconnectCalendars)),
                        )
                        .into(),
                        false,
                    ),
                );
                if !calendars.calendars.is_empty() {
                    lines.push(calendar_names(&calendars.calendars));
                }
                lines.push(
                    ui::description(match calendars.state.as_str() {
                        "offline" => ic::CALENDARS_OFFLINE.get(),
                        _ => ic::CALENDARS_READY.get(),
                    })
                    .into(),
                );
                lines.extend(
                    error
                        .filter(|_| calendars.error != "offline")
                        .map(error_line),
                );
            }
            state => {
                lines.push(
                    self.row(
                        Setting::AppleCalendars,
                        width,
                        ic::CALENDARS_ABOUT.get(),
                        ui::secondary_button(
                            ic::CALENDARS_CREATE.get(),
                            Some(ac(Account::CreateAppPassword)),
                        )
                        .into(),
                        false,
                    ),
                );
                let field = ui::text_field(
                    ic::CALENDARS_FIELD.get(),
                    &icloud.app_password,
                    Some(|typed| ac(Account::AppPassword(typed))),
                )
                .secure(true)
                .on_submit(ac(Account::ConnectCalendars));
                lines.push(field.into());
                if state == "connecting" {
                    lines.push(busy_line(ic::CALENDARS_CONNECTING.get()));
                }
                lines.extend(error.map(error_line));
                lines.push(buttons(vec![
                    ui::primary_button(
                        ic::CALENDARS_CONNECT.get(),
                        icloud
                            .calendars_ready()
                            .then(|| ac(Account::ConnectCalendars)),
                    )
                    .into(),
                ]));
            }
        }
        lines
    }

    fn password_field(&self) -> Element<'_, Message> {
        ui::text_field(
            ic::PASSWORD.get(),
            &self.icloud.password,
            Some(|password| ac(Account::Password(password))),
        )
        .secure(true)
        .on_submit(ac(Account::SignIn))
        .into()
    }
}

/// The calendars, each after a dot of its colour, side by side.
fn calendar_names(calendars: &[(String, String)]) -> Element<'_, Message> {
    let mut line = iced::widget::Row::new()
        .spacing(metrics::GAP_SECTION)
        .align_y(Alignment::Center);
    for (name, color) in calendars.iter().take(12) {
        let tint = sherlock_ui::icloud::calendar_color(color)
            .unwrap_or_else(|| sherlock_ui::color::palette().text_secondary.into());
        let dot = iced::widget::container(space().width(10.0).height(10.0)).style(move |_| {
            iced::widget::container::Style {
                background: Some(tint.into()),
                border: iced::Border::default().rounded(5.0),
                ..Default::default()
            }
        });
        line = line.push(
            row![dot, ui::description(name.as_str())]
                .spacing(metrics::GAP_TIGHT * 2.0)
                .align_y(Alignment::Center),
        );
    }
    iced::widget::container(line.wrap()).into()
}

/// The account's name and Apple ID, or the Apple ID alone.
fn who(read: &Read) -> String {
    match read.name.is_empty() {
        true => read.apple_id.clone(),
        false => format!("{} · {}", read.name, read.apple_id),
    }
}
