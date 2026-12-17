//! « Serveurs » drawn (lot T-17): the home's sidebar, the cards of the hosts by group, the
//! history, the empty and no-match states; its tab, its title bar button and the new tab's menu.

use iced::widget::{Column, Row, button, column, container, mouse_area, row, space, text};
use iced::{Alignment, Element, Length, Padding};
use remote_hosts::{Color, Host, Os, Visit};
use sherlock_ui::component as ui;
use sherlock_ui::icon::Icon;
use sherlock_ui::terminal as look;
use sherlock_ui::{color, metrics, theme, typography};

use crate::app::{App, Message};
use crate::input::Action;
use crate::servers::{
    HomeMsg, MENU_RECENT, SEARCH_FIELD, Section, Status, ago, group_key, text as t,
};
use crate::view::path_icon;
use remote_hosts::probe::Reach;

fn send(message: HomeMsg) -> Message {
    Message::Home(message)
}

/// The letters of a system on its square, and the colour it takes when the host has none.
fn os_mark(os: Option<Os>) -> Option<(&'static str, Color)> {
    let mark = match os? {
        Os::Debian => ("De", Color::Salmon),
        Os::Ubuntu => ("Ub", Color::Amber),
        Os::Raspbian => ("Pi", Color::Salmon),
        Os::Fedora => ("Fe", Color::Blue),
        Os::Rhel => ("RH", Color::Salmon),
        Os::Arch => ("Ar", Color::Blue),
        Os::Alpine => ("Al", Color::Blue),
        Os::Opensuse => ("Su", Color::Green),
        Os::Nixos => ("Nx", Color::Blue),
        Os::Freebsd => ("Fb", Color::Salmon),
        Os::Openbsd => ("Ob", Color::Amber),
        Os::Macos => ("Mc", Color::Grey),
        Os::Windows => ("Wi", Color::Blue),
        Os::Linux => ("Lx", Color::Green),
        Os::Other => return None,
    };
    Some(mark)
}

/// The square of a host: its system's letters, else its name's first letter; in its colour,
/// else its system's, else grey.
pub fn os_badge<'a>(host: &Host, size: f32) -> Element<'a, Message> {
    let mark = os_mark(host.os);
    let letters = match mark {
        Some((letters, _)) => letters.to_owned(),
        None => host
            .name
            .chars()
            .find(|c| c.is_alphanumeric())
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_default(),
    };
    let tint = crate::hosts::tint(host.color.or(mark.map(|(_, c)| c)).unwrap_or(Color::Grey));
    container(
        text(letters)
            .font(typography::ui_semibold())
            .size(size * 0.38)
            .color(tint),
    )
    .center(size)
    .style(look::os_badge(tint))
    .into()
}

/// The dot and the words of whether a host answers.
fn reach_line<'a>(status: Option<&Status>, last: String) -> Element<'a, Message> {
    let p = color::palette();
    let (dot, words) = match status {
        Some(Status::Reached(Reach::Up { .. })) => (Some(p.accent), t::UP.get().to_owned()),
        Some(Status::Reached(Reach::Down)) => (Some(p.salmon), t::DOWN.get().to_owned()),
        Some(Status::Reached(Reach::Behind(jump))) => (
            None,
            sherlock_ui::t!("terminal-servers-behind", jump = jump.clone()),
        ),
        Some(Status::Checking) => (None, t::CHECKING.get().to_owned()),
        None => (None, String::new()),
    };
    let mut line = Row::new()
        .spacing(metrics::GAP_TIGHT * 1.5)
        .align_y(Alignment::Center);
    if let Some(dot) = dot {
        line = line.push(
            container(space())
                .width(look::STATUS_DOT)
                .height(look::STATUS_DOT)
                .style(look::dot(dot)),
        );
    }
    let said = if words.is_empty() {
        last
    } else {
        format!("{words} · {last}")
    };
    line.push(
        ui::ellipsis(said)
            .size(typography::small_size())
            .color(p.text_tertiary),
    )
    .into()
}

impl App {
    /// How many cards a row of the home holds at the window's width.
    pub fn home_columns(&self) -> usize {
        let room = self.size.width - look::SERVERS_SIDEBAR - 2.0 * look::SERVERS_PADDING;
        (((room + look::HOST_CARD_GAP) / (look::HOST_CARD_WIDTH + look::HOST_CARD_GAP)) as usize)
            .max(1)
    }

