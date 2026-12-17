//! What « Paramètres » draws (lot J-59): over the focused game's picture, as every screen of
//! the game mode, its title with the controller's charge and the time; on the left the
//! sections, the one shown in cream; on the right its rows, as the panels of « Menu » draw
//! them (one look for the whole mode, G-13's sizes); the hints at the bottom. The keyboard of a
//! Wi-Fi password over it all.

use iced::widget::{Space, button, column, container, mouse_area, row, scrollable, stack};
use iced::{Alignment, Length, Padding};
use sherlock_ui::games::{self as look};
use sherlock_ui::games_settings::text as t;
use sherlock_ui::icon::Icon;
use sherlock_ui::typography;
use system_services::network::Security;

use super::panel::{Choice, End, Lead};
use super::{Part, label, muted, overline, pressing, title};
use crate::app::{App, Message};
use crate::settings::{Item, Origin, Pane, Section, Settings, Sub, band};

/// The scrollable of the rows, which the focus moves.
pub const SETTINGS_LIST: &str = "games-settings-list";
/// The sections' column.
const SECTIONS_WIDTH: f32 = 300.0;
/// A section's button.
const SECTION_HEIGHT: f32 = 56.0;

impl App {
    /// The page, the whole screen: in the interface's window from « Menu », in the surface of
    /// « Accès rapide » from there.
    pub(super) fn settings_layer<'a>(&'a self, page: &'a Settings) -> Part<'a> {
        let mut top = row![
            title(t::TITLE.get(), look::page_title_size()),
            Space::new().width(Length::Fill),
        ]
        .spacing(look::SMALL_GAP)
        .align_y(Alignment::Center);
        if let Some(pad) = self.pad_status() {
            top = top.push(pad);
        }
        top = top.push(
            label(
                self.clock.clone().unwrap_or_else(super::clock),
                look::body_size(),
            )
            .font(typography::ui_semibold()),
        );
        // The password: a page of its own, between the title and the hints, as the
        // console's; the rows under a sheet would cross its title.
        let panes: Part<'_> = match &page.keyboard {
            Some((keyboard, network)) => container(
                column![
                    title(
                        sherlock_ui::t!(
                            "games-settings-password-for",
                            network = network.ssid.as_str()
                        ),
                        look::section_title_size()
                    ),
                    self.keys(keyboard, Some(Icon::Lock)),
                ]
                .spacing(look::SMALL_GAP),
            )
            .center(Length::Fill)
            .into(),
            None => row![self.settings_sections(page), self.settings_rows(page)]
                .spacing(look::GAP)
                .height(Length::Fill)
                .into(),
        };
        let hints = self.hint_bar(
            self.settings_hints(page)
                .into_iter()
                .map(|(b, w)| (b, w.get())),
        );
        let body = column![
            container(top)
                .height(look::TAB_HEIGHT)
                .center_y(look::TAB_HEIGHT),
            panes,
            container(hints)
                .height(look::FOOTER_HEIGHT)
                .center_y(look::FOOTER_HEIGHT),
        ]
        .spacing(look::GAP)
        .padding(Padding {
            top: look::TOP,
            bottom: look::TOP,
            left: self.margin(),
            right: self.margin(),
        });
        let mut layers = stack![
            container(Space::new().width(Length::Fill).height(Length::Fill)).style(look::screen),
            self.backdrop(),
            body,
        ]
        .width(Length::Fill)
        .height(Length::Fill);
        // Opened from « Menu »: the toast of a result shows over it too.
        if page.from == Origin::Menu
            && let Some(toast) = self.toast_part(look::TOP + look::FOOTER_HEIGHT + look::TOAST_LIFT)
        {
            layers = layers.push(toast);
        }
        iced::widget::opaque(layers)
    }

    /// The sections: an icon and a name each, the one shown in cream, ringed while the focus is
    /// on them.
    fn settings_sections<'a>(&self, page: &Settings) -> Part<'a> {
        let current = page.current();
        let rings =
            self.input.now.rings() && page.pane == Pane::Sections && page.keyboard.is_none();
        let buttons = page.sections().into_iter().map(|section| {
            let chosen = section == current;
            let p = sherlock_ui::color::palette();
            // On the cream of the section shown, the icon takes the tab's dark text.
            let ink = if chosen {
                p.text_on_cream
            } else {
                p.text_primary
            };
            pressing(
                rings && chosen && self.just_selected(),
                button(
                    container(
                        row![
                            sherlock_ui::component::icon(section.icon(), look::QUICK_ICON, ink),
                            label(section.label().get(), look::body_size() + 1.0).font(if chosen {
                                typography::ui_semibold()
                            } else {
                                typography::ui_medium()
                            }),
                        ]
                        .spacing(look::TIGHT + 6.0)
                        .align_y(Alignment::Center),
                    )
                    .center_y(Length::Fill),
                )
                .padding([0.0, look::QUICK_CELL_PADDING])
                .width(Length::Fill)
                .height(SECTION_HEIGHT)
                .on_press(Message::SettingsSection(section)),
                look::tab(chosen, rings && chosen),
            )
        });
        container(column(buttons).spacing(look::TIGHT))
            .width(SECTIONS_WIDTH)
            .into()
    }

    /// The rows of the section shown, or of the page under them, with the section's title and
    /// what it says.
    fn settings_rows<'a>(&'a self, page: &'a Settings) -> Part<'a> {
        let s = &page.status;
        let heading = match &page.sub {
            Sub::Network(ssid) => ssid.clone(),
            Sub::Outputs => t::OUTPUT.get().to_owned(),
            Sub::Inputs => t::INPUT.get().to_owned(),
            Sub::Profiles => t::PROFILE.get().to_owned(),
            Sub::None => page.current().label().get().to_owned(),
        };
        let mut list = column![title(heading, look::section_title_size())].spacing(look::TIGHT);
        let focused = page
            .focused()
            .filter(|_| self.input.now.rings() && page.keyboard.is_none());
        let rows = page.rows();
        // What the section says before its rows, and between them.
        match (&page.sub, page.current()) {
            (Sub::Network(ssid), _) => {
                if let Some(network) = page.network(ssid) {
                    list = list.push(info(
                        t::SIGNAL.get(),
                        sherlock_ui::t!("games-percent", value = network.strength),
                    ));
                    list = list.push(info(t::SECURITY.get(), security_words(network.security)));
                }
                if let Some(details) = &s.details {
                    if let Some(frequency) = details.frequency {
                        list = list.push(info(t::BAND.get(), band(frequency).to_owned()));
                    }
                    if let Some(address) = &details.address {
                        list = list.push(info(t::ADDRESS.get(), address.clone()));
                    }
                    if let Some(gateway) = &details.gateway {
                        list = list.push(info(t::GATEWAY.get(), gateway.clone()));
                    }
                }
            }
            (Sub::None, Section::Wifi) => {
                if let Some(wifi) = &s.wifi {
                    if wifi.hardware_off {
                        list = list.push(line(t::WIFI_HARDWARE_OFF.get().to_owned()));
                    } else if !wifi.enabled {
                        list = list.push(line(t::WIFI_OFF.get().to_owned()));
                    }
                }
            }
            (Sub::None, Section::Controllers) if page.pads.is_empty() => {
                list = list.push(line(t::NO_CONTROLLER.get().to_owned()));
            }
            (Sub::None, Section::Power) => {
                if let Some(battery) = &s.battery {
                    let words = if battery.state == system_services::battery::State::Charging {
                        sherlock_ui::t!(
                            "games-settings-battery-charging",
                            percent = battery.percent
                        )
                    } else {
                        sherlock_ui::t!("games-settings-percent", percent = battery.percent)
                    };
                    list = list.push(info(t::BATTERY.get(), words));
                }
            }
            (Sub::None, Section::System) => {
                list = list.push(self.system_rows(page));
            }
            _ => {}
        }
        for item in &rows {
            if matches!(item, Item::Network(_))
                && rows.iter().position(|r| r == item)
                    == rows.iter().position(|r| matches!(r, Item::Network(_)))
            {
                list = list.push(group(t::NETWORKS.get()));
            }
            list = list.push(self.settings_row(page, item, focused.as_ref() == Some(item)));
        }
        if page.sub == Sub::None
            && page.current() == Section::Wifi
            && s.wifi
                .as_ref()
                .is_some_and(|w| w.enabled && w.networks.is_empty())
        {
            list = list.push(line(t::WIFI_NONE.get().to_owned()));
        }
        if page.sub == Sub::None && page.current() == Section::Display {
            list = list.push(line(t::DISPLAY_LINE.get().to_owned()));
        }
        if page.sub == Sub::None
            && page.current() == Section::Power
            && self.quick_running()
            && s.power_off != Some(false)
        {
            list = list.push(line(t::RESTART_GAME.get().to_owned()));
        }
        let mut pane = column![
            scrollable(list.padding(Padding {
                right: look::TIGHT,
                ..Padding::ZERO
            }))
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::hidden(),
            ))
            .id(SETTINGS_LIST)
            .height(Length::Fill)
        ]
        .spacing(look::SMALL_GAP);
        if let Some(words) = &page.line {
            pane = pane.push(muted(words.clone(), look::meta_size() + 1.0));
        }
        container(pane)
            .width(Length::Fill)
            .max_width(look::PAGE_WIDTH)
            .into()
    }

    /// One row: a switch, a slider, a choice, a row held.
    fn settings_row<'a>(&self, page: &Settings, item: &Item, focused: bool) -> Part<'a> {
        let s = &page.status;
        let plain = |lead: Lead, words: &str, value: Option<String>, end: End| Choice {
            target: None,
            lead,
            label: words.to_owned(),
            line: None,
            value,
            end,
        };
        let percent = |p: u16| sherlock_ui::t!("games-settings-percent", percent = p);
        let choice = match item {
            Item::Wifi => plain(
                Lead::Icon(Icon::Network),
                t::WIFI.get(),
                None,
                End::Switch(s.wifi.as_ref().is_some_and(|w| w.enabled)),
            ),
            Item::Portal => Choice {
                line: s.portal.as_ref().map(|p| {
                    let name = if p.name.is_empty() {
                        t::WIFI.get()
                    } else {
                        p.name.as_str()
                    };
                    (
                        sherlock_ui::t!("games-settings-portal-line", network = name),
                        true,
                    )
                }),
                ..plain(Lead::Icon(Icon::Globe), t::PORTAL.get(), None, End::Chevron)
            },
            Item::Network(ssid) => {
                let Some(network) = page.network(ssid) else {
                    return Space::new().into();
                };
                let secured = network.security != Security::Open;
                let words = if network.active {
                    match s.details.as_ref().and_then(|d| d.frequency) {
                        Some(f) => format!("{} · {}", t::CONNECTED.get(), band(f)),
                        None => t::CONNECTED.get().to_owned(),
                    }
                } else if network.saved {
                    t::SAVED.get().to_owned()
                } else {
                    security_words(network.security)
                };
                Choice {
                    line: Some((words, network.active)),
                    ..plain(
                        Lead::Icon(if secured { Icon::Lock } else { Icon::Network }),
                        &network.ssid,
                        Some(sherlock_ui::t!("games-percent", value = network.strength)),
                        if network.active {
                            End::Chevron
                        } else {
                            End::Nothing
                        },
                    )
                }
            }
            Item::Forget(_) => plain(
                Lead::Danger(Icon::Trash),
                t::FORGET.get(),
                None,
                End::Nothing,
            ),
            Item::Volume => {
                let value = match s.sound {
                    Some(sound) if sound.muted => t::MUTED.get().to_owned(),
                    Some(sound) => percent(sound.volume),
                    None => "—".to_owned(),
                };
                let share = s
                    .sound
                    .map(|s| f32::from(if s.muted { 0 } else { s.volume.min(100) }) / 100.0);
                return self.settings_slider(
                    item,
                    Icon::Sound,
                    t::VOLUME.get(),
                    value,
                    share,
                    focused,
                );
            }
            Item::MicrophoneVolume => {
                let value = match s.microphone {
                    Some(sound) if sound.muted => t::MUTED.get().to_owned(),
                    Some(sound) => percent(sound.volume),
                    None => "—".to_owned(),
                };
                let share = s
                    .microphone
                    .map(|s| f32::from(if s.muted { 0 } else { s.volume.min(100) }) / 100.0);
                return self.settings_slider(
                    item,
                    Icon::Microphone,
                    t::MICROPHONE_VOLUME.get(),
                    value,
                    share,
                    focused,
                );
            }
            Item::Brightness => {
                let value = s
                    .brightness
                    .map_or("—".to_owned(), |b| percent(u16::from(b)));
                let share = s.brightness.map(|b| f32::from(b) / 100.0);
                return self.settings_slider(
                    item,
                    Icon::Brightness,
                    t::BRIGHTNESS.get(),
                    value,
                    share,
                    focused,
                );
            }
            Item::Output => plain(
                Lead::Icon(Icon::Sound),
                t::OUTPUT.get(),
                endpoint(&s.outputs, s.output.as_deref()),
                End::Chevron,
            ),
            Item::Input => plain(
                Lead::Icon(Icon::Microphone),
                t::INPUT.get(),
                endpoint(&s.inputs, s.input.as_deref()),
                End::Chevron,
            ),
            Item::OutputChoice(name) | Item::InputChoice(name) => {
                let (list, chosen) = match item {
                    Item::OutputChoice(_) => (&s.outputs, &s.output),
                    _ => (&s.inputs, &s.input),
                };
                let words = list
                    .iter()
                    .find(|e| e.name == *name)
                    .map_or(name.as_str(), |e| e.description.as_str());
                plain(
                    Lead::Nothing,
                    words,
                    None,
                    End::Chosen(chosen.as_deref() == Some(name)),
                )
            }
            Item::Microphone => plain(
                Lead::Icon(Icon::Microphone),
                t::MICROPHONE.get(),
                None,
                End::Switch(s.microphone.is_some_and(|m| !m.muted)),
            ),
            Item::Profile => plain(
                Lead::Icon(Icon::Gauge),
                t::PROFILE.get(),
                s.power
                    .as_ref()
                    .and_then(|p| p.active)
                    .map(|p| super::quick::profile_words(p).get().to_owned()),
                End::Chevron,
            ),
            Item::ProfileChoice(profile) => plain(
                Lead::Nothing,
                super::quick::profile_words(*profile).get(),
                None,
                End::Chosen(s.power.as_ref().and_then(|p| p.active) == Some(*profile)),
            ),
            Item::Sleep => plain(Lead::Icon(Icon::Sleep), t::SLEEP.get(), None, End::Nothing),
            Item::Restart | Item::PowerOff => {
                let (lead, words) = if *item == Item::Restart {
                    (Lead::Icon(Icon::Restart), t::RESTART.get())
                } else {
                    (Lead::Danger(Icon::Power), t::POWER_OFF.get())
                };
                return self.settings_held_row(
                    item,
                    plain(lead, words, None, End::Nothing),
                    focused,
                );
            }
            Item::Pad(device) => {
                let pad = self.controllers.iter().find(|c| c.device == *device);
                let name = page
                    .pads
                    .iter()
                    .find(|(d, _)| d == device)
                    .map_or("", |(_, name)| name.as_str());
                Choice {
                    line: pad
                        .and_then(|pad| self.controller_line(pad))
                        .map(|l| (l, false)),
                    ..plain(
                        Lead::Icon(Icon::Gamepad),
                        name,
                        Some(t::IDENTIFY.get().to_owned()),
                        End::Nothing,
                    )
                }
            }
            Item::Pair => plain(
                Lead::Icon(Icon::Bluetooth),
                t::PAIR.get(),
                None,
                End::Chevron,
            ),
            Item::FirstSteps => plain(
                Lead::Icon(Icon::Information),
                sherlock_ui::games::text::MENU_FIRST_STEPS.get(),
                None,
                End::Chevron,
            ),
        };
        self.choice_row(choice, Some(Message::SettingsItem(item.clone())), focused)
    }

    /// A volume or the brightness: its line, its value, the share under it. Left and right
    /// change it; a click on it focuses it.
    fn settings_slider<'a>(
        &self,
        item: &Item,
        icon: Icon,
        name: &str,
        value: String,
        share: Option<f32>,
        focused: bool,
    ) -> Part<'a> {
        let p = sherlock_ui::color::palette();
        let mut parts = column![
            row![
                sherlock_ui::component::icon(icon, look::QUICK_ICON, p.text_primary),
                label(name.to_owned(), look::body_size())
                    .font(typography::ui_medium())
                    .width(Length::Fill),
                muted(value, look::body_size()),
            ]
            .spacing(look::PANEL_ROW_GAP)
            .align_y(Alignment::Center)
        ]
        .spacing(look::TIGHT + 2.0);
        if let Some(share) = share {
            parts = parts.push(sherlock_ui::component::progress_bar(share));
        }
        pressing(
            focused && self.just_selected(),
            button(parts)
                .padding([look::TIGHT + 6.0, look::QUICK_CELL_PADDING])
                .width(Length::Fill)
                .on_press(Message::SettingsItem(item.clone())),
            look::panel_row(focused),
        )
    }

    /// « Redémarrer » or « Éteindre »: held, the row filling as it is.
    fn settings_held_row<'a>(&self, item: &Item, choice: Choice, focused: bool) -> Part<'a> {
        let held = if focused { self.held() } else { 0.0 };
        let share = (held * 1000.0) as u16;
        let fill: Part<'a> = if held > 0.0 {
            row![
                container(Space::new().width(Length::Fill).height(Length::Fill))
                    .width(Length::FillPortion(share.max(1)))
                    .style(look::hold_fill),
                Space::new()
                    .width(Length::FillPortion(1000 - share.min(999)))
                    .height(Length::Fill),
            ]
            .into()
        } else {
            Space::new().into()
        };
        mouse_area(stack![self.choice_row(choice, None, focused), fill])
            .on_press(Message::SettingsItem(item.clone()))
            .on_release(Message::HoldEnd)
            .into()
    }

    /// « À propos » and « Stockage ».
    fn system_rows<'a>(&self, page: &Settings) -> Part<'a> {
        let about = &page.status.about;
        let mut rows = column![].spacing(look::TIGHT);
        if let Some(system) = &about.system {
            rows = rows.push(info(t::VERSION.get(), system.clone()));
        }
        if let Some(kernel) = &about.kernel {
            rows = rows.push(info(t::KERNEL.get(), kernel.clone()));
        }
        if let Some(host) = &about.host {
            rows = rows.push(info(t::COMPUTER.get(), host.clone()));
        }
        rows = rows.push(info(t::LANGUAGE.get(), t::LANGUAGE_NAME.get().to_owned()));
        if !page.status.disks.is_empty() {
            rows = rows.push(group(t::STORAGE.get()));
            for disk in &page.status.disks {
                let name = if disk.home {
                    t::DISK_HOME.get()
                } else {
                    t::DISK_SYSTEM.get()
                };
                let words = sherlock_ui::t!(
                    "games-settings-free",
                    free = look::bytes(disk.free),
                    total = look::bytes(disk.total)
                );
                let used = 1.0 - disk.free as f32 / disk.total.max(1) as f32;
                rows = rows.push(
                    container(
                        column![
                            row![
                                sherlock_ui::component::icon(
                                    Icon::Drive,
                                    look::QUICK_ICON,
                                    sherlock_ui::color::palette().text_primary,
                                ),
                                label(name.to_owned(), look::body_size())
                                    .font(typography::ui_medium())
                                    .width(Length::Fill),
                                muted(words, look::body_size()),
                            ]
                            .spacing(look::PANEL_ROW_GAP)
                            .align_y(Alignment::Center),
                            sherlock_ui::component::progress_bar(used.clamp(0.0, 1.0)),
                        ]
                        .spacing(look::TIGHT + 2.0),
                    )
                    .padding([look::TIGHT + 6.0, look::QUICK_CELL_PADDING]),
                );
            }
        }
        rows.into()
    }

    /// The hints: choose (or hold), back, the sections with LB and RB; the keyboard's own.
    pub(crate) fn settings_hints(
        &self,
        page: &Settings,
    ) -> Vec<(look::Button, sherlock_ui::i18n::Tr)> {
        use look::Button::*;
        use sherlock_ui::games::text as g;
        if page.keyboard.is_some() && self.input.now.marks() {
            return vec![
                (South, g::HINT_SELECT),
                (Start, g::HINT_DONE),
                (East, g::HINT_CLOSE),
            ];
        }
        if page.keyboard.is_some() {
            return vec![(South, g::HINT_DONE), (East, g::HINT_CLOSE)];
        }
        let first = if page.holds() {
            g::HINT_HOLD
        } else {
            g::HINT_SELECT
        };
        let back = if page.pane == Pane::Sections && page.sub == Sub::None {
            g::HINT_CLOSE
        } else {
            g::HINT_BACK
        };
        vec![(South, first), (East, back), (Shoulders, t::HINT_SECTIONS)]
    }
}

