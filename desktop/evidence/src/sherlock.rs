//! Sherlock in Evidence (lot SH-10, `docs/design/sherlock-v2.md`): a panel beside the files,
//! about the selection. It shows what is selected, the quick actions that fit it (the entries of
//! « Demander à Sherlock », lot A-32), each writing its request in the field to read or change
//! before sending, a field, then the conversation as the application draws it (his calls as
//! cards, his words). The request names the paths and attaches the files; Sherlock reads them
//! through his own tools, and anything he changes waits for the consent window of the system
//! (ADR 0031): nothing in this panel answers a consent. Ctrl + Maj + S shows or hides it.

use std::path::PathBuf;

use iced::widget::{Column, column, container, row, space, text};
use iced::{Alignment, Element, Length, Task};
use sherlock_conversations::Id;
use sherlock_conversations::client::ClientError;
use sherlock_ui::ask::About;
use sherlock_ui::component as ui;
use sherlock_ui::icon::Icon;
use sherlock_ui::texts::evidence as t;
use sherlock_ui::{color, metrics, typography};

use crate::app::{App, Message};

/// The panel's field, focused when it opens.
pub const FIELD: &str = "evidence-sherlock";

/// The panel's width.
pub const WIDTH: f32 = 380.0;

/// The names of the selection said at most; the others counted.
const NAMED: usize = 3;

/// The panel and its conversation.
#[derive(Debug, Default)]
pub struct Panel {
    pub id: Option<Id>,
    pub thread: sherlock_app::thread::Thread,
    /// Changes each time a conversation starts, so that it is followed from its start.
    pub generation: u64,
    pub field: String,
    /// What the next request is about: the selection when the panel opened, or when a quick
    /// action was chosen.
    pub about: Vec<PathBuf>,
    pub sending: bool,
    /// The service's word when a request did not leave.
    pub failed: Option<String>,
}

/// What happens in the panel.
#[derive(Debug, Clone)]
pub enum Msg {
    Toggle,
    Close,
    Input(String),
    /// A quick action: its request written in the field, for the selection of now.
    Quick(About),
    Submit,
    /// The conversation made and asked, or the service's word.
    Asked(Result<Id, String>),
    /// A follow-up asked in the conversation.
    FollowedUp(Result<(), String>),
    Event(serde_json::Value),
    /// The conversation's own messages: a link, a copy, a card opened.
    Link(String),
    Copy(String),
    Card(usize, usize),
    Fold(usize),
    Nothing,
}

/// The service's word for a failure of the client.
fn word(error: ClientError) -> String {
    match error {
        ClientError::Refused(word) => word,
        ClientError::Io(_) => "io".into(),
    }
}

/// The request with the files of `about` attached: the ones that are files, absolute.
fn attached(about: &[PathBuf]) -> Vec<String> {
    about
        .iter()
        .filter(|p| p.is_absolute() && p.is_file())
        .map(|p| p.display().to_string())
        .collect()
}

impl App {
    /// The panel's messages.
    pub(crate) fn sherlock(&mut self, msg: Msg) -> Task<Message> {
        match msg {
            Msg::Toggle => {
                if self.sherlock_panel.take().is_none() {
                    let panel = Panel {
                        about: self.sherlock_subject(),
                        ..Panel::default()
                    };
                    self.sherlock_panel = Some(panel);
                    return iced::widget::operation::focus(FIELD);
                }
            }
            Msg::Close => self.sherlock_panel = None,
            Msg::Input(field) => {
                if let Some(panel) = &mut self.sherlock_panel {
                    panel.field = field;
                }
            }
            Msg::Quick(about) => {
                let subject = self.sherlock_subject();
                let panel = self.sherlock_panel.get_or_insert_with(Panel::default);
                if !subject.is_empty() {
                    panel.about = subject;
                }
                if let Some(request) = about.request(&panel.about) {
                    panel.field = request;
                }
                return iced::widget::operation::focus(FIELD);
            }
            Msg::Submit => return self.sherlock_submit(),
            Msg::Asked(Ok(id)) => {
                if let Some(panel) = &mut self.sherlock_panel {
                    panel.id = Some(id);
                    panel.generation += 1;
                    panel.sending = false;
                }
            }
            Msg::Asked(Err(why)) | Msg::FollowedUp(Err(why)) => {
                if let Some(panel) = &mut self.sherlock_panel {
                    panel.sending = false;
                    panel.failed = Some(why);
                }
            }
            Msg::FollowedUp(Ok(())) => {
                if let Some(panel) = &mut self.sherlock_panel {
                    panel.sending = false;
                }
            }
            Msg::Event(event) => {
                if let Some(panel) = &mut self.sherlock_panel {
                    panel.thread.apply(&event, None);
                }
            }
            Msg::Link(url) => sherlock_app::outside::open_link(&url),
            Msg::Copy(words) => return iced::clipboard::write(words),
            Msg::Card(place, index) => {
                if let Some(panel) = &mut self.sherlock_panel
                    && !panel.thread.cards_open.remove(&(place, index))
                {
                    panel.thread.cards_open.insert((place, index));
                }
            }
            Msg::Fold(place) => {
                if let Some(panel) = &mut self.sherlock_panel
                    && !panel.thread.unfolded.remove(&place)
                {
                    panel.thread.unfolded.insert(place);
                }
            }
            Msg::Nothing => {}
        }
        Task::none()
    }

