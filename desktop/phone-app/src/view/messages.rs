//! « Messages »: the conversations on the left, the most recent first; on the right the one
//! open with its bubbles and the reply field, or « Nouveau message ». iOS' limits are said
//! above the list and in the conversation; the Android phone has none of them, and its MMS
//! show their pictures with « Enregistrer ».

use iced::widget::{Column, button, column, container, row, space, text};
use iced::{Alignment, Element, Length, Padding};
use sherlock_ui::component as ui;
use sherlock_ui::icon::Icon;
use sherlock_ui::phone::app as t;
use sherlock_ui::{color, metrics, typography};

use super::{Which, avatar, centered, head, note};
use crate::app::{App, Message, Pane, typed_number};
use crate::look;
use crate::service::{Attachment, Conversation, Kind, Snapshot, Status, Text};
use crate::when;

/// The id of the reply field, and of the « À » field.
pub const DRAFT: &str = "phone-draft";
pub const RECIPIENT: &str = "phone-recipient";

impl App {
    pub(super) fn messages<'a>(&'a self, s: &'a Snapshot) -> Element<'a, Message> {
        if s.conversations.is_empty()
            && self.pane == Pane::Empty
            && let Some(state) = self.part_state(s.messages, Which::Messages)
        {
            return state;
        }
        let rule = container(iced::widget::Space::new())
            .width(metrics::BORDER_WIDTH)
            .height(Length::Fill)
            .style(look::divider);
        row![self.conversation_list(s), rule, self.pane(s)]
            .height(Length::Fill)
            .into()
    }