/// A line that cannot be chosen: a name, its value.
fn info<'a>(name: &str, value: String) -> Part<'a> {
    container(
        row![
            label(name.to_owned(), look::body_size())
                .font(typography::ui_medium())
                .width(Length::Fill),
            muted(value, look::body_size()),
        ]
        .spacing(look::PANEL_ROW_GAP)
        .align_y(Alignment::Center),
    )
    .padding([0.0, look::QUICK_CELL_PADDING])
    .height(look::PANEL_ROW - 8.0)
    .center_y(look::PANEL_ROW - 8.0)
    .into()
}

/// A sentence under or between the rows.
fn line<'a>(words: String) -> Part<'a> {
    container(muted(words, look::meta_size() + 1.0))
        .padding([look::TIGHT, look::QUICK_CELL_PADDING])
        .into()
}

/// A group's title among the rows.
fn group<'a>(words: &str) -> Part<'a> {
    container(overline(words))
        .padding(Padding {
            top: look::SMALL_GAP,
            left: look::TIGHT / 2.0,
            ..Padding::ZERO
        })
        .into()
}

/// How a network is protected, in words.
fn security_words(security: Security) -> String {
    match security {
        Security::Open => t::OPEN_NETWORK,
        Security::Psk | Security::Sae => t::SECURED,
        Security::Other => t::ENTERPRISE,
    }
    .get()
    .to_owned()
}

/// The description of the endpoint `chosen` among `list`.
fn endpoint(list: &[system_services::audio::Endpoint], chosen: Option<&str>) -> Option<String> {
    let chosen = chosen?;
    Some(
        list.iter()
            .find(|e| e.name == chosen)
            .map_or_else(|| chosen.to_owned(), |e| e.description.clone()),
    )
}
