//! The « Serveurs » page (lot E-38): the servers of the desktop's vault, shared with Inquiry,
//! as cards by group, the favourites first, searched; as Inquiry's « Serveurs » (lot T-17) and
//! Transmit's favourites. Shown in place of the files, from the sidebar's « Tous les
//! serveurs », « Aller › Serveurs » and Ctrl+Maj+K.

use iced::widget::{Column, Row, button, column, container, mouse_area, row, space};
use iced::{Alignment, Element, Length, Padding};
use sherlock_ui::color::{self, Color};
use sherlock_ui::component as ui;
use sherlock_ui::evidence as look;
use sherlock_ui::icon::Icon;
use sherlock_ui::texts::evidence as t;
use sherlock_ui::{metrics, theme, typography};

use crate::app::{
    App, HostMessage, Message, SERVERS_CARDS, SERVERS_SEARCH, Section, ServerMessage, ServerRow,
};
use crate::remote::Protocol;

fn send(message: ServerMessage) -> Message {
    Message::Server(message)
}

fn send_host(message: HostMessage) -> Message {
    Message::Host(message)
}

/// The glyph of a protocol on its square, and its tint.
fn mark(protocol: Protocol) -> (Icon, Color) {
    let p = color::palette();
    match protocol {
        Protocol::Sftp => (Icon::Network, p.accent_text),
        Protocol::Ftp | Protocol::Ftps => (Icon::Folder, p.amber_text),
        Protocol::Dav | Protocol::Davs => (Icon::Globe, p.blue),
        Protocol::Smb => (Icon::Drive, p.salmon_text),
    }
}

impl App {
    /// The page: its header (title, what it is, « Se connecter à un serveur… », the search),
    /// then the cards, or the empty and no-match states.
    pub(crate) fn servers_page(&self) -> Element<'_, Message> {
        let query = self.remote.page.as_ref().map_or("", |p| p.query.as_str());
        let names = column![
            ui::title(t::SERVERS.get()),
            ui::description(t::SERVERS_HINT)
        ]
        .spacing(metrics::GAP_TIGHT)
        .width(Length::Fill);
        let rows = self.remote.rows();
        let mut top = row![names]
            .spacing(metrics::GAP_ROW)
            .align_y(Alignment::Center);
        // Empty, the page's own button says it, once.
        if !rows.is_empty() {
            top = top.push(ui::primary_button(
                t::CONNECT_SERVER.get(),
                Some(send(ServerMessage::Open)),
            ));
        }
        let pad = look::SERVERS_PADDING;
        let room = self.size.width - self.panes().sidebar_width() - 2.0 * pad;
        let mut header = Column::new().push(top).spacing(metrics::GAP_ROW);
        if !rows.is_empty() {
            header = header.push(ui::search_field(
                t::SERVERS_SEARCH.get(),
                query,
                Some(|q| send(ServerMessage::Query(q))),
                SERVERS_SEARCH,
                look::SERVERS_SEARCH_WIDTH.min(room.max(0.0)),
            ));
        }
        let content: Element<'_, Message> = if rows.is_empty() {
            self.servers_empty()
        } else {
            let shown = self.remote.page_rows();
            if shown.is_empty() {
                container(ui::description(t::servers_no_match(query.trim())))
                    .padding([metrics::GAP_ROW, 0.0])
                    .into()
            } else {
                self.server_cards(shown)
            }
        };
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
            }))
            .id(SERVERS_CARDS)
            .height(Length::Fill),
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    /// The cards, a line at a time, under the heading of their section: the favourites, each
    /// group, then the others (only named when there is another section).
    fn server_cards(&self, shown: Vec<ServerRow>) -> Element<'_, Message> {
        let columns = self.servers_columns();
        let chosen = self.remote.page.as_ref().and_then(|p| p.chosen);
        let named = shown.iter().any(|r| r.section() != Section::Others);
        // A server with bookmarks: every card has room for their line, the lines stay even.
        let marked = shown.iter().any(|r| !r.bookmarks.is_empty());
        let mut list = Column::new().spacing(look::SERVER_CARD_GAP);
        let mut line: Vec<Element<'_, Message>> = Vec::new();
        let flush = |list: Column<'static, Message>, line: &mut Vec<Element<'static, Message>>| {
            if line.is_empty() {
                return list;
            }
            list.push(Row::with_children(std::mem::take(line)).spacing(look::SERVER_CARD_GAP))
        };
        let mut current = None;
        for (index, server) in shown.into_iter().enumerate() {
            let section = server.section();
            if current.as_ref() != Some(&section) {
                list = flush(list, &mut line);
                let heading = match &section {
                    Section::Favourites => Some(t::SERVERS_FAVOURITES.get().to_owned()),
                    Section::Group(group) => Some(group.replace('/', " › ")),
                    Section::Others => named.then(|| t::SERVERS_OTHERS.get().to_owned()),
                };
                if let Some(heading) = heading {
                    list = list.push(container(ui::section_label(&heading)).padding(Padding {
                        top: if index == 0 { 0.0 } else { metrics::GAP_ROW },
                        ..Padding::ZERO
                    }));
                }
                current = Some(section);
            }
            line.push(server_card(server, chosen == Some(index), marked));
            if line.len() == columns {
                list = flush(list, &mut line);
            }
        }
        flush(list, &mut line).into()
    }

    /// No server saved nor connected: what the page is for, and the way to fill it.
    fn servers_empty(&self) -> Element<'_, Message> {
        let p = color::palette();
        let square = container(ui::icon(Icon::Globe, 28.0, p.accent_text))
            .center(look::SERVERS_EMPTY_MARK)
            .style(look::server_mark(p.accent_text));
        let content = column![
            square,
            ui::title(t::SERVERS_EMPTY_TITLE.get()),
            container(ui::description(t::SERVERS_EMPTY_LINE).align_x(Alignment::Center))
                .max_width(look::SERVERS_EMPTY_WIDTH),
            ui::primary_button(t::CONNECT_SERVER.get(), Some(send(ServerMessage::Open))),
        ]
        .spacing(metrics::GAP_ROW)
        .align_x(Alignment::Center);
        container(content)
            .width(Length::Fill)
            .padding([metrics::GAP_ROW, 0.0])
            .center_x(Length::Fill)
            .into()
    }
}

