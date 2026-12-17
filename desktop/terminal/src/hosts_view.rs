//! The form of a saved host and the card of its key (lot T-05), over the window.

use iced::widget::{Column, button, column, container, mouse_area, row, space, text};
use iced::{Alignment, Element, Length};
use remote_hosts::{Auth, Color, Origin};
use sherlock_ui::component as ui;
use sherlock_ui::terminal as look;
use sherlock_ui::{color, metrics, theme, typography};

use crate::app::{App, Message};
use crate::hosts::{EDITOR_FIRST, Editor, Field, HostMsg, KeyPrompt, color_name, text as t, tint};

/// The width of the form and of the card.
pub(crate) const WIDTH: f32 = 540.0;

fn send(message: HostMsg) -> Message {
    Message::Hosts(message)
}

/// A label over its field.
pub(crate) fn labelled<'a>(
    label: &'a str,
    field: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    column![
        text(label)
            .font(typography::ui())
            .size(typography::small_size())
            .color(color::palette().text_secondary),
        field.into()
    ]
    .spacing(metrics::GAP_TIGHT)
    .width(Length::Fill)
    .into()
}

pub(crate) fn field<'a>(
    placeholder: &str,
    value: &str,
    on_input: fn(String) -> Message,
) -> iced::widget::TextInput<'a, Message> {
    ui::text_field(placeholder, value, Some(on_input)).width(Length::Fill)
}

/// The form over a scrim; a click beside it closes nothing (what is typed would be lost).
pub(crate) fn overlay<'a>(app: &App, panel: Element<'a, Message>) -> Element<'a, Message> {
    let veil = mouse_area(
        container(space())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(theme::scrim),
    );
    let x = ((app.size.width - WIDTH) / 2.0).max(0.0);
    app.arriving(app.card_open(), veil, panel, (x, look::PALETTE_TOP))
}