    fn conversation_list<'a>(&'a self, s: &'a Snapshot) -> Element<'a, Message> {
        let new = ui::icon_button(
            Icon::Compose,
            t::NEW_MESSAGE.get(),
            Some(Message::NewMessage),
        );
        let head = head(t::MESSAGES.get(), None, Some(new.into()));
        let mut list = Column::new().spacing(metrics::GAP_TIGHT);
        for conversation in &s.conversations {
            list = list.push(self.conversation_row(conversation));
        }
        let iphone = s.kind == Kind::Iphone;
        let body: Element<'a, Message> = if s.conversations.is_empty() {
            let none = if iphone {
                t::NO_CONVERSATION.get()
            } else {
                t::ANDROID_NO_CONVERSATION.get()
            };
            container(ui::description(none))
                .padding([metrics::GAP_ICON, metrics::GAP_TIGHT])
                .into()
        } else {
            sherlock_ui::scroll::scroll(list)
                .height(Length::Fill)
                .into()
        };
        let (vertical, horizontal) = look::PAGE_PADDING;
        let mut all = column![head]
            .spacing(metrics::GAP_INLINE)
            .height(Length::Fill);
        if iphone {
            all = all.push(note(t::LIMITS_SHORT.get()));
        }
        container(all.push(body))
            .width(look::LIST_WIDTH)
            .height(Length::Fill)
            .padding(Padding {
                top: vertical,
                right: horizontal / 2.0,
                bottom: vertical,
                left: horizontal / 2.0,
            })
            .into()
    }

    fn conversation_row<'a>(&'a self, c: &'a Conversation) -> Element<'a, Message> {
        let p = color::palette();
        let unread = c.unread > 0;
        let now = when::civil(self.epoch, self.offset_at(self.epoch));
        let time = when::label(when::civil(c.time, self.offset_at(c.time)), now);
        let last = if c.outgoing {
            sherlock_ui::t!("phone-app-you", text = one_line(&c.last))
        } else {
            one_line(&c.last)
        };
        let title_font = if unread {
            typography::ui_semibold()
        } else {
            typography::ui_medium()
        };
        let top = row![
            ui::ellipsis(c.title.clone())
                .font(title_font)
                .width(Length::Fill),
            text(time).size(typography::small_size()).color(if unread {
                p.accent_text
            } else {
                p.text_tertiary
            }),
        ]
        .spacing(metrics::GAP_TIGHT * 3.0)
        .align_y(Alignment::Center);
        let mut bottom = row![
            ui::ellipsis(last)
                .size(typography::small_size())
                .color(if unread {
                    p.text_primary
                } else {
                    p.text_secondary
                })
                .width(Length::Fill)
        ]
        .spacing(metrics::GAP_TIGHT * 3.0)
        .align_y(Alignment::Center);
        if unread {
            bottom = bottom.push(
                container(
                    text(c.unread.min(99).to_string())
                        .size(typography::badge_size())
                        .font(typography::ui_semibold()),
                )
                .padding([0.0, 6.0])
                .center_y(18.0)
                .style(look::unread),
            );
        }
        let line = row![
            avatar(&c.title, look::AVATAR),
            column![top, bottom]
                .spacing(metrics::GAP_TIGHT)
                .width(Length::Fill)
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center)
        .height(Length::Fill);
        let open = self.pane == Pane::Conversation(c.key.clone());
        let row = button(line)
            .width(Length::Fill)
            .height(look::ROW_HEIGHT)
            .padding([0.0, metrics::LIST_ROW_PADDING / 1.5])
            .style(look::row(open))
            .on_press(Message::Conversation(c.key.clone()));
        ui::pressable(row, true)
    }

    fn pane<'a>(&'a self, s: &'a Snapshot) -> Element<'a, Message> {
        match &self.pane {
            Pane::Empty => self.no_pane(s),
            Pane::New => self.new_message(s),
            Pane::Conversation(key) => match s.conversation(key) {
                Some(c) => self.conversation(s, c),
                None => self.no_pane(s),
            },
        }
    }

    /// Nothing open: what to do, and iOS' limits in full, or what the Android phone gives.
    fn no_pane(&self, s: &Snapshot) -> Element<'_, Message> {
        let p = color::palette();
        let words = match s.kind {
            Kind::Iphone => t::LIMITS.get(),
            Kind::Android => t::ANDROID_HISTORY.get(),
        };
        let all = column![
            ui::icon(Icon::Message, look::EMPTY_GLYPH, p.text_tertiary),
            text(t::CHOOSE.get())
                .font(typography::ui_semibold())
                .size(typography::card_title_size()),
            ui::description(words).align_x(Alignment::Center),
            ui::secondary_button(t::NEW_MESSAGE.get(), Some(Message::NewMessage)),
        ]
        .spacing(metrics::GAP_ICON)
        .align_x(Alignment::Center)
        .max_width(look::EMPTY_WIDTH);
        centered(all)
    }

    /// A conversation: its head with « Appeler », its messages, the reply field.
    fn conversation<'a>(&'a self, s: &'a Snapshot, c: &'a Conversation) -> Element<'a, Message> {
        let detail = (c.title != c.number && !c.number.is_empty()).then(|| c.number.clone());
        // A group is not called.
        let one = !c.number.is_empty() && !c.number.contains(',');
        let call: Option<Element<'a, Message>> =
            (one && s.calls == phone::bus::Part::On && s.connected).then(|| {
                ui::secondary_button(t::CALL.get(), Some(Message::Call(c.number.clone()))).into()
            });
        let mut texts = column![
            ui::ellipsis(c.title.clone())
                .font(typography::ui_semibold())
                .size(typography::card_title_size())
                .width(Length::Fill)
        ];
        if let Some(detail) = detail {
            texts = texts.push(ui::description(detail));
        }
        let mut top = row![avatar(&c.title, look::AVATAR), texts.width(Length::Fill)]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center);
        if let Some(call) = call {
            top = top.push(call);
        }
        let (vertical, horizontal) = look::PAGE_PADDING;
        let header = container(top)
            .width(Length::Fill)
            .padding([vertical / 1.5, horizontal]);
        let divider = container(iced::widget::Space::new())
            .width(Length::Fill)
            .height(metrics::BORDER_WIDTH)
            .style(look::divider);
        let thread = sherlock_ui::scroll::scroll(
            container(self.bubbles(s.kind))
                .width(Length::Fill)
                .padding([vertical, horizontal]),
        )
        .height(Length::Fill)
        .anchor_bottom();
        column![
            header,
            divider,
            thread,
            container(self.composer(s)).padding(Padding {
                top: 0.0,
                right: horizontal,
                bottom: vertical,
                left: horizontal,
            })
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    /// The messages as bubbles, a moment written over them after a pause, iOS' limit first.
    fn bubbles(&self, kind: Kind) -> Element<'_, Message> {
        let p = color::palette();
        let mut all = Column::new().spacing(look::BUBBLE_GAP);
        if kind == Kind::Iphone {
            all = all.push(
                container(
                    text(t::LIMITS_THREAD.get())
                        .size(typography::small_size())
                        .color(p.text_tertiary)
                        .align_x(Alignment::Center),
                )
                .width(Length::Fill)
                .center_x(Length::Fill)
                .padding([0.0, 0.0]),
            );
        }
        let now = when::civil(self.epoch, self.offset_at(self.epoch));
        let mut last: Option<i64> = None;
        for message in &self.thread {
            if last.is_none_or(|l| message.time - l >= look::STAMP_AFTER) {
                let at = when::civil(message.time, self.offset_at(message.time));
                all = all.push(
                    container(
                        text(when::stamp(at, now))
                            .size(typography::small_size())
                            .color(p.text_tertiary),
                    )
                    .center_x(Length::Fill)
                    .padding([metrics::GAP_TIGHT * 3.0, 0.0]),
                );
            }
            last = Some(message.time);
            all = all.push(bubble(message));
        }
        all.into()
    }

    /// The reply field and « Envoyer », and what went wrong with the last one.
    fn composer<'a>(&'a self, s: &'a Snapshot) -> Element<'a, Message> {
        let connected = s.connected;
        let field = ui::text_field(
            t::WRITE.get(),
            &self.draft,
            connected.then_some(Message::Draft as fn(String) -> Message),
        )
        .id(DRAFT)
        .on_submit_maybe(self.can_send().then_some(Message::SendDraft))
        .width(Length::Fill);
        let send = ui::primary_button(t::SEND.get(), self.can_send().then_some(Message::SendDraft));
        let mut all = column![
            row![field, send]
                .spacing(metrics::GAP_ICON)
                .align_y(Alignment::Center)
        ]
        .spacing(metrics::GAP_TIGHT * 3.0);
        if let Some(failure) = &self.failure
            && let crate::service::Ask::Send { .. } = failure.ask
        {
            let words = match failure.refusal {
                crate::service::Refusal::Invalid => t::SEND_INVALID.get(),
                crate::service::Refusal::Silent => t::SEND_SILENT.get(),
            };
            all = all.push(ui::warning(words));
        }
        if let Some(failure) = &self.failure
            && let crate::service::Ask::SaveAttachment { .. } = failure.ask
        {
            all = all.push(ui::warning(t::SAVE_SILENT.get()));
        }
        all.into()
    }

    /// « Nouveau message »: the recipient, from the contacts or a number typed, then the text.
    fn new_message<'a>(&'a self, s: &'a Snapshot) -> Element<'a, Message> {
        let p = color::palette();
        let (vertical, horizontal) = look::PAGE_PADDING;
        let label = text(t::TO.get())
            .font(typography::ui_medium())
            .color(p.text_secondary);
        let to: Element<'a, Message> = match &self.to {
            Some((name, number)) => {
                let chosen = if name == number || name.is_empty() {
                    number.clone()
                } else {
                    sherlock_ui::t!(
                        "phone-app-name-number",
                        name = name.as_str(),
                        number = number.as_str()
                    )
                };
                row![
                    ui::ellipsis(chosen)
                        .font(typography::ui_medium())
                        .width(Length::Fill),
                    ui::icon_button(Icon::Close, t::UNCHOOSE.get(), Some(Message::Unchoose)),
                ]
                .align_y(Alignment::Center)
                .width(Length::Fill)
                .into()
            }
            None => ui::text_field(
                t::TO_PLACEHOLDER.get(),
                &self.to_query,
                Some(Message::Recipient as fn(String) -> Message),
            )
            .id(RECIPIENT)
            .width(Length::Fill)
            .into(),
        };
        let head = column![
            text(t::NEW_MESSAGE.get())
                .font(typography::ui_semibold())
                .size(typography::card_title_size()),
            row![label, to]
                .spacing(metrics::GAP_ICON)
                .align_y(Alignment::Center),
        ]
        .spacing(metrics::GAP_INLINE);
        let mut choices = Column::new().spacing(metrics::GAP_TIGHT);
        if self.to.is_none() {
            if let Some(number) = typed_number(&self.to_query) {
                let words = sherlock_ui::t!("phone-app-write-to", number = number.as_str());
                choices = choices.push(choice_row(
                    avatar("", look::AVATAR),
                    words,
                    None,
                    Message::Choose(number.clone(), number),
                ));
            }
            for (name, number) in &self.to_found {
                choices = choices.push(choice_row(
                    avatar(name, look::AVATAR),
                    name.clone(),
                    Some(number.clone()),
                    Message::Choose(name.clone(), number.clone()),
                ));
            }
            if self.to_found.is_empty() && s.contacts != phone::bus::Part::On {
                let words = match s.kind {
                    Kind::Iphone => t::TYPE_NUMBER.get(),
                    Kind::Android => t::ANDROID_TYPE_NUMBER.get(),
                };
                choices = choices.push(ui::description(words));
            }
        }
        let middle: Element<'a, Message> = if self.to.is_none() {
            sherlock_ui::scroll::scroll(choices)
                .height(Length::Fill)
                .into()
        } else if s.kind == Kind::Android {
            iced::widget::Space::new().height(Length::Fill).into()
        } else {
            container(note(t::LIMITS_GROUP.get()))
                .height(Length::Fill)
                .align_y(Alignment::End)
                .into()
        };
        column![
            container(head).padding([vertical, horizontal]),
            container(middle)
                .height(Length::Fill)
                .padding([0.0, horizontal]),
            container(self.composer(s)).padding([vertical, horizontal]),
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }
}