/// A server's bookmarks on its card (lot E-41): the first ones, each connecting and going to
/// its folder, then how many more.
fn bookmark_chips(server: &ServerRow) -> Element<'static, Message> {
    let mut line = Row::new()
        .spacing(metrics::GAP_TIGHT * 3.0)
        .align_y(Alignment::Center);
    for (name, address) in server.bookmarks.iter().take(look::CARD_BOOKMARKS) {
        line = line.push(ui::chip(
            name.clone(),
            false,
            Some(send(ServerMessage::Go(address.clone()))),
        ));
    }
    let more = server.bookmarks.len().saturating_sub(look::CARD_BOOKMARKS);
    if more > 0 {
        line = line.push(
            ui::body(t::bookmarks_more(more))
                .size(typography::small_size())
                .color(color::palette().text_tertiary),
        );
    }
    container(line)
        .width(Length::Fill)
        .height(look::CARD_BOOKMARKS_HEIGHT)
        .align_y(Alignment::Center)
        .clip(true)
        .into()
}

/// The star of a saved server's card, amber when it is a favourite; its words on hover.
fn star_button(label: &'static str, tint: Color, press: Message) -> Element<'static, Message> {
    let star = sherlock_ui::component::pressable(
        button(
            container(ui::icon(Icon::Star, metrics::ICON_SIZE, tint)).center(metrics::ICON_BUTTON),
        )
        .padding(0)
        .style(theme::icon_button)
        .on_press(press),
        true,
    );
    iced::widget::tooltip(
        star,
        container(ui::body(label))
            .padding(metrics::MENU_PADDING)
            .style(theme::tooltip),
        iced::widget::tooltip::Position::Bottom,
    )
    .into()
}

/// A server's card: its protocol's square, its name and machine, its protocol's badge; under
/// them its bookmarks (`marked`: one card of the page has some), then whether it is connected,
/// with « Ouvrir » and « Déconnecter » when it is. A click connects it if needed and shows its
/// folder.
fn server_card(server: ServerRow, chosen: bool, marked: bool) -> Element<'static, Message> {
    let p = color::palette();
    let protocol = server.target.protocol;
    let (glyph, tint) = mark(protocol);
    let square = container(ui::icon(glyph, metrics::ICON_SIZE, tint))
        .center(look::SERVER_MARK)
        .style(look::server_mark(tint));
    let names = column![
        ui::ellipsis(server.name.clone()).font(typography::ui_semibold()),
        ui::ellipsis(server.target.display())
            .font(typography::code())
            .size(typography::code_small_size())
            .color(p.text_secondary),
    ]
    .spacing(2.0)
    .width(Length::Fill);
    let mut top = row![
        square,
        names,
        ui::badge(protocol.short_label(), theme::Tone::Neutral, false)
    ]
    .spacing(metrics::GAP_ICON)
    .align_y(Alignment::Center);
    // A saved server's star: a favourite at a click, in Inquiry too (lot E-43).
    if let Some(alias) = &server.alias {
        let (label, tint) = match server.favourite {
            true => (t::REMOVE_FAVOURITE.get(), p.amber_text),
            false => (t::ADD_FAVOURITE.get(), p.text_tertiary),
        };
        top = top.push(star_button(
            label,
            tint,
            send_host(HostMessage::Star(alias.clone(), !server.favourite)),
        ));
    }
    let state: Element<'static, Message> = match &server.connected {
        Some(connected) => row![
            container(space())
                .width(look::SERVER_DOT)
                .height(look::SERVER_DOT)
                .style(look::server_dot(p.accent)),
            ui::body(t::SERVERS_CONNECTED.get())
                .size(typography::small_size())
                .color(p.text_secondary),
            space::horizontal(),
            ui::secondary_button(
                t::SERVERS_DISCONNECT.get(),
                Some(send(ServerMessage::Disconnect(connected.address.clone()))),
            ),
            ui::secondary_button(
                t::SERVERS_OPEN.get(),
                Some(send(ServerMessage::Go(server.address.clone()))),
            ),
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center)
        .into(),
        None => ui::body(t::NOT_CONNECTED.get())
            .size(typography::small_size())
            .color(p.text_tertiary)
            .into(),
    };
    let mut content = column![top].spacing(metrics::GAP_ICON);
    let mut height = look::SERVER_CARD_HEIGHT;
    if marked {
        content = content.push(bookmark_chips(&server));
        height += look::CARD_BOOKMARKS_HEIGHT + metrics::GAP_ICON;
    }
    let content = content.push(space::vertical()).push(state);
    let card = sherlock_ui::component::pressable(
        button(content)
            .width(look::SERVER_CARD_WIDTH)
            .height(height)
            .padding(look::SERVER_CARD_PADDING)
            .on_press(send(ServerMessage::Go(server.address)))
            .style(look::server_card(chosen)),
        true,
    );
    // A saved server's menu: « Modifier… », its star, « Supprimer… » (lot E-43).
    match server.alias {
        Some(alias) => mouse_area(card)
            .on_right_press(send_host(HostMessage::Menu(alias)))
            .into(),
        None => card,
    }
}
