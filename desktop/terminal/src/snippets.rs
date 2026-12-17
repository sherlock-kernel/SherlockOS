//! Snippets (lot T-20), as Termius's: commands kept with a name and tags, shared with Evidence
//! through `remote_hosts`'s file. « Extraits », a page of « Serveurs », lists them and opens
//! their form; Ctrl + Shift + I (« Insérer un extrait » in the palette) offers them, those last
//! used on the tab's host first. The one chosen waits on the command line: the user runs it.

use iced::widget::{Column, Row, column, container, row, space};
use iced::{Alignment, Element, Length, Task};
use remote_hosts::Snippet;
use sherlock_ui::component as ui;
use sherlock_ui::icon::Icon;
use sherlock_ui::{color, metrics, theme, typography};

use crate::app::{App, Message};
use crate::hosts_view::{WIDTH, field, labelled, overlay};
use crate::pane::Inside;
use crate::servers::HomeMsg;

pub mod text {
    use sherlock_ui::i18n::Tr;

    pub const TITLE: Tr = Tr("terminal-snippets");
    pub const LINE: Tr = Tr("terminal-snippets-line");
    pub const NONE: Tr = Tr("terminal-snippets-none");
    pub const NEW: Tr = Tr("terminal-snippets-new");
    pub const ACTION: Tr = Tr("terminal-snippets-action");
    pub const FIELD: Tr = Tr("terminal-snippets-field");
    pub const TITLE_NEW: Tr = Tr("terminal-snippet-new");
    pub const TITLE_EDIT: Tr = Tr("terminal-snippet-edit");
    pub const NAME: Tr = Tr("terminal-snippet-name");
    pub const NAME_HINT: Tr = Tr("terminal-snippet-name-hint");
    pub const COMMAND: Tr = Tr("terminal-snippet-command");
    pub const COMMAND_HINT: Tr = Tr("terminal-snippet-command-hint");
    pub const COMMAND_LINE: Tr = Tr("terminal-snippet-command-line");
    pub const TAGS_HINT: Tr = Tr("terminal-snippet-tags-hint");
    pub const INVALID: Tr = Tr("terminal-snippet-invalid");
    pub const LINES: Tr = Tr("terminal-snippet-lines");
    pub const NO_TAB: Tr = Tr("terminal-snippet-no-tab");
}

/// Hosts remembered by a snippet, the latest first.
const MAX_HOSTS: usize = 8;
/// The id of the form's first field, for the focus.
pub const SNIPPET_FIRST: &str = "snippet-name";

/// What the page and the form ask.
#[derive(Debug, Clone)]
pub enum SnippetMsg {
    /// The form, for a snippet (its place) or a new one.
    Edit(Option<usize>),
    Name(String),
    Command(String),
    Tags(String),
    Save,
    Delete,
    Close,
}

/// The form of a snippet.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SnippetEditor {
    pub original: Option<usize>,
    pub name: String,
    pub command: String,
    pub tags: String,
    /// Kept from the snippet as it was.
    pub hosts: Vec<String>,
    pub error: Option<String>,
}

impl SnippetEditor {
    pub fn of(index: usize, snippet: &Snippet) -> Self {
        Self {
            original: Some(index),
            name: snippet.name.clone(),
            command: snippet.command.clone(),
            tags: snippet.tags.join(", "),
            hosts: snippet.hosts.clone(),
            error: None,
        }
    }

    pub fn snippet(&self) -> Option<Snippet> {
        let snippet = Snippet {
            name: self.name.trim().to_owned(),
            command: self.command.trim().to_owned(),
            tags: self
                .tags
                .split(',')
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(str::to_owned)
                .collect(),
            hosts: self.hosts.clone(),
        };
        snippet.check().then_some(snippet)
    }
}

/// The snippets offered for a tab connected to `alias` (none: of this machine), matching
/// `query`: those used on that host first, then by name. Their places in the store.
pub fn offered(snippets: &[Snippet], alias: Option<&str>, query: &str) -> Vec<usize> {
    let mut out: Vec<usize> = (0..snippets.len())
        .filter(|&i| snippets[i].matches(query))
        .collect();
    out.sort_by_key(|&i| {
        let used = alias.is_some_and(|a| snippets[i].hosts.iter().any(|h| h == a));
        (!used, snippets[i].name.to_lowercase())
    });
    out
}

