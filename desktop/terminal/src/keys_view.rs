//! « Clés et identités », « Hôtes connus » and the form of an identity drawn (lot T-18).

use iced::widget::{Column, Row, column, container, row, space, text};
use iced::{Alignment, Element, Length};
use remote_hosts::Identity;
use remote_hosts::inventory::{KeyFile, KnownHost};
use sherlock_ui::component as ui;
use sherlock_ui::icon::Icon;
use sherlock_ui::{color, metrics, theme, typography};

use crate::app::{App, Message};
use crate::hosts_view::{WIDTH, field, labelled, overlay};
use crate::keys::{IDENTITY_FIRST, IdEditor, IdMsg, KeyChoice, KeysMsg, text as t};
use crate::servers::HomeMsg;

fn send(message: KeysMsg) -> Message {
    Message::Home(HomeMsg::Keys(message))
}

fn send_id(message: IdMsg) -> Message {
    send(KeysMsg::Identity(message))
}

/// A fingerprint, in the code font.
fn print<'a>(fingerprint: &str) -> Element<'a, Message> {
    ui::ellipsis(fingerprint.to_owned())
        .font(typography::code())
        .size(typography::code_small_size())
        .color(color::palette().text_secondary)
        .into()
}

/// A line of a page, on a card.
fn line<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    ui::card(content).width(Length::Fill).into()
}

