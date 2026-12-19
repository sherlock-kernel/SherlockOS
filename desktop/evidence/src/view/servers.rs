//! The sheet « Se connecter à un serveur… » and the sidebar's « Serveurs » (lot E-33).

use iced::widget::{Column, column, container, mouse_area, opaque, row, space};
use iced::{Alignment, Element, Length, Padding};
use sherlock_ui::animated::reveal;
use sherlock_ui::component as ui;
use sherlock_ui::evidence as look;
use sherlock_ui::icon::Icon;
use sherlock_ui::texts::evidence as t;
use sherlock_ui::theme;
use sherlock_ui::{color, metrics, typography};

use crate::app::{
    App, BOOKMARK_FIELD, CONNECT_ADDRESS_FIELD, CONNECT_PASSWORD_FIELD, ConnectSheet, HostMessage,
    Location, Message, ServerField, ServerMessage,
};
use crate::remote::Protocol;

/// The sheet is wider than a dialog: an address, then host and port side by side.
const SHEET_WIDTH: f32 = 460.0;
/// The port's field.
const PORT_WIDTH: f32 = 96.0;

fn input(field: ServerField) -> impl Fn(String) -> Message {
    move |text| Message::Server(ServerMessage::Input(field, text))
}

/// The width of `label` in the sidebar's font, bold when `active`.
fn label_width(label: &str, active: bool) -> f32 {
    let font = if active {
        typography::ui_semibold()
    } else {
        typography::ui()
    };
    sherlock_ui::ellipsis::width(label, font, typography::ui_size())
}

/// The room for a name in an item of the sidebar `indent` to the right: its width minus its
/// padding and its icon.
fn name_room(indent: f32) -> f32 {
    let (_, side, _) = metrics::SIDEBAR_PADDING;
    metrics::SIDEBAR_WIDTH
        - 2.0 * side
        - 2.0 * metrics::NAV_ITEM_PADDING
        - metrics::ICON_SIZE
        - metrics::GAP_ICON
        - indent
}

/// `name` cut to `room` with « … », and the whole name when it was cut.
fn cut(name: &str, room: f32, active: bool) -> (String, Option<String>) {
    let shown = sherlock_ui::ellipsis::fit(name, room, |s| label_width(s, active));
    match shown {
        std::borrow::Cow::Borrowed(whole) => (whole.to_owned(), None),
        std::borrow::Cow::Owned(cut) => (cut, Some(name.to_owned())),
    }
}

/// `item`, with the whole name `full` beside it on hover when it was cut.
fn whole_on_hover<'a>(
    item: ui::Control<'a, Message>,
    full: Option<String>,
) -> Element<'a, Message> {
    match full {
        Some(full) => iced::widget::tooltip(
            item,
            container(ui::body(full))
                .padding(metrics::MENU_PADDING)
                .style(theme::tooltip),
            iced::widget::tooltip::Position::Right,
        )
        .into(),
        None => item.into(),
    }
}

impl App {
    /// The sheet « Se connecter à un serveur… », fading in; the server's identity in its
    /// place when gvfs asks about it.
    pub(crate) fn connect_sheet<'a>(&'a self, sheet: &'a ConnectSheet) -> Element<'a, Message> {
        let card = match &sheet.question {
            Some(question) => {
                let server = sheet.to_address().map(|a| a.display()).unwrap_or_default();
                let detail = if question.is_ssh_key() {
                    t::server_identity_key(&server, &question.detail())
                } else {
                    t::server_identity_certificate(&server, &question.detail())
                };
                column![
                    ui::body(t::SERVER_IDENTITY_UNKNOWN.get())
                        .font(typography::ui_semibold())
                        .size(typography::card_title_size()),
                    ui::description(detail),
                    row![
                        space::horizontal(),
                        ui::secondary_button(
                            t::CANCEL.get(),
                            Some(Message::Server(ServerMessage::Cancel))
                        ),
                        ui::primary_button(
                            t::SERVER_IDENTITY_ACCEPT.get(),
                            Some(Message::Server(ServerMessage::Accept))
                        ),
                    ]
                    .spacing(metrics::BUTTON_STACK_GAP),
                ]
                .spacing(metrics::PREVIEW_GAP)
            }
            None => self.connect_fields(sheet),
        };
        let panel = ui::floating_panel(card, SHEET_WIDTH);
        let level = self
            .remote
            .fade
            .as_ref()
            .map_or(1.0, |f| f.value(self.now()));
        let panel = reveal(panel)
            .opacity(level)
            .offset(0.0, (1.0 - level) * metrics::LIST_SLIDE);
        opaque(container(panel).center(Length::Fill).style(theme::scrim))
    }