    /// The home's body: its sidebar, then the section chosen.
    pub fn servers_home(&self) -> Element<'_, Message> {
        let mut nav = Column::new()
            .spacing(metrics::GAP_TIGHT)
            .push(ui::nav_section(t::TITLE.get()));
        for section in Section::ALL {
            let active = self.home.section == section;
            let tint = if active {
                color::palette().text_primary
            } else {
                color::palette().text_secondary
            };
            let glyph: Element<'_, Message> = match section {
                Section::Hosts => {
                    path_icon(look::SERVER, metrics::ICON_SIZE, metrics::ICON_STROKE, tint)
                }
                Section::Keys => ui::icon(Icon::Lock, metrics::ICON_SIZE, tint).into(),
                Section::Known => ui::icon(Icon::Shield, metrics::ICON_SIZE, tint).into(),
                Section::Forwards => ui::icon(Icon::ArrowRight, metrics::ICON_SIZE, tint).into(),
                Section::Snippets => ui::icon(Icon::Copy, metrics::ICON_SIZE, tint).into(),
                Section::History => ui::icon(Icon::History, metrics::ICON_SIZE, tint).into(),
            };
            let count = match section {
                Section::Hosts => self
                    .hosts
                    .store
                    .hosts
                    .iter()
                    .filter(|h| h.protocol.has_shell())
                    .count(),
                Section::Keys => self.hosts.store.identities.len() + self.home.keys.keys.len(),
                Section::Known => self.home.keys.known.len(),
                Section::Forwards => self
                    .hosts
                    .store
                    .hosts
                    .iter()
                    .filter(|h| h.protocol.has_shell())
                    .map(|h| h.forwards.len())
                    .sum(),
                Section::Snippets => self.hosts.store.snippets.len(),
                Section::History => self.hosts.store.history.len(),
            };
            nav = nav.push(ui::nav_item_with(
                glyph,
                section.label(),
                (count > 0).then(|| count.to_string()),
                active,
                Some(send(HomeMsg::Section(section))),
            ));
        }
        let actions = column![
            ui::primary_block(t::NEW.get(), Some(send(HomeMsg::New))),
            ui::secondary_block(t::IMPORT.get(), Some(send(HomeMsg::Import))),
        ]
        .spacing(metrics::GAP_ICON);
        let sidebar = container(column![nav, space::vertical(), actions])
            .width(look::SERVERS_SIDEBAR)
            .height(Length::Fill)
            .padding(metrics::GAP_ROW)
            .style(look::servers_sidebar);
        let page = match self.home.section {
            Section::Hosts => self.hosts_page(),
            Section::Keys => self.keys_page(),
            Section::Known => self.known_page(),
            Section::Forwards => self.forwards_page(),
            Section::Snippets => self.snippets_page(),
            Section::History => self.history_page(),
        };
        row![sidebar, crate::view::rule_vertical(), page]
            .height(Length::Fill)
            .into()
    }

    /// The hosts: the search, then the cards by group; the empty and no-match states.
    fn hosts_page<'a>(&'a self) -> Element<'a, Message> {
        let all = &self.hosts.store.hosts;
        let header = row![
            ui::title(t::HOSTS.get()),
            space::horizontal(),
            ui::search_field(
                t::SEARCH.get(),
                &self.home.query,
                Some(|q| send(HomeMsg::Query(q))),
                SEARCH_FIELD,
                320.0,
            ),
        ]
        .spacing(metrics::GAP_ROW)
        .align_y(Alignment::Center);
        if !all.iter().any(|h| h.protocol.has_shell()) {
            return self.page(header, self.empty_hosts());
        }
        let shown = self.home.shown_hosts(all);
        if shown.is_empty() {
            let none = ui::description(sherlock_ui::t!(
                "terminal-servers-no-match",
                query = self.home.query.trim().to_owned()
            ));
            return self.page(header, container(none).padding([24.0, 0.0]).into());
        }
        let columns = self.home_columns();
        let now = remote_hosts::store::now();
        let mut list = Column::new().spacing(look::HOST_CARD_GAP);
        // Favourites under their own heading, then each group, those without one last.
        let mut current: Option<(bool, (bool, String))> = None;
        let mut row_cards: Vec<Element<'_, Message>> = Vec::new();
        let flush = |list: Column<'a, Message>, cards: &mut Vec<Element<'a, Message>>| {
            if cards.is_empty() {
                return list;
            }
            list.push(Row::with_children(std::mem::take(cards)).spacing(look::HOST_CARD_GAP))
        };
        for (index, host) in shown.iter().enumerate() {
            let key = if host.favourite {
                (true, (false, String::new()))
            } else {
                (false, group_key(host))
            };
            if current.as_ref() != Some(&key) {
                let heading = if host.favourite {
                    t::FAVOURITES.get().to_owned()
                } else {
                    host.group
                        .clone()
                        .unwrap_or_else(|| t::UNGROUPED.get().to_owned())
                        .replace('/', " › ")
                };
                list = flush(list, &mut row_cards);
                list = list.push(container(ui::section_label(&heading)).padding(Padding {
                    top: if index == 0 { 0.0 } else { 8.0 },
                    ..Padding::ZERO
                }));
                current = Some(key);
            }
            row_cards.push(self.host_card(host, index == self.home.chosen, now));
            if row_cards.len() == columns {
                list = flush(list, &mut row_cards);
            }
        }
        list = flush(list, &mut row_cards);
        self.page(header, list.into())
    }

    /// A page of the home: its header, then its content, scrolled.
    pub(crate) fn page<'a>(
        &'a self,
        header: impl Into<Element<'a, Message>>,
        content: Element<'a, Message>,
    ) -> Element<'a, Message> {
        let pad = look::SERVERS_PADDING;
        column![
            container(header).padding(Padding {
                top: pad,
                right: pad,
                bottom: metrics::GAP_ROW,
                left: pad,
            }),
            sherlock_ui::scroll::scroll(container(content).width(Length::Fill).padding(Padding {
                top: 0.0,
                right: pad,
                bottom: pad,
                left: pad,
            }),)
            .height(Length::Fill),
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    /// No host yet: what the home is for, and the two ways to fill it.
    fn empty_hosts(&self) -> Element<'_, Message> {
        let p = color::palette();
        let mark = container(path_icon(look::SERVER, 28.0, 1.6, p.accent_text))
            .center(56.0)
            .style(look::os_badge(p.accent_text));
        let content = column![
            mark,
            ui::title(t::EMPTY_TITLE.get()),
            container(ui::description(t::EMPTY_LINE.get()).align_x(Alignment::Center))
                .max_width(460.0),
            row![
                ui::primary_button(t::NEW.get(), Some(send(HomeMsg::New))),
                ui::secondary_button(t::IMPORT.get(), Some(send(HomeMsg::Import))),
            ]
            .spacing(metrics::GAP_ICON),
        ]
        .spacing(metrics::GAP_ROW)
        .align_x(Alignment::Center);
        container(content)
            .width(Length::Fill)
            .padding([64.0, 0.0])
            .center_x(Length::Fill)
            .into()
    }

    /// A host's card: its square, name and address, its edit button, its tags, whether it
    /// answers and when it was last used. A click connects.
    fn host_card<'a>(&'a self, host: &'a Host, chosen: bool, now: u64) -> Element<'a, Message> {
        let p = color::palette();
        let names = column![
            ui::ellipsis(host.name.clone()).font(typography::ui_semibold()),
            ui::ellipsis(host.address())
                .font(typography::code())
                .size(typography::code_small_size())
                .color(p.text_secondary),
        ]
        .spacing(2.0)
        .width(Length::Fill);
        let edit = ui::icon_button(
            Icon::Compose,
            t::EDIT.get(),
            Some(send(HomeMsg::Edit(host.alias.clone()))),
        );
        let top = row![os_badge(host, look::OS_BADGE), names, edit]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center);
        let mut tags = Row::new().spacing(metrics::GAP_TIGHT);
        for tag in host.tags.iter().take(3) {
            tags = tags.push(ui::badge(tag, theme::Tone::Neutral, false));
        }
        let last = match host.last_used {
            Some(at) => ago(at, now),
            None => t::NEVER.get().to_owned(),
        };
        let content = column![
            top,
            tags,
            space::vertical(),
            reach_line(self.home.status.get(&host.alias), last),
        ]
        .spacing(metrics::GAP_TIGHT * 2.0);
        sherlock_ui::component::pressable(
            button(content)
                .width(look::HOST_CARD_WIDTH)
                .height(look::HOST_CARD_HEIGHT)
                .padding(14.0)
                .on_press(send(HomeMsg::Connect(host.alias.clone())))
                .style(look::host_card(chosen)),
            true,
        )
    }

    /// Every host's port forwards, by host: each opened alone in a tunnel's tab (lot T-19).
    fn forwards_page(&self) -> Element<'_, Message> {
        use crate::forwards::{kind_label, spec, text as f};
        let p = color::palette();
        let header = column![ui::title(f::TITLE.get()), ui::description(f::LINE.get())]
            .spacing(metrics::GAP_TIGHT);
        let hosts: Vec<&Host> = self
            .hosts
            .store
            .ordered()
            .into_iter()
            .filter(|h| h.protocol.has_shell() && !h.forwards.is_empty())
            .collect();
        if hosts.is_empty() {
            let none = column![
                ui::description(f::NONE.get()),
                ui::description(f::IN_FORM.get()),
            ]
            .spacing(metrics::GAP_TIGHT);
            return self.page(header, none.into());
        }
        let mut list = Column::new().spacing(metrics::GAP_ICON);
        for (n, host) in hosts.into_iter().enumerate() {
            let heading = row![
                os_badge(host, 24.0),
                ui::body(host.name.clone()).font(typography::ui_semibold()),
                space::horizontal(),
                ui::icon_button(
                    Icon::Compose,
                    t::EDIT.get(),
                    Some(send(HomeMsg::Edit(host.alias.clone()))),
                ),
            ]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center);
            list = list.push(container(heading).padding(Padding {
                top: if n == 0 { 0.0 } else { 12.0 },
                ..Padding::ZERO
            }));
            for (index, forward) in host.forwards.iter().enumerate() {
                let mut names = Column::new().spacing(2.0).width(Length::Fill);
                if !forward.name.is_empty() {
                    names = names
                        .push(ui::ellipsis(forward.name.clone()).font(typography::ui_medium()));
                }
                names = names.push(
                    ui::ellipsis(spec(forward))
                        .font(typography::code())
                        .size(typography::code_small_size())
                        .color(p.text_secondary),
                );
                let mut line = row![
                    ui::badge(kind_label(forward.kind), theme::Tone::Neutral, false),
                    names
                ]
                .spacing(metrics::GAP_ICON)
                .align_y(Alignment::Center);
                if forward.auto {
                    line = line.push(ui::badge(f::AUTO.get(), theme::Tone::Success, false));
                }
                line = line.push(ui::secondary_button(
                    f::OPEN.get(),
                    Some(send(HomeMsg::Tunnel(host.alias.clone(), index))),
                ));
                list = list.push(ui::card(line).width(Length::Fill));
            }
        }
        self.page(header, list.into())
    }

    /// The connections made, the latest first; a click connects again.
    fn history_page(&self) -> Element<'_, Message> {
        let header = ui::title(t::HISTORY.get());
        let history = &self.hosts.store.history;
        if history.is_empty() {
            return self.page(header, ui::description(t::HISTORY_EMPTY.get()).into());
        }
        let now = remote_hosts::store::now();
        let mut list = Column::new().spacing(metrics::GAP_TIGHT);
        for visit in self.hosts.store.recent() {
            list = list.push(self.visit_row(visit, now));
        }
        self.page(header, list.into())
    }

    fn visit_row<'a>(&'a self, visit: &'a Visit, now: u64) -> Element<'a, Message> {
        let p = color::palette();
        let host = self.hosts.store.get(&visit.alias);
        let name = host.map_or_else(|| visit.alias.clone(), |h| h.name.clone());
        let by = match visit.by.as_str() {
            "evidence" => "Evidence",
            _ => "Inquiry",
        };
        let mut line = row![].spacing(metrics::GAP_ICON).align_y(Alignment::Center);
        if let Some(host) = host {
            line = line.push(os_badge(host, 24.0));
        }
        line = line.push(ui::body(name).width(Length::Fill)).push(
            text(format!("{by} · {}", ago(visit.at, now)))
                .size(typography::small_size())
                .color(p.text_tertiary),
        );
        if visit.failed {
            line = line.push(ui::badge(t::FAILED.get(), theme::Tone::Warning, false));
        }
        let row = button(line)
            .width(Length::Fill)
            .padding([8.0, 12.0])
            .style(look::recipe);
        match host {
            Some(host) => sherlock_ui::component::pressable(
                row.on_press(send(HomeMsg::Connect(host.alias.clone()))),
                true,
            ),
            None => row.into(),
        }
    }

    /// The home's tab, first of the bar while it is open.
    pub fn home_tab(&self) -> Element<'_, Message> {
        let p = color::palette();
        let active = self.home.shown;
        let tint = if active {
            p.accent_text
        } else {
            p.text_secondary
        };
        let font = if active {
            typography::ui_semibold()
        } else {
            typography::ui()
        };
        let cross = look::tab_close_button(send(HomeMsg::Close), 1.0, active);
        let name = row![
            path_icon(look::SERVER, look::TAB_FLASK, metrics::ICON_STROKE, tint),
            ui::body(t::TITLE.get()).font(font),
            cross,
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center);
        let tab = button(container(name).center_y(Length::Fill))
            .padding([0.0, look::TAB_PADDING])
            .height(Length::Fill)
            .on_press(send(HomeMsg::Show))
            .style(look::tab(active));
        let line = container(space())
            .width(Length::Fill)
            .height(look::TAB_LINE);
        let line = if active {
            line.style(look::tab_line)
        } else {
            line
        };
        column![tab, line].width(Length::Shrink).into()
    }

    /// « Serveurs » in the title bar: a labelled button, found without knowing a shortcut.
    pub fn servers_button(&self) -> Element<'_, Message> {
        let p = color::palette();
        let tint = if self.home.shown {
            p.accent_text
        } else {
            p.text_primary
        };
        let content = row![
            path_icon(look::SERVER, metrics::ICON_SIZE, metrics::ICON_STROKE, tint),
            ui::body(t::TITLE.get()).color(tint),
        ]
        .spacing(metrics::GAP_TIGHT * 1.5)
        .align_y(Alignment::Center);
        sherlock_ui::component::pressable(
            button(container(content).center_y(Length::Fill))
                .height(metrics::ICON_BUTTON)
                .padding([0.0, 10.0])
                .on_press(send(HomeMsg::Open))
                .style(theme::toolbar_button),
            true,
        )
    }

    /// The new tab's menu, under the chevron beside « + »: a tab, « Serveurs », the recent
    /// hosts.
    pub fn new_tab_menu(&self, x: f32) -> Element<'_, Message> {
        use sherlock_ui::component::Trailing;
        let mut entries: Vec<Element<'_, Message>> = vec![
            ui::menu_item(
                t::NEW_TAB.get(),
                Trailing::Shortcut(look::keys::NEW_TAB.get()),
                Some(Message::Action(Action::NewTab)),
            )
            .into(),
            ui::menu_item(
                t::TITLE.get(),
                Trailing::Shortcut(look::keys::HOSTS.get()),
                Some(send(HomeMsg::Open)),
            )
            .into(),
        ];
        let recent: Vec<&Host> = self
            .hosts
            .store
            .ordered()
            .into_iter()
            .filter(|h| h.protocol.has_shell())
            .take(MENU_RECENT)
            .collect();
        if !recent.is_empty() {
            entries.push(ui::menu_separator());
            for host in recent {
                entries.push(
                    ui::menu_item(
                        host.name.as_str(),
                        Trailing::None,
                        Some(send(HomeMsg::Connect(host.alias.clone()))),
                    )
                    .into(),
                );
            }
        }
        let panel = ui::floating_menu(entries, look::MENU_WIDTH);
        let veil = mouse_area(container(space()).width(Length::Fill).height(Length::Fill))
            .on_press(send(HomeMsg::CloseNewTabMenu))
            .on_right_press(send(HomeMsg::CloseNewTabMenu));
        let x =
            (x - look::MENU_WIDTH / 2.0).clamp(0.0, (self.size.width - look::MENU_WIDTH).max(0.0));
        let y = metrics::TITLE_BAR_HEIGHT + look::TAB_BAR_HEIGHT;
        self.arriving(crate::arrive::Overlay::NewTabMenu, veil, panel, (x, y))
    }
}