impl App {
    /// The identities, then the keys of `~/.ssh`.
    pub(crate) fn keys_page(&self) -> Element<'_, Message> {
        let header = row![
            ui::title(t::KEYS.get()),
            space::horizontal(),
            ui::primary_button(t::NEW_IDENTITY.get(), Some(send_id(IdMsg::Edit(None)))),
        ]
        .spacing(metrics::GAP_ROW)
        .align_y(Alignment::Center);
        let mut list = Column::new()
            .spacing(metrics::GAP_ICON)
            .push(ui::section_label(t::IDENTITIES.get()));
        if self.hosts.store.identities.is_empty() {
            list = list.push(ui::description(t::IDENTITIES_LINE.get()));
        }
        for identity in &self.hosts.store.identities {
            list = list.push(self.identity_line(identity));
        }
        list = list.push(
            container(ui::section_label(t::FILES.get())).padding(iced::Padding {
                top: 16.0,
                ..iced::Padding::ZERO
            }),
        );
        if self.home.keys.keys.is_empty() {
            list = list.push(ui::description(t::NO_KEYS.get()));
        }
        for (index, key) in self.home.keys.keys.iter().enumerate() {
            list = list.push(self.key_line(index, key));
        }
        self.page(header, list.into())
    }

    fn identity_line<'a>(&'a self, identity: &'a Identity) -> Element<'a, Message> {
        let p = color::palette();
        let used = self
            .hosts
            .store
            .hosts
            .iter()
            .filter(|h| h.identity.as_deref() == Some(identity.id.as_str()))
            .count();
        let mut detail = Vec::new();
        if let Some(user) = &identity.user {
            detail.push(user.clone());
        }
        if let Some(key) = &identity.key_file {
            // A key of the hosts' `.ssh` named as the page's heading names it, `~/.ssh/…`.
            let in_ssh = self
                .hosts
                .ssh_dir
                .as_deref()
                .and_then(|ssh| key.strip_prefix(ssh).ok())
                .filter(|rest| !rest.as_os_str().is_empty());
            detail.push(match in_ssh {
                Some(rest) => format!("~/.ssh/{}", rest.display()),
                None => crate::context::tilde(key),
            });
        }
        let names = column![
            ui::ellipsis(identity.name.clone()).font(typography::ui_semibold()),
            ui::ellipsis(detail.join(" · "))
                .size(typography::small_size())
                .color(p.text_secondary),
        ]
        .spacing(2.0)
        .width(Length::Fill);
        line(
            row![
                ui::icon(Icon::Person, metrics::ICON_SIZE, p.text_secondary),
                names,
                text(sherlock_ui::t!("terminal-keys-used", count = used))
                    .size(typography::small_size())
                    .color(p.text_tertiary),
                ui::icon_button(
                    Icon::Compose,
                    crate::servers::text::EDIT.get(),
                    Some(send_id(IdMsg::Edit(Some(identity.id.clone())))),
                ),
            ]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center),
        )
    }

    /// A key: its kind, name, fingerprint and comment; « Copier la clé publique » and
    /// « Installer sur un serveur… », which shows the hosts to choose from under it.
    fn key_line<'a>(&'a self, index: usize, key: &'a KeyFile) -> Element<'a, Message> {
        let p = color::palette();
        let names = column![
            row![
                ui::ellipsis(key.name()).font(typography::ui_semibold()),
                ui::badge(&key.kind, theme::Tone::Neutral, false),
            ]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center),
            print(&key.fingerprint),
            ui::ellipsis(key.comment.clone())
                .size(typography::small_size())
                .color(p.text_tertiary),
        ]
        .spacing(2.0)
        .width(Length::Fill);
        let installing = self.home.keys.installing == Some(index);
        let top = row![
            ui::icon(Icon::Lock, metrics::ICON_SIZE, p.text_secondary),
            names,
            ui::secondary_button(t::COPY.get(), Some(send(KeysMsg::CopyPublic(index)))),
            ui::secondary_button(
                t::INSTALL.get(),
                Some(send(KeysMsg::InstallOn((!installing).then_some(index)))),
            ),
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center);
        let mut content = Column::new().spacing(metrics::GAP_ICON).push(top);
        if installing {
            let hosts = self.home.shown_hosts(&self.hosts.store.hosts);
            let mut choices = Row::new()
                .spacing(metrics::GAP_TIGHT * 2.0)
                .align_y(Alignment::Center)
                .push(ui::description(t::INSTALL_ON.get()));
            if hosts.is_empty() {
                choices = choices.push(ui::description(t::NO_HOSTS.get()));
            }
            for host in hosts.iter().take(8) {
                choices = choices.push(ui::secondary_button(
                    host.name.as_str(),
                    Some(send(KeysMsg::Install(index, host.alias.clone()))),
                ));
            }
            content = content.push(choices.wrap());
        }
        line(content)
    }

    /// The servers' keys this machine accepted; each forgotten after a question.
    pub(crate) fn known_page(&self) -> Element<'_, Message> {
        let header = column![
            ui::title(t::KNOWN.get()),
            ui::description(t::KNOWN_LINE.get())
        ]
        .spacing(metrics::GAP_TIGHT);
        let keys = &self.home.keys;
        if keys.known_unread {
            return self.page(header, ui::warning(t::KNOWN_UNREAD.get()));
        }
        if keys.known.is_empty() {
            return self.page(header, ui::description(t::KNOWN_NONE.get()).into());
        }
        let mut list = Column::new().spacing(metrics::GAP_ICON);
        for (index, entry) in keys.known.iter().enumerate() {
            list = list.push(self.known_line(index, entry));
        }
        self.page(header, list.into())
    }

    fn known_line<'a>(&'a self, index: usize, entry: &'a KnownHost) -> Element<'a, Message> {
        let p = color::palette();
        let name = if entry.hashed {
            t::HASHED.get().to_owned()
        } else {
            entry.names.join(", ")
        };
        let mut title = row![
            ui::ellipsis(name.clone()).font(typography::ui_semibold()),
            ui::badge(&entry.kind, theme::Tone::Neutral, false),
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center);
        if let Some(marker) = &entry.marker {
            title = title.push(ui::badge(
                marker.trim_start_matches('@'),
                theme::Tone::Warning,
                false,
            ));
        }
        let names = column![title, print(&entry.fingerprint)]
            .spacing(2.0)
            .width(Length::Fill);
        let mut content = row![
            ui::icon(Icon::Shield, metrics::ICON_SIZE, p.text_secondary),
            names
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center);
        if self.home.keys.forgetting == Some(index) {
            content = content
                .push(
                    text(sherlock_ui::t!("terminal-known-ask", host = name))
                        .size(typography::small_size())
                        .color(p.text_secondary),
                )
                .push(ui::secondary_button(
                    crate::hosts::text::CANCEL.get(),
                    Some(send(KeysMsg::Forget(None))),
                ))
                .push(ui::danger_button(
                    t::FORGET.get(),
                    Some(send(KeysMsg::ConfirmForget)),
                ));
        } else {
            content = content.push(ui::secondary_button(
                t::FORGET.get(),
                Some(send(KeysMsg::Forget(Some(index)))),
            ));
        }
        line(content)
    }

    /// The form of an identity: its name, its user, its key (one of `~/.ssh`, or a new
    /// ed25519 one), the key's passphrase for the keyring.
    pub fn identity_editor<'a>(&'a self, editor: &'a IdEditor) -> Element<'a, Message> {
        let title = match editor.original {
            Some(_) => t::TITLE_EDIT.get(),
            None => t::TITLE_NEW.get(),
        };
        let mut form = Column::new().spacing(metrics::GAP_ICON * 1.5);
        form = form.push(labelled(
            t::NAME.get(),
            field(t::NAME_HINT.get(), &editor.name, |v| {
                send_id(IdMsg::Name(v))
            })
            .id(IDENTITY_FIRST),
        ));
        form = form.push(labelled(
            t::USER.get(),
            field("", &editor.user, |v| send_id(IdMsg::User(v))),
        ));
        let mut choices = vec![KeyChoice {
            path: None,
            label: t::NO_KEY.get().to_owned(),
        }];
        choices.extend(self.home.keys.keys.iter().map(|k| KeyChoice {
            path: Some(k.private.clone()),
            label: k.name(),
        }));
        // A key typed in a host's form, not in `~/.ssh`'s list: offered too.
        if let Some(path) = &editor.key
            && !choices.iter().any(|c| c.path.as_ref() == Some(path))
        {
            choices.push(KeyChoice {
                path: Some(path.clone()),
                label: crate::context::tilde(path),
            });
        }
        let chosen = choices.iter().find(|c| c.path == editor.key).cloned();
        let generate = (!editor.generating && !editor.name.trim().is_empty())
            .then(|| send_id(IdMsg::Generate));
        let mut keys = row![
            ui::dropdown(choices, chosen, |c| send_id(IdMsg::Key(c)), 260.0),
            ui::secondary_button(t::GENERATE.get(), generate),
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center);
        if editor.generating {
            keys = keys.push(ui::spinner(metrics::ICON_SIZE));
        }
        form = form.push(labelled(t::KEY.get(), keys));
        let passphrase = crate::hosts::text::PASSPHRASE.get();
        form = form.push(labelled(
            passphrase,
            field(passphrase, &editor.secret, |v| send_id(IdMsg::Secret(v))).secure(true),
        ));
        form = form.push(ui::description(crate::hosts::text::SECRET_HINT.get()));
        let mut panel = column![ui::section_label(title), form].spacing(metrics::GAP_ICON * 1.5);
        if let Some(error) = &editor.error {
            panel = panel.push(ui::warning(error.clone()));
        }
        let mut buttons = row![].spacing(metrics::GAP_ICON).align_y(Alignment::Center);
        if editor.original.is_some() {
            buttons = buttons.push(ui::danger_button(
                crate::hosts::text::DELETE.get(),
                Some(send_id(IdMsg::Delete)),
            ));
        }
        let save = (!editor.name.trim().is_empty()).then(|| send_id(IdMsg::Save));
        buttons = buttons
            .push(space::horizontal())
            .push(ui::secondary_button(
                crate::hosts::text::CANCEL.get(),
                Some(send_id(IdMsg::Close)),
            ))
            .push(ui::primary_button(crate::hosts::text::SAVE.get(), save));
        panel = panel.push(buttons);
        overlay(self, ui::floating_panel(panel, WIDTH))
    }
}