    /// What a request is about: the selection, else the folder open.
    fn sherlock_subject(&self) -> Vec<PathBuf> {
        let selected = self.selected_paths();
        match (&self.location, selected.is_empty()) {
            (crate::app::Location::Folder(dir), true) => vec![dir.clone()],
            _ => selected,
        }
    }

    /// The selection's items and their kinds, for the quick actions.
    fn selected_items(&self) -> Vec<(crate::listing::Kind, PathBuf)> {
        self.selection
            .iter()
            .filter_map(|i| self.entries.get(i))
            .map(|e| (e.kind, e.path.clone()))
            .collect()
    }

    /// Sends the field: a new conversation the first time, then in the same one; the files of
    /// the selection attached each time.
    fn sherlock_submit(&mut self) -> Task<Message> {
        let client = self.sherlock_client.clone();
        let Some(panel) = &mut self.sherlock_panel else {
            return Task::none();
        };
        let request = panel.field.trim().to_owned();
        if request.is_empty() || panel.sending || panel.thread.running {
            return Task::none();
        }
        let Some(client) = client else {
            panel.failed = Some("io".into());
            return Task::none();
        };
        panel.sending = true;
        panel.failed = None;
        panel.field.clear();
        let files = attached(&panel.about);
        match panel.id.clone() {
            Some(id) => Task::perform(
                async move {
                    sherlock_app::conversations::with_service(&client, |c| {
                        c.ask_with(&id, &request, &files)
                    })
                    .map_err(word)
                },
                |done| Message::Sherlock(Msg::FollowedUp(done)),
            ),
            None => Task::perform(
                async move {
                    sherlock_app::conversations::with_service(&client, |c| {
                        let made = c.create(sherlock_conversations::Source::App, None)?;
                        let id = Id::parse(&made.id)
                            .ok_or_else(|| ClientError::Refused("unknown".into()))?;
                        c.ask_with(&id, &request, &files)?;
                        Ok(id)
                    })
                    .map_err(word)
                },
                |done| Message::Sherlock(Msg::Asked(done)),
            ),
        }
    }

    /// The conversation of the panel, followed while it is open.
    pub(crate) fn sherlock_subscription(&self) -> iced::Subscription<Message> {
        match (&self.sherlock_client, &self.sherlock_panel) {
            (
                Some(client),
                Some(Panel {
                    id: Some(id),
                    generation,
                    ..
                }),
            ) => iced::Subscription::run_with(
                sherlock_app::conversations::Followed {
                    client: client.clone(),
                    id: id.clone(),
                    generation: *generation,
                },
                sherlock_app::conversations::follow,
            )
            .map(|event| Message::Sherlock(Msg::Event(event))),
            _ => iced::Subscription::none(),
        }
    }

