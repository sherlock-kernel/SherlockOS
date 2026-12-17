//! What « Accès rapide » draws (lot J-46), after its board (`docs/design`): the panel of lot
//! J-36 over the game or the interface alike, titled with the controller's charge and the time;
//! the game running (its cover, its name, since when, « Revenir au jeu » and « Quitter le jeu »
//! held), the sliders, the switches side by side, « Performances », « Outils »; pinned at the
//! bottom, the containers paused when there are and « Revenir au bureau ». « Limite d'images »,
//! « Énergie » and the Wi-Fi's networks open as second pages; the keyboard of a Wi-Fi password
//! shows on the left.

use iced::widget::{Space, button, column, container, row, stack};
use iced::{Alignment, Element, Length, Padding};
use sherlock_ui::games::{self as look, text as t};
use sherlock_ui::i18n::Tr;
use sherlock_ui::icon::Icon;
use sherlock_ui::typography;

use super::panel::{Choice, End, Lead};
use super::{label, muted, overline, pressing, title};
use crate::app::{App, Message, Picture};
use crate::quick::{DiscordState, Item, Page, Panel};

type Part<'a> = Element<'a, Message>;

/// The list of « Accès rapide », scrolled to keep the focused row in sight.
pub const QUICK_LIST: &str = "games-quick-list";

/// The words of a power profile.
pub(super) fn profile_words(profile: system_services::power::Profile) -> Tr {
    use system_services::power::Profile;
    match profile {
        Profile::Saver => t::POWER_SAVER,
        Profile::Balanced => t::POWER_BALANCED,
        Profile::Performance => t::POWER_PERFORMANCE,
    }
}

/// « 60 par seconde », « Aucune ».
fn fps_words(fps: u32) -> String {
    if fps == 0 {
        t::FPS_NONE.get().to_owned()
    } else {
        sherlock_ui::t!("games-fps-value", fps = fps)
    }
}

/// A group's title in the list.
fn group<'a>(words: Tr) -> Part<'a> {
    container(overline(words.get()))
        .padding(Padding {
            top: look::TIGHT,
            left: look::TIGHT / 2.0,
            ..Padding::ZERO
        })
        .into()
}