    fn connect_fields<'a>(&'a self, sheet: &'a ConnectSheet) -> Column<'a, Message> {
        let submit = Message::Server(ServerMessage::Submit);
        let field = |placeholder: &str, value: &'a str, which: ServerField| {
            ui::text_field(placeholder, value, None)
                .on_input(input(which))
                .on_submit(submit.clone())
        };
        let protocol = sheet.protocol();
        // WebDAV is chosen over HTTPS; `dav://` typed in the address keeps plain HTTP.
        let choices = [
            Protocol::Sftp,
            Protocol::Ftp,
            Protocol::Ftps,
            Protocol::Davs,
            Protocol::Smb,
        ]
        .iter()
        .map(|&p| {
            let active = protocol == p || (p == Protocol::Davs && protocol == Protocol::Dav);
            (
                p.short_label(),
                active,
                Some(Message::Server(ServerMessage::Protocol(p))),
            )
        })
        .collect();
        let mut card = column![
            ui::body(t::CONNECT_TITLE.get())
                .font(typography::ui_semibold())
                .size(typography::card_title_size()),
            ui::description(t::CONNECT_HINT),
            field(
                t::CONNECT_ADDRESS.get(),
                &sheet.address,
                ServerField::Address
            )
            .id(CONNECT_ADDRESS_FIELD),
            ui::segmented(choices),
            row![
                container(field(t::CONNECT_HOST.get(), &sheet.host, ServerField::Host))
                    .width(Length::Fill),
                container(field(t::CONNECT_PORT.get(), &sheet.port, ServerField::Port))
                    .width(PORT_WIDTH),
            ]
            .spacing(metrics::BUTTON_STACK_GAP),
            field(t::LOGIN_USER.get(), &sheet.user, ServerField::User),
        ]
        .spacing(metrics::PREVIEW_GAP);
        if protocol.has_domain() {
            card = card.push(field(
                t::LOGIN_DOMAIN.get(),
                &sheet.domain,
                ServerField::Domain,
            ));
        }
        card = card
            .push(
                field(
                    t::LOGIN_PASSWORD.get(),
                    &sheet.password,
                    ServerField::Password,
                )
                .id(CONNECT_PASSWORD_FIELD)
                .secure(true),
            )
            .push(field(
                t::CONNECT_FOLDER.get(),
                &sheet.folder,
                ServerField::Folder,
            ));
        if protocol.is_ssh() && sheet.password.is_empty() {
            card = card.push(ui::description(t::CONNECT_KEY_HINT));
        }
        if let Some(error) = &sheet.error {
            card = card.push(ui::description(error.as_str()).color(color::palette().salmon_text));
        }
        let save = row![
            ui::toggle(
                sheet.save,
                Some(|on| Message::Server(ServerMessage::Save(on)))
            ),
            ui::description(t::CONNECT_SAVE),
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center);
        let connect = (!sheet.waiting).then_some(submit.clone());
        // A saved server can be forgotten from its sheet (lot E-35).
        let forget: Element<'a, Message> = if sheet.saved {
            ui::secondary_button(
                t::FORGET_SERVER.get(),
                Some(Message::Server(ServerMessage::Forget)),
            )
            .into()
        } else {
            space::horizontal().width(0).into()
        };
        card.push(save).push(
            row![
                forget,
                space::horizontal(),
                ui::secondary_button(
                    t::CANCEL.get(),
                    Some(Message::Server(ServerMessage::Cancel))
                ),
                ui::primary_button(t::LOGIN_CONNECT.get(), connect),
            ]
            .spacing(metrics::BUTTON_STACK_GAP),
        )
    }

    /// The question before deleting a server's items for good: a server has no trash.
    pub(crate) fn delete_dialog(&self, count: usize) -> Element<'_, Message> {
        // iCloud Drive keeps them 30 days in « Suppressions récentes » (lot IC-07).
        let icloud = self
            .remote
            .confirm_delete
            .as_ref()
            .is_some_and(|paths| paths.iter().any(|p| crate::icloud::is_icloud(p)));
        let (question, detail) = match icloud {
            true => (t::ICLOUD_DELETE_QUESTION, t::icloud_delete_detail(count)),
            false => (
                t::DELETE_FOR_GOOD_QUESTION,
                t::delete_for_good_detail(count),
            ),
        };
        let actions = row![
            space::horizontal(),
            ui::secondary_button(
                t::CANCEL.get(),
                Some(Message::Server(ServerMessage::DeleteCancel))
            ),
            ui::danger_button(
                t::DELETE_FOR_GOOD.get(),
                Some(Message::Server(ServerMessage::DeleteConfirm))
            ),
        ]
        .spacing(metrics::BUTTON_STACK_GAP);
        let card = column![
            ui::body(question)
                .font(typography::ui_semibold())
                .size(typography::card_title_size()),
            ui::description(detail),
            actions,
        ]
        .spacing(metrics::PREVIEW_GAP);
        let panel = ui::floating_panel(card, metrics::DIALOG_WIDTH);
        self.over_window(super::sheets::Dialog::DeleteForGood, panel)
    }

    /// The sidebar's « Serveurs » (lots E-33, E-35, E-38): « Tous les serveurs », the page of
    /// them all, then the servers saved and those connected, each with its state. A click
    /// opens one, connecting it first; the eject button of one connected disconnects it.
    pub(crate) fn servers_section<'a>(
        &'a self,
        mut nav: Column<'a, Message>,
    ) -> Column<'a, Message> {
        let rows = self.remote.rows();
        let page = self.remote.page.is_some();
        nav = nav
            .push(ui::nav_section(t::SERVERS.get()))
            .push(ui::nav_item(
                Icon::Globe,
                t::ALL_SERVERS.get(),
                None,
                page,
                Some(Message::Server(ServerMessage::ShowPage)),
            ));
        // On the page, no server of the list is the one shown.
        let shown = self.server_shown().filter(|_| !page);
        for row in rows {
            let root = row.connected.as_ref().map(|c| c.root.clone());
            let active = root.is_some() && root == shown;
            // Not connected: its state, in the place of the count.
            let state = root.is_none().then(|| t::NOT_CONNECTED.get().to_owned());
            // Connected: its folder; otherwise it connects first.
            let open = match &root {
                Some(root) => Message::Go(Location::Folder(root.clone())),
                None => Message::Server(ServerMessage::Go(row.address.clone())),
            };
            // A long name cut with « … », whole on hover (lot E-43).
            let mut room = name_room(0.0);
            if let Some(state) = &state {
                room -= label_width(state, false) + metrics::GAP_ICON;
            }
            if row.connected.is_some() {
                room -= metrics::ICON_BUTTON;
            }
            let (shown, full) = cut(&row.name, room, active);
            let item = whole_on_hover(
                ui::nav_item_owned(Icon::Network, shown, state, active, Some(open)),
                full,
            );
            // A saved server's menu: « Modifier… », its star, « Supprimer… » (lot E-43).
            let item: Element<'_, Message> = match row.alias.clone() {
                Some(alias) => mouse_area(item)
                    .on_right_press(Message::Host(HostMessage::Menu(alias)))
                    .into(),
                None => item,
            };
            let mut line = row![container(item).width(Length::Fill)].align_y(Alignment::Center);
            if let Some(connected) = row.connected {
                line = line.push(ui::icon_button(
                    Icon::Eject,
                    t::DISCONNECT.get(),
                    Some(Message::Server(ServerMessage::Disconnect(
                        connected.address,
                    ))),
                ));
            }
            let line: Element<'_, Message> = line.into();
            nav = nav.push(line);
            // Its bookmarks under it, a step to the right (lot E-41): a click connects and
            // goes there.
            for (name, address) in row.bookmarks {
                let indent = Padding {
                    left: look::BOOKMARK_INDENT,
                    ..Padding::ZERO
                };
                // Renamed in place (lot E-43): its field, Enter keeps, Escape gives up.
                let path = address.path.clone();
                if let (Some(alias), Some((renamed, at, typed))) =
                    (&row.alias, &self.remote.renaming_mark)
                    && alias == renamed
                    && *at == path
                {
                    let field = ui::text_field(t::HOST_NAME.get(), typed, None)
                        .id(BOOKMARK_FIELD)
                        .on_input(|text| Message::Host(HostMessage::MarkInput(text)))
                        .on_submit(Message::Host(HostMessage::MarkSubmit));
                    nav = nav.push(container(field).padding(indent));
                    continue;
                }
                let (shown, full) = cut(&name, name_room(look::BOOKMARK_INDENT), false);
                let item = whole_on_hover(
                    ui::nav_item_owned(
                        Icon::Star,
                        shown,
                        None,
                        false,
                        Some(Message::Server(ServerMessage::Go(address))),
                    ),
                    full,
                );
                // Its menu: « Renommer », « Retirer des signets ».
                let item: Element<'_, Message> = match &row.alias {
                    Some(alias) => mouse_area(item)
                        .on_right_press(Message::Host(HostMessage::MarkMenu(alias.clone(), path)))
                        .into(),
                    None => item,
                };
                nav = nav.push(container(item).padding(indent));
            }
        }
        nav
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lot E-43: a long name is cut with « … » and kept whole for its tooltip; a short one is
    /// left as it is.
    #[test]
    fn a_long_name_is_cut_and_whole_on_hover() {
        let long = "Serveur de sauvegarde de la maison de campagne";
        let (shown, full) = cut(long, name_room(0.0), false);
        assert!(shown.ends_with('…') && shown.len() < long.len());
        assert_eq!(full.as_deref(), Some(long));
        assert_eq!(cut("NAS", name_room(0.0), false), ("NAS".to_owned(), None));
    }
}