    /// The panel: its head, what it is about and the quick actions that fit, the
    /// conversation, the field.
    pub(crate) fn sherlock_view(&self) -> Option<Element<'_, Message>> {
        let panel = self.sherlock_panel.as_ref()?;
        let p = color::palette();
        let head = row![
            text(t::SHERLOCK_TITLE.get())
                .font(typography::ui_semibold())
                .color(p.text_primary),
            space::horizontal(),
            ui::icon_button(
                Icon::Close,
                t::SHERLOCK_CLOSE.get(),
                Some(Message::Sherlock(Msg::Close))
            ),
        ]
        .align_y(Alignment::Center);
        let mut top = Column::new().spacing(metrics::GAP_TIGHT).push(head);
        top = top.push(ui::description(about_line(&panel.about)));
        // The quick actions that fit the selection of now, as « Demander à Sherlock » offers
        // them; each writes its request in the field.
        let items = self.selected_items();
        let offered = crate::ask::offered(items.iter().map(|(k, p)| (*k, p.as_path())));
        if !offered.is_empty() {
            let mut chips = iced::widget::Row::new().spacing(metrics::GAP_TIGHT);
            for about in offered {
                chips = chips.push(ui::chip(
                    crate::ask::label(about),
                    false,
                    Some(Message::Sherlock(Msg::Quick(about))),
                ));
            }
            top = top.push(chips.wrap());
        }
        let body: Element<'_, Message> = if panel.thread.parts.is_empty() && panel.id.is_none() {
            container(
                column![
                    ui::body(t::SHERLOCK_EMPTY.get()),
                    ui::description(t::SHERLOCK_LINE.get()),
                ]
                .spacing(metrics::GAP_TIGHT),
            )
            .height(Length::Fill)
            .into()
        } else {
            let thread = sherlock_app::view::thread(&panel.thread, sherlock_ui::animated::clock())
                .map(|message| {
                    Message::Sherlock(match message {
                        sherlock_app::app::Message::Link(url) => Msg::Link(url),
                        sherlock_app::app::Message::Copy(words) => Msg::Copy(words),
                        sherlock_app::app::Message::Card(place, index) => Msg::Card(place, index),
                        sherlock_app::app::Message::Fold(place) => Msg::Fold(place),
                        _ => Msg::Nothing,
                    })
                });
            sherlock_ui::scroll::scroll(thread)
                .anchor_bottom()
                .height(Length::Fill)
                .into()
        };
        let send = (!panel.field.trim().is_empty() && !panel.sending && !panel.thread.running)
            .then_some(Message::Sherlock(Msg::Submit));
        let field = ui::text_field(t::SHERLOCK_FIELD.get(), &panel.field, Some(input))
            .id(FIELD)
            .on_submit_maybe(send.clone());
        let mut composer = Column::new().spacing(metrics::GAP_TIGHT).push(
            row![
                field,
                ui::icon_button(Icon::ArrowRight, t::SHERLOCK_SEND.get(), send)
            ]
            .spacing(metrics::GAP_TIGHT)
            .align_y(Alignment::Center),
        );
        if let Some(why) = &panel.failed {
            composer = composer.push(
                text(sherlock_app::app::notice(why).get())
                    .size(typography::small_size())
                    .color(p.amber_text),
            );
        }
        composer = composer.push(
            text(t::SHERLOCK_CONSENT.get())
                .size(typography::small_size())
                .color(p.text_tertiary),
        );
        Some(
            container(column![top, body, composer].spacing(metrics::GAP_ICON))
                .width(WIDTH)
                .height(Length::Fill)
                .padding(metrics::FIELD_PADDING)
                .into(),
        )
    }
}

fn input(field: String) -> Message {
    Message::Sherlock(Msg::Input(field))
}

/// What the panel is about: « 3 éléments : a, b, c et 2 autres », or nothing selected.
pub fn about_line(about: &[PathBuf]) -> String {
    let names: Vec<String> = about
        .iter()
        .take(NAMED)
        .map(|p| {
            p.file_name()
                .map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into())
        })
        .collect();
    match about.len() {
        0 => t::SHERLOCK_NOTHING.get().to_owned(),
        count => t::sherlock_about(count, &names.join(", "), count.saturating_sub(NAMED)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_selection_is_said_by_its_first_names_the_others_counted() {
        sherlock_ui::i18n::set_thread_language(Some(sherlock_ui::i18n::Language::French));
        assert_eq!(about_line(&[]), t::SHERLOCK_NOTHING.get());
        let one = [PathBuf::from("/home/toi/rapport.pdf")];
        assert_eq!(about_line(&one), "1\u{a0}élément\u{a0}: rapport.pdf");
        let five: Vec<PathBuf> = ["a", "b", "c", "d", "e"]
            .iter()
            .map(|n| PathBuf::from(format!("/x/{n}")))
            .collect();
        assert_eq!(
            about_line(&five),
            "5\u{a0}éléments\u{a0}: a, b, c et 2\u{a0}autres"
        );
        sherlock_ui::i18n::set_thread_language(None);
    }
}