/// Notes that the snippet was used on `alias`, latest first.
pub fn used_on(snippet: &mut Snippet, alias: &str) {
    snippet.hosts.retain(|h| h != alias);
    snippet.hosts.insert(0, alias.to_owned());
    snippet.hosts.truncate(MAX_HOSTS);
}

impl App {
    /// The host the focused tab is connected to.
    pub fn focused_alias(&self) -> Option<String> {
        match &self.focused()?.inside {
            Some(Inside::Remote(remote)) => Some(remote.alias.clone()),
            _ => None,
        }
    }

    /// Writes the snippet at `index` on the focused tab's command line, not run.
    pub fn insert_snippet(&mut self, index: usize) -> Task<Message> {
        let Some(snippet) = self.hosts.store.snippets.get(index).cloned() else {
            return Task::none();
        };
        let Some(pane) = self.focused() else {
            self.notice = Some(text::NO_TAB.get().to_owned());
            return Task::none();
        };
        let bracketed = pane
            .mode()
            .contains(alacritty_terminal::term::TermMode::BRACKETED_PASTE);
        // Lines without the shell's paste mode would each run: refused.
        if snippet.command.contains('\n') && !bracketed {
            self.notice = Some(text::LINES.get().to_owned());
            return Task::none();
        }
        pane.write(b"\x05\x15".to_vec());
        pane.paste(&snippet.command);
        if let Some(alias) = self.focused_alias()
            && let Some(kept) = self.hosts.store.snippets.get_mut(index)
        {
            used_on(kept, &alias);
            self.hosts.save_quietly();
        }
        Task::none()
    }

    pub fn snippets_update(&mut self, message: SnippetMsg) -> Task<Message> {
        if let SnippetMsg::Edit(index) = message {
            let editor = match index.and_then(|i| self.hosts.store.snippets.get(i).map(|s| (i, s)))
            {
                Some((i, snippet)) => SnippetEditor::of(i, snippet),
                None => SnippetEditor::default(),
            };
            self.home.snippet = Some(editor);
            return iced::widget::operation::focus(SNIPPET_FIRST);
        }
        let Some(editor) = &mut self.home.snippet else {
            return Task::none();
        };
        match message {
            SnippetMsg::Edit(_) => {}
            SnippetMsg::Name(name) => editor.name = name,
            SnippetMsg::Command(command) => editor.command = command,
            SnippetMsg::Tags(tags) => editor.tags = tags,
            SnippetMsg::Close => self.home.snippet = None,
            SnippetMsg::Save => {
                let saved = editor.snippet().filter(|snippet| {
                    self.hosts
                        .store
                        .upsert_snippet(snippet.clone(), editor.original)
                });
                if saved.is_none() {
                    editor.error = Some(text::INVALID.get().to_owned());
                    return Task::none();
                }
                self.home.snippet = None;
                if !self.hosts.save() {
                    self.notice = Some(crate::hosts::text::NOT_SAVED.get().to_owned());
                }
            }
            SnippetMsg::Delete => {
                if let Some(index) = editor.original
                    && index < self.hosts.store.snippets.len()
                {
                    self.hosts.store.snippets.remove(index);
                    if !self.hosts.save() {
                        self.notice = Some(crate::hosts::text::NOT_SAVED.get().to_owned());
                    }
                }
                self.home.snippet = None;
            }
        }
        Task::none()
    }