impl App {
    pub fn host_editor<'a>(&'a self, editor: &'a Editor) -> Element<'a, Message> {
        let p = color::palette();
        let title = match editor.original {
            Some(_) => t::TITLE_EDIT.get(),
            None => t::TITLE_NEW.get(),
        };
        let by_hand = editor.origin == Origin::SshConfig;
        let mut form = Column::new().spacing(metrics::GAP_ICON * 1.5);
        if by_hand {
            form = form.push(ui::description(t::BY_HAND.get()));
        }
        form = form.push(labelled(
            t::NAME.get(),
            field(t::NAME.get(), &editor.name, |v| {
                send(HostMsg::Field(Field::Name, v))
            })
            .id(EDITOR_FIRST),
        ));
        // A host written by hand keeps its connection in `~/.ssh/config`: shown, not edited.
        let connection = |placeholder: &str, value: &'a str, which: Field| {
            let input = ui::text_field(placeholder, value, None).width(Length::Fill);
            if by_hand {
                input
            } else {
                input.on_input(move |v| send(HostMsg::Field(which, v)))
            }
        };
        form = form.push(labelled(
            t::HOSTNAME.get(),
            connection(t::HOSTNAME_HINT.get(), &editor.hostname, Field::Hostname),
        ));
        form = form.push(
            row![
                labelled(t::USER.get(), connection("", &editor.user, Field::User)),
                container(labelled(
                    t::PORT.get(),
                    connection("22", &editor.port, Field::Port)
                ))
                .width(110.0),
            ]
            .spacing(metrics::GAP_ICON),
        );
        let auth = [
            (Auth::Default, t::AUTH_DEFAULT.get()),
            (Auth::Key, t::AUTH_KEY.get()),
            (Auth::Password, t::AUTH_PASSWORD.get()),
        ]
        .into_iter()
        .map(|(auth, label)| (label, editor.auth == auth, Some(send(HostMsg::Auth(auth)))))
        .collect();
        // An identity gives its user and key to the hosts that have none (lot T-18).
        let identities = &self.hosts.store.identities;
        if !identities.is_empty() {
            let mut choices = vec![(None, crate::keys::text::NO_IDENTITY.get().to_owned())];
            choices.extend(
                identities
                    .iter()
                    .map(|i| (Some(i.id.clone()), i.name.clone())),
            );
            let chosen = choices
                .iter()
                .find(|(id, _)| *id == editor.identity_id)
                .map(|(_, name)| name.clone());
            let ids = choices.clone();
            form = form.push(labelled(
                crate::keys::text::IDENTITY.get(),
                ui::dropdown(
                    choices.into_iter().map(|(_, name)| name).collect(),
                    chosen,
                    move |name: String| {
                        let id = ids
                            .iter()
                            .find(|(_, n)| *n == name)
                            .and_then(|(id, _)| id.clone());
                        send(HostMsg::Identity(id))
                    },
                    300.0,
                ),
            ));
            if editor.identity_id.is_some() {
                form = form.push(ui::description(crate::keys::text::IDENTITY_HINT.get()));
            }
        }
        form = form.push(labelled(t::AUTH.get(), ui::segmented(auth)));
        if editor.auth == Auth::Key {
            form = form.push(labelled(
                t::KEY.get(),
                connection("~/.ssh/id_ed25519", &editor.identity, Field::Identity),
            ));
            let has_key = !editor.identity.trim().is_empty();
            let generate = (!editor.generating && !by_hand).then(|| send(HostMsg::GenerateKey));
            let mut keys =
                row![ui::secondary_button(t::GENERATE.get(), generate)].spacing(metrics::GAP_ICON);
            if has_key {
                keys = keys
                    .push(ui::secondary_button(
                        t::COPY_PUBLIC.get(),
                        Some(send(HostMsg::CopyPublicKey)),
                    ))
                    .push(ui::secondary_button(
                        t::INSTALL.get(),
                        Some(send(HostMsg::InstallKey)),
                    ));
            }
            if editor.generating {
                keys = keys.push(ui::spinner(metrics::ICON_SIZE));
            }
            form = form.push(keys);
        }
        if editor.auth != Auth::Default {
            let label = match editor.auth {
                Auth::Key => t::PASSPHRASE.get(),
                _ => t::PASSWORD.get(),
            };
            let secret = field(label, &editor.secret, |v| {
                send(HostMsg::Field(Field::Secret, v))
            })
            .secure(true);
            form = form.push(labelled(label, secret));
            form = form.push(ui::description(t::SECRET_HINT.get()));
        }
        form = form.push(
            row![
                labelled(
                    t::JUMP.get(),
                    connection(t::JUMP_HINT.get(), &editor.jump, Field::Jump),
                ),
                labelled(
                    t::TAGS.get(),
                    field(t::TAGS_HINT.get(), &editor.tags, |v| {
                        send(HostMsg::Field(Field::Tags, v))
                    }),
                ),
            ]
            .spacing(metrics::GAP_ICON),
        );
        // Its group, where « Serveurs » shows it (lot T-19).
        form = form.push(labelled(
            crate::forwards::text::GROUP.get(),
            field(
                crate::forwards::text::GROUP_HINT.get(),
                &editor.group,
                |v| send(HostMsg::Field(Field::Group, v)),
            ),
        ));
        let mut swatches = row![sherlock_ui::component::pressable(
            button(text(t::NO_COLOR.get()).size(typography::small_size()))
                .padding([2.0, metrics::GAP_ICON])
                .on_press(send(HostMsg::Color(None)))
                .style(look::palette_item(editor.color.is_none())),
            true
        )]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center);
        for choice in Color::ALL {
            let c = tint(choice);
            let swatch = ui::colour_swatch(
                [c.r, c.g, c.b],
                editor.color == Some(choice),
                Some(send(HostMsg::Color(Some(choice)))),
            );
            swatches = swatches.push(iced::widget::tooltip(
                swatch,
                text(color_name(choice)).size(typography::small_size()),
                iced::widget::tooltip::Position::Bottom,
            ));
        }
        form = form.push(labelled(t::COLOR.get(), swatches));
        form = form.push(
            row![
                ui::toggle(editor.favourite, Some(|on| send(HostMsg::Favourite(on)))),
                ui::body(t::FAVOURITE.get()),
            ]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center),
        );
        form = form.push(self.connection_fields(editor));
        // The fields scroll in a window too low for them; the title and the buttons stay.
        let room = (self.size.height - look::PALETTE_TOP - 190.0).max(160.0);
        let mut panel = column![
            ui::section_label(title),
            container(
                sherlock_ui::scroll::scroll(container(form).padding(iced::Padding {
                    right: metrics::GAP_ICON * 1.5,
                    ..iced::Padding::ZERO
                }))
                .height(Length::Shrink)
            )
            .max_height(room),
        ]
        .spacing(metrics::GAP_ICON * 1.5);
        if let Some(error) = &editor.error {
            panel = panel.push(ui::warning(error.clone()));
        }
        let mut buttons = row![].spacing(metrics::GAP_ICON).align_y(Alignment::Center);
        if editor.original.is_some() {
            buttons = buttons.push(ui::danger_button(
                t::DELETE.get(),
                Some(send(HostMsg::Delete)),
            ));
        }
        buttons = buttons
            .push(space::horizontal())
            .push(ui::secondary_button(
                t::CANCEL.get(),
                Some(send(HostMsg::CloseEditor)),
            ))
            .push(ui::primary_button(t::SAVE.get(), Some(send(HostMsg::Save))));
        panel = panel.push(buttons);
        let _ = p;
        overlay(self, ui::floating_panel(panel, WIDTH))
    }

    /// A new or changed key, said plainly before anything is sent to the server.
    pub fn host_key_card<'a>(&'a self, prompt: &'a KeyPrompt) -> Element<'a, Message> {
        let p = color::palette();
        let host = prompt.host.address();
        let mut card = Column::new().spacing(metrics::GAP_ICON * 1.5);
        if prompt.changed {
            card = card
                .push(ui::warning(sherlock_ui::t!(
                    "terminal-host-changed-title",
                    host = host.clone()
                )))
                .push(ui::body(t::CHANGED_BODY.get()));
        } else {
            card = card
                .push(ui::title(sherlock_ui::t!(
                    "terminal-host-new-key-title",
                    host = host.clone()
                )))
                .push(ui::body(t::NEW_KEY_BODY.get()));
        }
        for key in &prompt.keys {
            card = card.push(
                row![
                    text(key.kind.clone())
                        .font(typography::code())
                        .size(typography::small_size())
                        .color(p.text_tertiary)
                        .width(150.0),
                    text(key.fingerprint.clone())
                        .font(typography::code())
                        .size(typography::small_size())
                        .color(p.text_primary),
                ]
                .spacing(metrics::GAP_ICON),
            );
        }
        let confirm = if prompt.changed {
            ui::danger_button(t::REPLACE.get(), Some(send(HostMsg::Trust)))
        } else {
            ui::primary_button(t::TRUST.get(), Some(send(HostMsg::Trust)))
        };
        card = card.push(
            row![
                space::horizontal(),
                ui::secondary_button(t::CANCEL.get(), Some(send(HostMsg::CancelPrompt))),
                confirm,
            ]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center),
        );
        overlay(self, ui::floating_panel(card, WIDTH))
    }

    /// What starts with the connection (lot T-19): the command the server's shell runs, and
    /// the port forwards, each started with it or from « Redirections ».
    fn connection_fields<'a>(&'a self, editor: &'a Editor) -> Element<'a, Message> {
        use crate::forwards::{RowEdit, kind_label, text as f};
        use remote_hosts::ForwardKind;
        let mut part = Column::new().spacing(metrics::GAP_ICON * 1.5);
        part = part.push(labelled(
            f::STARTUP.get(),
            field(f::STARTUP_HINT.get(), &editor.startup, |v| {
                send(HostMsg::Field(Field::Startup, v))
            })
            .font(typography::code()),
        ));
        part = part.push(ui::description(f::STARTUP_LINE.get()));
        let mut rules = Column::new().spacing(metrics::GAP_ICON);
        for (index, rule) in editor.forwards.iter().enumerate() {
            let kinds = [
                ForwardKind::Local,
                ForwardKind::Remote,
                ForwardKind::Dynamic,
            ]
            .into_iter()
            .map(|kind| {
                (
                    kind_label(kind),
                    rule.kind == kind,
                    Some(send(HostMsg::Forward(index, RowEdit::Kind(kind)))),
                )
            })
            .collect();
            let mut line = row![
                container(
                    ui::text_field(f::PORT_HINT.get(), &rule.port, None)
                        .width(Length::Fill)
                        .on_input(move |v| { send(HostMsg::Forward(index, RowEdit::Port(v))) })
                        .font(typography::code())
                )
                .width(90.0),
            ]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center);
            if rule.kind != ForwardKind::Dynamic {
                line = line
                    .push(ui::icon(
                        sherlock_ui::icon::Icon::ArrowRight,
                        metrics::ICON_SIZE_SMALL,
                        color::palette().text_tertiary,
                    ))
                    .push(
                        ui::text_field(f::TO_HINT.get(), &rule.to, None)
                            .width(Length::Fill)
                            .on_input(move |v| send(HostMsg::Forward(index, RowEdit::To(v))))
                            .font(typography::code()),
                    );
            } else {
                line = line.push(space::horizontal());
            }
            line = line.push(ui::icon_button(
                sherlock_ui::icon::Icon::Trash,
                f::REMOVE.get(),
                Some(send(HostMsg::Forward(index, RowEdit::Remove))),
            ));
            // The kind on its own line, wide enough for its three words; then the name, then
            // the ports.
            let head = row![
                container(ui::segmented(kinds)).width(300.0),
                space::horizontal(),
                ui::toggle_to(
                    rule.auto,
                    Some(send(HostMsg::Forward(index, RowEdit::Auto(!rule.auto))))
                ),
                text(f::AUTO.get()).size(typography::small_size()),
            ]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center);
            let name = ui::text_field(f::NAME_HINT.get(), &rule.name, None)
                .width(Length::Fill)
                .on_input(move |v| send(HostMsg::Forward(index, RowEdit::Name(v))));
            rules = rules.push(ui::card(
                column![head, name, line].spacing(metrics::GAP_ICON),
            ));
        }
        let add = (editor.forwards.len() < remote_hosts::vault::MAX_PER_HOST)
            .then(|| send(HostMsg::AddForward));
        rules = rules.push(row![ui::secondary_button(f::ADD.get(), add)]);
        part.push(labelled(f::TITLE.get(), rules)).into()
    }
}