/// A contact to choose: their avatar, name and number.
fn choice_row<'a>(
    avatar: Element<'a, Message>,
    title: String,
    detail: Option<String>,
    on_press: Message,
) -> Element<'a, Message> {
    let p = color::palette();
    let mut texts = column![
        ui::ellipsis(title)
            .font(typography::ui_medium())
            .width(Length::Fill)
    ];
    if let Some(detail) = detail {
        texts = texts.push(
            text(detail)
                .size(typography::small_size())
                .color(p.text_secondary),
        );
    }
    let line = row![avatar, texts.width(Length::Fill)]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center)
        .height(Length::Fill);
    let row = button(line)
        .width(Length::Fill)
        .height(look::ROW_HEIGHT - 8.0)
        .padding([0.0, metrics::LIST_ROW_PADDING / 1.5])
        .style(look::row(false))
        .on_press(on_press);
    ui::pressable(row, true)
}

/// A message: on the left received, on the right sent with its state under it; an MMS's
/// pictures above its text.
fn bubble(message: &Text) -> Element<'_, Message> {
    let p = color::palette();
    let style: fn(&iced::Theme) -> container::Style = match (message.outgoing, message.status) {
        (false, _) => look::bubble_in,
        (true, Status::Failed) => look::bubble_failed,
        (true, _) => look::bubble_out,
    };
    let mut inside = Column::new().spacing(metrics::GAP_TIGHT * 3.0);
    for attachment in &message.attachments {
        inside = inside.push(attachment_view(message.id, attachment));
    }
    if !message.text.is_empty() || message.attachments.is_empty() {
        inside = inside.push(text(message.text.as_str()).size(typography::ui_size()));
    }
    let shape = container(inside)
        .padding([look::BUBBLE_PADDING.0, look::BUBBLE_PADDING.1])
        .max_width(look::BUBBLE_MAX_WIDTH)
        .style(style);
    if !message.outgoing {
        return row![shape, space::horizontal()].into();
    }
    let status: Element<'_, Message> = match message.status {
        Status::Sending => text(t::SENDING.get())
            .size(typography::small_size())
            .color(p.text_tertiary)
            .into(),
        Status::Sent | Status::Received => text(t::SENT.get())
            .size(typography::small_size())
            .color(p.text_tertiary)
            .into(),
        Status::Failed => row![
            ui::icon(Icon::Warning, metrics::ICON_SIZE_TINY, p.salmon_text),
            text(t::FAILED.get())
                .size(typography::small_size())
                .color(p.salmon_text),
            ui::text_link(
                text(t::RETRY.get())
                    .size(typography::small_size())
                    .font(typography::ui_semibold()),
                Message::Retry(message.id)
            ),
        ]
        .spacing(metrics::GAP_TIGHT * 3.0)
        .align_y(Alignment::Center)
        .into(),
    };
    column![
        row![space::horizontal(), shape],
        row![space::horizontal(), status],
    ]
    .spacing(metrics::GAP_TIGHT)
    .into()
}