    /// « Extraits »: every snippet, its name, command and tags; a click opens its form.
    pub(crate) fn snippets_page(&self) -> Element<'_, Message> {
        let header = row![
            column![
                ui::title(text::TITLE.get()),
                ui::description(text::LINE.get())
            ]
            .spacing(metrics::GAP_TIGHT)
            .width(Length::Fill),
            ui::primary_button(text::NEW.get(), Some(send(SnippetMsg::Edit(None)))),
        ]
        .spacing(metrics::GAP_ROW)
        .align_y(Alignment::Center);
        let snippets = &self.hosts.store.snippets;
        if snippets.is_empty() {
            return self.page(header, ui::description(text::NONE.get()).into());
        }
        let p = color::palette();
        let mut list = Column::new().spacing(metrics::GAP_ICON);
        for index in offered(snippets, None, "") {
            let snippet = &snippets[index];
            let mut tags = Row::new().spacing(metrics::GAP_TIGHT);
            for tag in snippet.tags.iter().take(4) {
                tags = tags.push(ui::badge(tag, theme::Tone::Neutral, false));
            }
            let names = column![
                row![
                    ui::ellipsis(snippet.name.clone()).font(typography::ui_semibold()),
                    tags
                ]
                .spacing(metrics::GAP_ICON)
                .align_y(Alignment::Center),
                ui::ellipsis(
                    snippet
                        .command
                        .lines()
                        .next()
                        .unwrap_or_default()
                        .to_owned()
                )
                .font(typography::code())
                .size(typography::code_small_size())
                .color(p.text_secondary),
            ]
            .spacing(2.0)
            .width(Length::Fill);
            let line = row![
                ui::icon(Icon::Copy, metrics::ICON_SIZE, p.text_secondary),
                names,
                ui::icon_button(
                    Icon::Compose,
                    crate::servers::text::EDIT.get(),
                    Some(send(SnippetMsg::Edit(Some(index)))),
                ),
            ]
            .spacing(metrics::GAP_ICON)
            .align_y(Alignment::Center);
            list = list.push(ui::card(line).width(Length::Fill));
        }
        self.page(header, list.into())
    }

    pub fn snippet_editor<'a>(&'a self, editor: &'a SnippetEditor) -> Element<'a, Message> {
        let title = match editor.original {
            Some(_) => text::TITLE_EDIT.get(),
            None => text::TITLE_NEW.get(),
        };
        let form = column![
            labelled(
                text::NAME.get(),
                field(text::NAME_HINT.get(), &editor.name, |v| send(
                    SnippetMsg::Name(v)
                ))
                .id(SNIPPET_FIRST),
            ),
            labelled(
                text::COMMAND.get(),
                field(text::COMMAND_HINT.get(), &editor.command, |v| send(
                    SnippetMsg::Command(v)
                ))
                .font(typography::code()),
            ),
            ui::description(text::COMMAND_LINE.get()),
            labelled(
                crate::hosts::text::TAGS.get(),
                field(text::TAGS_HINT.get(), &editor.tags, |v| send(
                    SnippetMsg::Tags(v)
                )),
            ),
        ]
        .spacing(metrics::GAP_ICON * 1.5);
        let mut panel = column![ui::section_label(title), form].spacing(metrics::GAP_ICON * 1.5);
        if let Some(error) = &editor.error {
            panel = panel.push(ui::warning(error.clone()));
        }
        let mut buttons = row![].spacing(metrics::GAP_ICON).align_y(Alignment::Center);
        if editor.original.is_some() {
            buttons = buttons.push(ui::danger_button(
                crate::hosts::text::DELETE.get(),
                Some(send(SnippetMsg::Delete)),
            ));
        }
        let save = (!editor.name.trim().is_empty() && !editor.command.trim().is_empty())
            .then(|| send(SnippetMsg::Save));
        buttons = buttons
            .push(space::horizontal())
            .push(ui::secondary_button(
                crate::hosts::text::CANCEL.get(),
                Some(send(SnippetMsg::Close)),
            ))
            .push(ui::primary_button(crate::hosts::text::SAVE.get(), save));
        panel = panel.push(buttons);
        overlay(self, ui::floating_panel(container(panel), WIDTH))
    }
}

fn send(message: SnippetMsg) -> Message {
    Message::Home(HomeMsg::Snippet(message))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snippet(name: &str, hosts: &[&str]) -> Snippet {
        Snippet {
            name: name.into(),
            command: format!("echo {name}"),
            tags: vec!["outils".into()],
            hosts: hosts.iter().map(|h| (*h).to_owned()).collect(),
        }
    }

    #[test]
    fn those_used_on_the_tab_s_host_come_first_and_the_search_filters() {
        let snippets = vec![
            snippet("Journaux", &[]),
            snippet("Disque", &["vps"]),
            snippet("Btop", &["nas"]),
        ];
        assert_eq!(offered(&snippets, Some("vps"), ""), [1, 2, 0]);
        assert_eq!(offered(&snippets, None, ""), [2, 1, 0]);
        assert_eq!(offered(&snippets, None, "jour"), [0]);
        let mut used = snippets[0].clone();
        for alias in ["a", "b", "c", "d", "e", "f", "g", "h", "a", "i"] {
            used_on(&mut used, alias);
        }
        assert_eq!(used.hosts.first().map(String::as_str), Some("i"));
        assert_eq!(used.hosts.len(), MAX_HOSTS);
        let editor = SnippetEditor::of(0, &used);
        assert_eq!(editor.snippet(), Some(used));
        assert_eq!(SnippetEditor::default().snippet(), None);
    }
}