impl App {
    /// The surface of « Accès rapide »: the panel on the right over what runs, dimmed a little.
    pub fn quick_view(&self) -> Part<'_> {
        let view = self.quick_surface();
        match &self.auth {
            Some(auth) => stack![view, self.auth_layer(auth)].into(),
            None => view,
        }
    }

    /// What the surface of « Accès rapide » shows under polkit's question.
    fn quick_surface(&self) -> Part<'_> {
        let Some(menu) = &self.menu else {
            return Space::new().into();
        };
        // « Paramètres » opened from here: the whole surface, over a game too (lot J-59).
        if let Some(page) = self
            .settings
            .as_ref()
            .filter(|s| s.from == crate::settings::Origin::Quick)
        {
            let layer = self.settings_layer(page);
            return match &self.leave {
                Some(leave) => stack![layer, self.leave_layer(leave)].into(),
                None => layer,
            };
        }
        let heading = match menu.page {
            Page::Main => t::QUICK_TITLE.get().to_owned(),
            Page::Networks => t::WIFI.get().to_owned(),
            Page::Outputs => sherlock_ui::games_settings::text::OUTPUT.get().to_owned(),
            Page::Fps => t::FPS_LIMIT.get().to_owned(),
            Page::Power => t::POWER.get().to_owned(),
            // The item's name, or the entry's that opened the level shown (lot G-12b).
            Page::TrayMenu => menu
                .tray_menu
                .as_ref()
                .and_then(|m| m.shown())
                .map(|(title, _)| title.clone())
                .unwrap_or_default(),
        };
        let mut top = row![
            title(heading, look::section_title_size()),
            Space::new().width(Length::Fill),
        ]
        .spacing(look::SMALL_GAP)
        .align_y(Alignment::Center);
        if let Some(pad) = self.pad_status() {
            top = top.push(pad);
        }
        // The machine's own battery too: a laptop's matters over a game.
        if let Some(b) = &menu.status.battery {
            let mark = if b.state == system_services::battery::State::Charging {
                sherlock_ui::icon::BatteryMark::Charging
            } else {
                sherlock_ui::icon::BatteryMark::None
            };
            top = top.push(sherlock_ui::component::battery(
                b.percent,
                mark,
                Some(sherlock_ui::t!("games-battery-level", percent = b.percent)),
                sherlock_ui::color::palette().text_primary,
            ));
        }
        top = top.push(
            label(
                self.clock.clone().unwrap_or_else(super::clock),
                look::body_size(),
            )
            .font(typography::ui_semibold()),
        );
        let focused = menu.focused().filter(|_| self.input.now.rings());
        let performances = menu.performances();
        let mut list = column![].spacing(look::TIGHT);
        let mut pinned = None;
        for line in menu.rows() {
            match line.first() {
                Some(Item::Desktop) => {
                    pinned = Some(self.quick_part(&Item::Desktop, focused.as_ref()));
                    continue;
                }
                Some(Item::Resume) => {
                    list = list.push(self.game_strip(focused.as_ref()));
                    continue;
                }
                Some(first) if performances.first() == Some(first) => {
                    list = list.push(group(t::QUICK_PERFORMANCE));
                }
                Some(Item::Screenshot) => list = list.push(group(t::QUICK_TOOLS)),
                Some(Item::Tray(0)) => list = list.push(group(t::QUICK_TRAY)),
                Some(Item::Window(0)) => list = list.push(group(t::QUICK_WINDOWS)),
                _ => {}
            }
            let cells: Vec<Part<'_>> = line
                .iter()
                .map(|item| self.quick_part(item, focused.as_ref()))
                .collect();
            list = list.push(row(cells).spacing(look::TIGHT));
        }
        // Over the last row, never scrolled away: the containers paused for the game, only when
        // there are (`surroundings`), and the result of a change.
        let mut lines = Vec::new();
        if menu.page == Page::Main
            && menu.game
            && let Some(count) = self
                .kept
                .as_ref()
                .map(|k| k.containers.len())
                .filter(|n| *n > 0)
        {
            lines.push(sherlock_ui::t!("games-quick-containers", count = count));
        }
        lines.extend(self.notice.clone());
        if !lines.is_empty() {
            let mut bottom = column![].spacing(look::TIGHT);
            for line in lines {
                bottom = bottom.push(
                    container(muted(line, look::meta_size())).padding([0.0, look::TIGHT / 2.0]),
                );
            }
            if let Some(last) = pinned.take() {
                bottom = bottom.push(last);
            }
            pinned = Some(bottom.into());
        }
        let hints = self.hint_bar(self.quick_hints().into_iter().map(|(b, w)| (b, w.get())));
        let body = self.panel_body(top.into(), list, QUICK_LIST, pinned, hints.into(), false);
        let left = self.quick_keyboard.as_ref().map(|(keyboard, network)| {
            column![
                title(
                    sherlock_ui::t!("games-password-for", network = network.ssid.as_str()),
                    look::section_title_size()
                ),
                self.keys(keyboard, Some(Icon::Lock)),
            ]
            .spacing(look::SMALL_GAP)
            .into()
        });
        let panel = self.panel_over(body, left, look::quick_scrim, Message::QuickToggle);
        match &self.leave {
            Some(leave) => stack![panel, self.leave_layer(leave)].into(),
            None => panel,
        }
    }

    /// The game running: its cover, its name and since when, then « Revenir au jeu » and
    /// « Quitter le jeu » held.
    fn game_strip<'a>(&'a self, focused: Option<&Item>) -> Part<'a> {
        let Some(id) = &self.quick.running else {
            return Space::new().into();
        };
        let name = self.game(id).map_or("", |g| g.name.as_str());
        let since = match self.game_since {
            Some(since) => sherlock_ui::t!(
                "games-quick-running-for",
                minutes = since.elapsed().as_secs() / 60
            ),
            None => t::PAGE_RUNNING.get().to_owned(),
        };
        let (width, height) = look::QUICK_COVER;
        let cover: Part<'a> = match self.handle(id, Picture::Cover) {
            Some(pic) => self.fill(pic, width, height, look::TIGHT).into(),
            None => Space::new().width(width).height(height).into(),
        };
        let card = container(
            row![
                cover,
                column![
                    sherlock_ui::component::ellipsis(name)
                        .size(look::body_size())
                        .font(typography::ui_semibold())
                        .width(Length::Fill),
                    muted(since, look::meta_size()),
                ]
                .spacing(2),
            ]
            .spacing(look::SMALL_GAP)
            .align_y(Alignment::Center),
        )
        .padding(look::TIGHT + 2.0)
        .width(Length::Fill)
        .style(look::panel_card);
        let height = self.quick_row_height();
        let resume = pressing(
            focused == Some(&Item::Resume) && self.just_selected(),
            button(
                container(
                    label(t::BACK_TO_GAME.get(), look::body_size()).font(typography::ui_semibold()),
                )
                .center_y(Length::Fill),
            )
            .height(height)
            .padding([0.0, look::QUICK_CELL_PADDING + 6.0])
            .on_press(Message::QuickItem(Item::Resume)),
            look::play(focused == Some(&Item::Resume)),
        );
        column![
            card,
            row![
                resume,
                Space::new().width(Length::Fill),
                self.quick_quit(focused == Some(&Item::Quit), height),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(look::TIGHT)
        .into()
    }

    /// « Quitter le jeu », held: salmon fills it as it is held.
    fn quick_quit<'a>(&self, focused: bool, height: f32) -> Part<'a> {
        let words =
            container(label(t::QUIT_GAME.get(), look::body_size()).font(typography::ui_semibold()))
                .padding([0.0, look::QUICK_CELL_PADDING + 6.0])
                .height(Length::Fill)
                .align_y(Alignment::Center);
        let held = self.held();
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
        iced::widget::mouse_area(
            container(stack![words, fill])
                .height(height)
                .padding(look::RING)
                .clip(true)
                .style(look::held(focused)),
        )
        .on_press(Message::HoldStart)
        .on_release(Message::HoldEnd)
        .into()
    }

    /// A row's height: shorter on a short screen.
    fn quick_row_height(&self) -> f32 {
        if self.logical().height < look::PANEL_SHORT {
            look::PANEL_ROW_SHORT
        } else {
            look::PANEL_ROW
        }
    }

    /// One part of the panel, as a row of the panel component, a slider under its line for the
    /// sound and the brightness.
    fn quick_part<'a>(&self, item: &Item, focused: Option<&Item>) -> Part<'a> {
        let Some(menu) = &self.menu else {
            return Space::new().into();
        };
        let s = &menu.status;
        let ringed = focused == Some(item);
        let choice = |lead: Lead, words: &str, value: Option<String>, end: End| Choice {
            target: None,
            lead,
            label: words.to_owned(),
            line: None,
            value,
            end,
        };
        let choice = match item {
            Item::Volume => {
                let value = match s.sound {
                    Some(sound) if sound.muted => t::MUTED_SOUND.get().to_owned(),
                    Some(sound) => sherlock_ui::t!("games-percent", value = sound.volume),
                    None => "—".to_owned(),
                };
                let share = s
                    .sound
                    .map(|s| f32::from(if s.muted { 0 } else { s.volume.min(100) }) / 100.0);
                return self.slider(item, Icon::Sound, t::VOLUME, value, share, ringed);
            }
            Item::Brightness => {
                let value = s.brightness.map_or("—".to_owned(), |b| {
                    sherlock_ui::t!("games-percent", value = b)
                });
                let share = s.brightness.map(|b| f32::from(b) / 100.0);
                return self.slider(item, Icon::Brightness, t::BRIGHTNESS, value, share, ringed);
            }
            Item::Wifi => choice(
                Lead::Icon(Icon::Network),
                t::WIFI.get(),
                None,
                End::Switch(s.wifi.as_ref().is_some_and(|w| w.enabled)),
            ),
            Item::Bluetooth => choice(
                Lead::Icon(Icon::Bluetooth),
                t::BLUETOOTH.get(),
                None,
                End::Switch(s.bluetooth.unwrap_or(false)),
            ),
            Item::Network(i) => {
                let Some(network) = menu.networks().get(*i) else {
                    return Space::new().into();
                };
                let secured = !matches!(network.security, system_services::network::Security::Open);
                choice(
                    Lead::Icon(if secured { Icon::Lock } else { Icon::Network }),
                    &network.ssid,
                    None,
                    End::Chosen(network.active),
                )
            }
            Item::Fps => choice(
                Lead::Icon(Icon::Chip),
                t::FPS_LIMIT.get(),
                Some(fps_words(s.fps)),
                End::Chevron,
            ),
            Item::OutputChoice(i) => choice(
                Lead::Nothing,
                s.outputs.get(*i).map_or("", |e| e.description.as_str()),
                None,
                End::Chosen(s.outputs.get(*i).map(|e| &e.name) == s.output.as_ref()),
            ),
            Item::Rate(fps) => choice(
                Lead::Nothing,
                &fps_words(*fps),
                None,
                End::Chosen(s.fps == *fps),
            ),
            Item::Power => choice(
                Lead::Icon(Icon::Power),
                t::POWER.get(),
                s.power
                    .as_ref()
                    .and_then(|p| p.active)
                    .map(|p| profile_words(p).get().to_owned()),
                End::Chevron,
            ),
            Item::Profile(profile) => choice(
                Lead::Nothing,
                profile_words(*profile).get(),
                None,
                End::Chosen(s.power.as_ref().and_then(|p| p.active) == Some(*profile)),
            ),
            Item::Counter => choice(
                Lead::Icon(Icon::Chip),
                t::OPTIONS_COUNTER.get(),
                None,
                End::Switch(menu.counter == Some(true)),
            ),
            Item::Screenshot => choice(
                Lead::Icon(Icon::Image),
                t::SCREENSHOT.get(),
                None,
                End::Nothing,
            ),
            Item::Discord => {
                let lead = Lead::Icon(Icon::Microphone);
                match self.discord_state() {
                    DiscordState::Absent => {
                        choice(lead, t::DISCORD_INSTALL.get(), None, End::Nothing)
                    }
                    DiscordState::Installing(_) => Choice {
                        line: Some((self.discord_words(), false)),
                        ..choice(lead, t::DISCORD.get(), None, End::Nothing)
                    },
                    DiscordState::Installed => choice(lead, t::DISCORD.get(), None, End::Nothing),
                    // Its state under its name: the tile is half the panel wide.
                    DiscordState::Open => Choice {
                        line: Some((self.discord_words(), false)),
                        ..choice(lead, t::DISCORD.get(), None, End::Open)
                    },
                    // Greyed, A does nothing: nothing can install it.
                    DiscordState::NoFlatpak => {
                        let greyed = Choice {
                            line: Some((self.discord_words(), false)),
                            ..choice(
                                Lead::Greyed(Icon::Microphone),
                                t::DISCORD.get(),
                                None,
                                End::Nothing,
                            )
                        };
                        return self.choice_row(greyed, None, ringed);
                    }
                }
            }
            // A companion that runs (ADR 0066): where its window is, A brings it back.
            Item::Launcher(key) => {
                let Some((companion, panel)) = s.launchers.iter().find(|(c, _)| c.key == *key)
                else {
                    return Space::new().into();
                };
                let value = match panel {
                    Panel::Shown => t::OPEN,
                    Panel::Hidden => t::COMPANION_HIDDEN,
                    Panel::Closed => t::COMPANION_BACKGROUND,
                };
                choice(
                    Lead::Icon(Icon::Maximize),
                    companion.name,
                    Some(value.get().to_owned()),
                    End::Open,
                )
            }
            // An icon of the notification area (lot G-12b): A activates it, X its menu.
            Item::Tray(i) => {
                let Some(tray) = s.tray.get(*i) else {
                    return Space::new().into();
                };
                let lead = tray
                    .icon
                    .clone()
                    .map_or(Lead::Icon(Icon::Maximize), Lead::Picture);
                choice(lead, &tray.name, None, End::Nothing)
            }
            // An entry of its menu: greyed when it does nothing, its check mark or radio choice
            // as a choice, a chevron when it opens a menu of its own.
            Item::MenuEntry(i) => {
                let entry = menu.tray_menu.as_ref().and_then(|m| m.shown());
                let Some(entry) = entry.and_then(|(_, entries)| entries.get(*i)) else {
                    return Space::new().into();
                };
                let end = match entry.toggle {
                    _ if entry.submenu => End::Chevron,
                    Some(on) => End::Chosen(on),
                    None => End::Nothing,
                };
                if !entry.enabled {
                    let shown = choice(Lead::Nothing, &entry.label, None, end);
                    return self.choice_row(shown, None, ringed);
                }
                choice(Lead::Nothing, &entry.label, None, end)
            }
            Item::Window(i) => {
                let Some(window) = s.windows.get(*i) else {
                    return Space::new().into();
                };
                choice(
                    Lead::Icon(Icon::Maximize),
                    &window.title,
                    None,
                    End::Nothing,
                )
            }
            Item::Settings(None) => choice(
                Lead::Icon(Icon::Gauge),
                sherlock_ui::games_settings::text::TITLE.get(),
                None,
                End::Chevron,
            ),
            Item::Settings(Some(_)) => choice(
                Lead::Icon(Icon::Gauge),
                sherlock_ui::games_settings::text::MORE.get(),
                None,
                End::Chevron,
            ),
            Item::Desktop => choice(
                Lead::Icon(Icon::Desktop),
                t::BACK_TO_DESKTOP.get(),
                None,
                End::Nothing,
            ),
            Item::Resume | Item::Quit => return Space::new().into(),
        };
        self.choice_row(choice, Some(Message::QuickItem(item.clone())), ringed)
    }

    /// The sound or the brightness: its line, its value, the share under it.
    fn slider<'a>(
        &self,
        item: &Item,
        icon: Icon,
        name: Tr,
        value: String,
        share: Option<f32>,
        focused: bool,
    ) -> Part<'a> {
        let mut parts = column![
            row![
                sherlock_ui::component::icon(
                    icon,
                    look::QUICK_ICON,
                    sherlock_ui::color::palette().text_primary
                ),
                label(name.get(), look::body_size())
                    .font(typography::ui_medium())
                    .width(Length::Fill),
                muted(value, look::body_size()),
            ]
            .spacing(look::TIGHT + 6.0)
            .align_y(Alignment::Center)
        ]
        .spacing(look::TIGHT + 2.0);
        if let Some(share) = share {
            parts = parts.push(sherlock_ui::component::progress_bar(share));
        }
        pressing(
            focused && self.just_selected(),
            button(parts)
                .padding([look::TIGHT + 4.0, look::QUICK_CELL_PADDING])
                .width(Length::Fill)
                .on_press(Message::QuickItem(item.clone())),
            look::panel_row(focused),
        )
    }

    /// The panel's hints: choose (or hold), then close, or back from a second page.
    /// Discord's state in words (lot J-49), for the tile, the menu's row and the first start's
    /// card: « Non installé », « Installation de Discord… 40 % » (its time while flatpak has
    /// not said how far), « Installé », « Ouvert », or why it cannot be installed.
    pub(super) fn discord_words(&self) -> String {
        match self.discord_state() {
            DiscordState::Absent => t::DISCORD_ABSENT.get().to_owned(),
            DiscordState::NoFlatpak => t::DISCORD_NO_FLATPAK.get().to_owned(),
            DiscordState::Installing(Some(percent)) => {
                sherlock_ui::t!("games-discord-progress", percent = percent)
            }
            DiscordState::Installing(None) => self
                .discord_installing()
                .unwrap_or_else(|| t::DISCORD_INSTALLING.get().to_owned()),
            DiscordState::Installed => t::INSTALLED_APP.get().to_owned(),
            DiscordState::Open => t::OPEN.get().to_owned(),
        }
    }

    pub(crate) fn quick_hints(&self) -> Vec<(look::Button, Tr)> {
        use look::Button::*;
        let back = match &self.menu {
            _ if self.leave.is_some() => t::LEAVE_STAY,
            Some(menu) if menu.page != Page::Main => t::HINT_BACK,
            _ => t::HINT_CLOSE,
        };
        if self.quick_keyboard.is_some() && self.input.now.marks() {
            vec![
                (South, t::HINT_SELECT),
                (Start, t::HINT_DONE),
                (East, t::HINT_CLOSE),
            ]
        } else if self.quick_keyboard.is_some() {
            // A physical keyboard types the password: Enter joins.
            vec![(South, t::HINT_DONE), (East, t::HINT_CLOSE)]
        } else if self.holding_needed() {
            vec![(South, t::HINT_HOLD), (East, back)]
        } else if let Some(Item::Launcher(_)) = self.menu.as_ref().and_then(|m| m.focused()) {
            vec![(South, t::HINT_OPEN), (East, back)]
        } else if self.closes_discord() {
            vec![
                (South, t::HINT_SELECT),
                (West, t::DISCORD_CLOSE),
                (East, back),
            ]
        } else if let Some(Item::Tray(_)) = self.menu.as_ref().and_then(|m| m.focused()) {
            // An icon of the notification area: A activates it, X opens its menu (lot G-12b).
            vec![
                (South, t::HINT_OPEN),
                (West, t::HINT_TRAY_MENU),
                (East, back),
            ]
        } else if self
            .menu
            .as_ref()
            .is_some_and(crate::quick::Quick::outputs_offered)
        {
            // The volume, with two outputs or more: X chooses one (lot J-61).
            vec![
                (South, t::HINT_SELECT),
                (West, sherlock_ui::games_settings::text::OUTPUT),
                (East, back),
            ]
        } else if let Some(Item::Window(_)) = self.menu.as_ref().and_then(|m| m.focused()) {
            // A window of « Fenêtres »: A shows it, X closes it (lot J-47).
            vec![
                (South, t::HINT_SELECT),
                (West, t::HINT_CLOSE_WINDOW),
                (East, back),
            ]
        } else {
            vec![(South, t::HINT_SELECT), (East, back)]
        }
    }
}