/// An MMS's file: the phone's picture of it (else its kind), and « Enregistrer », which asks
/// the phone for the file into « Téléchargements ».
fn attachment_view(id: u64, attachment: &Attachment) -> Element<'_, Message> {
    let p = color::palette();
    let kind = if attachment.mime.starts_with("image/") {
        sherlock_ui::android::SMS_PHOTO
    } else if attachment.mime.starts_with("video/") {
        sherlock_ui::android::SMS_VIDEO
    } else if attachment.mime.starts_with("audio/") {
        sherlock_ui::android::SMS_AUDIO
    } else {
        sherlock_ui::android::SMS_ATTACHMENT
    };
    let picture: Element<'_, Message> = match &attachment.thumbnail {
        Some(handle) => iced::widget::image(handle.clone())
            .width(look::THUMBNAIL)
            .height(look::THUMBNAIL)
            .content_fit(iced::ContentFit::Cover)
            .border_radius(metrics::GAP_TIGHT * 3.0)
            .into(),
        None => row![
            ui::icon(Icon::Image, metrics::ICON_SIZE, p.text_secondary),
            text(kind.get()).size(typography::small_size()),
        ]
        .spacing(metrics::GAP_TIGHT * 3.0)
        .align_y(Alignment::Center)
        .into(),
    };
    let save = ui::text_link(
        text(t::SAVE.get())
            .size(typography::small_size())
            .font(typography::ui_semibold()),
        Message::SaveAttachment(id, attachment.part),
    );
    column![picture, save,]
        .spacing(metrics::GAP_TIGHT * 2.0)
        .into()
}

/// A text on one line: its line breaks become spaces.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
