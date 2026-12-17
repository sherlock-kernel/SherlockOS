//! Sherlock's application (ADR 0058, lot A-28d): its sizes, styles and texts. A window in the
//! manner of the conversation applications: the conversations on the left, the one open on the
//! right, the field at the bottom. No board draws it: it follows the rules of the identity, the
//! Sherlock board for the plan and the requests, and the window of Control Room. See
//! `docs/sherlock-app.md`.

use crate::i18n::Tr;

/// Default size of the window, and its smallest.
pub const WINDOW: (f32, f32) = (1100.0, 720.0);
pub const MIN_WINDOW: (f32, f32) = (560.0, 420.0);
/// Below this width the list of the conversations folds away, a button of the title bar
/// shows it over the conversation (lot A-36).
pub const FOLD_WIDTH: f32 = 860.0;
/// Width of the list of the conversations; it runs the window's whole height, its top row the
/// window's (lot SH-02).
pub const SIDEBAR_WIDTH: f32 = 260.0;
/// Widest the conversation grows: its lines stay readable on a wide window; the composer has
/// the same width (lot SH-02, `docs/design/sherlock-v2.md`).
pub const THREAD_MAX_WIDTH: f32 = 720.0;
/// The context panel on the right (lot SH-02): its width, and the narrowest the conversation
/// may get beside it; narrower, the panel lies over the conversation.
pub const PANEL_WIDTH: f32 = 300.0;
pub const MIN_COLUMN: f32 = 520.0;
/// The panel's padding, the gap between its sections, the size of its sections' names.
pub const PANEL_PADDING: f32 = 16.0;
pub const PANEL_GAP: f32 = 20.0;
/// Padding of the conversation, gap between its parts.
pub const THREAD_PADDING: f32 = 24.0;
pub const PART_GAP: f32 = 14.0;
/// Sherlock's words and the requests.
pub fn text_size() -> f32 {
    crate::typography::scaled(14.0)
}
/// A request's bubble: its padding and radius; it takes at most this share of the width.
pub const REQUEST_PADDING: f32 = 12.0;
pub const REQUEST_RADIUS: f32 = 14.0;
/// The field at the bottom: its padding around, its least height, its radius.
pub const COMPOSER_PADDING: f32 = 16.0;
pub const COMPOSER_HEIGHT: f32 = 48.0;
pub const COMPOSER_RADIUS: f32 = 16.0;
/// The field grows with its lines up to this height, then scrolls (lot A-34); two lines at
/// rest (lot SH-03).
pub const COMPOSER_MAX_HEIGHT: f32 = 240.0;
pub const COMPOSER_MIN_HEIGHT: f32 = 46.0;
/// The composer's row of controls (lot SH-03): its gap, the model's dropdown, the hint's size.
pub const COMPOSER_ROW_GAP: f32 = crate::metrics::GAP_TIGHT * 3.0;
pub const MODEL_WIDTH: f32 = 132.0;
pub fn hint_size() -> f32 {
    crate::typography::small_size() - 0.5
}
/// The column's room from which the keys' hint shows in the composer's row (lot SH-03).
pub const HINT_FROM: f32 = 700.0;
/// The welcome around the composer (lot SH-03): his head, the cards of the suggestions.
pub const WELCOME_MARK: f32 = 44.0;
pub const SUGGESTION_HEIGHT: f32 = 64.0;
pub const SUGGESTION_GAP: f32 = crate::metrics::GAP_ICON;
/// The round button of the field, « Envoyer » or « Arrêter » (lot A-50), and its glyph.
pub const SEND_SIZE: f32 = 34.0;
pub const SEND_GLYPH: f32 = 18.0;
/// The quiet buttons under an answer (« Copier », « Réessayer »): their text size, the
/// padding of each, the room above them (lot A-34).
pub fn action_size() -> f32 {
    crate::typography::scaled(12.5)
}
pub const ACTION_PADDING: f32 = 6.0;
pub const ACTION_GAP: f32 = 2.0;
/// The headings in Sherlock's words: never as large as the window's titles (lot A-34).
pub const HEADING_SIZES: [f32; 3] = [19.0, 17.0, 15.5];
/// A conversation in the list: its height with its second line (lot A-31c), the gap between
/// rows, the sidebar's padding, the room above a day of the list.
pub const ROW_HEIGHT: f32 = 44.0;
pub const ROW_GAP: f32 = 2.0;
pub const SIDEBAR_PADDING: f32 = 12.0;
pub const DAY_PADDING: f32 = 8.0;
/// The empty conversation: Sherlock's welcome, its title size; his head above it, and the
/// widest its suggestions run (lot A-38).
pub fn welcome_size() -> f32 {
    crate::typography::scaled(26.0)
}
pub const WELCOME_HEAD: f32 = 64.0;
pub const WELCOME_WIDTH: f32 = 560.0;
/// A failure in the conversation (lot A-38): its padding, its radius.
pub const FAILURE_PADDING: f32 = 12.0;
pub const FAILURE_RADIUS: f32 = 12.0;
/// Markdown (lot A-28d2): the gap between its blocks, the padding of a code block and of
/// inline code.
pub const MARKDOWN_SPACING: f32 = 10.0;
pub const CODE_PADDING: f32 = 12.0;
pub const INLINE_CODE_PADDING: f32 = 2.0;
/// The header of the conversation open, which is the window's title bar since lot SH-02: its
/// height, its padding on the sides, its title.
pub const HEADER_HEIGHT: f32 = 52.0;
pub const HEADER_PADDING: f32 = 12.0;
pub fn header_title_size() -> f32 {
    crate::typography::scaled(14.5)
}
/// Sherlock's head beside his thinking (lots A-31, A-34, SH-04), where the spinner was.
pub const MARK_SIZE: f32 = crate::metrics::SPINNER;
/// The dot under the words being written (lot SH-04): they are still coming.
pub const CARET_WIDTH: f32 = 8.0;
pub const CARET_HEIGHT: f32 = 8.0;
/// The excerpt under a conversation found.
pub fn excerpt_size() -> f32 {
    crate::typography::scaled(12.0)
}
/// A project's settings (lot A-28g): their width at most, and the instructions' height.
pub const SETTINGS_MAX_WIDTH: f32 = 640.0;
pub const INSTRUCTIONS_HEIGHT: f32 = 160.0;
/// The column of the times in the journal (lot A-28e), as in the launcher.
pub const JOURNAL_TIME: f32 = 52.0;
/// The dropdown that moves a conversation into a project.
pub const PLACE_WIDTH: f32 = 180.0;

/// The texts of the application (`sherlock-app.ftl`).
pub mod text {
    use super::Tr;

    pub const APP_NAME: Tr = Tr("sherlock-app-name");
    pub const NEW: Tr = Tr("sherlock-app-new");
    pub const CONVERSATIONS: Tr = Tr("sherlock-app-conversations");
    pub const NO_CONVERSATION: Tr = Tr("sherlock-app-no-conversation");
    pub const UNTITLED: Tr = Tr("sherlock-app-untitled");
    pub const WELCOME: Tr = Tr("sherlock-app-welcome");
    pub const WELCOME_LINE: Tr = Tr("sherlock-app-welcome-line");
    pub const FIELD: Tr = Tr("sherlock-app-field");
    pub const SEND: Tr = Tr("sherlock-app-send");
    pub const STOP: Tr = Tr("sherlock-app-stop");
    pub const STOPPED: Tr = Tr("sherlock-app-stopped");
    pub const INTERRUPTED: Tr = Tr("sherlock-app-interrupted");
    pub const THINKING: Tr = Tr("sherlock-app-thinking");
    pub const NO_SERVICE: Tr = Tr("sherlock-app-no-service");
    pub const BUSY: Tr = Tr("sherlock-app-busy");
    pub const FULL: Tr = Tr("sherlock-app-full");
    pub const NEWER: Tr = Tr("sherlock-app-newer");
    pub const MINIMIZE: Tr = Tr("sherlock-app-minimize");
    pub const MAXIMIZE: Tr = Tr("sherlock-app-maximize");
    pub const CLOSE: Tr = Tr("sherlock-app-close");
    /// Errors and empty states (lot A-38): the welcome's suggestions and keys, a failure's
    /// buttons, the notice's.
    /// The welcome's suggestions (lot SH-03, `welcome.rs`): each its words, its line, and
    /// what it writes in the field when they differ.
    pub const SUGGESTION_SPACE: Tr = Tr("sherlock-app-suggestion-space-title");
    pub const SUGGESTION_SPACE_LINE: Tr = Tr("sherlock-app-suggestion-space-line");
    pub const SUGGESTION_SPACE_REQUEST: Tr = Tr("sherlock-app-suggestion-space");
    pub fn suggestion_free(size: &str) -> String {
        crate::t!("sherlock-app-suggestion-free", size = size)
    }
    pub const SUGGESTION_WIFI: Tr = Tr("sherlock-app-suggestion-wifi");
    pub const SUGGESTION_WIFI_LINE: Tr = Tr("sherlock-app-suggestion-wifi-line");
    pub const SUGGESTION_SLOW: Tr = Tr("sherlock-app-suggestion-slow");
    pub const SUGGESTION_SLOW_LINE: Tr = Tr("sherlock-app-suggestion-slow-line");
    pub const SUGGESTION_INSTALL: Tr = Tr("sherlock-app-suggestion-install");
    pub const SUGGESTION_INSTALL_LINE: Tr = Tr("sherlock-app-suggestion-install-line");
    pub const SUGGESTION_INSTALL_REQUEST: Tr = Tr("sherlock-app-suggestion-install-request");
    pub const SUGGESTION_ERROR: Tr = Tr("sherlock-app-suggestion-error");
    pub const SUGGESTION_ERROR_LINE: Tr = Tr("sherlock-app-suggestion-error-line");
    pub const SUGGESTION_ERROR_REQUEST: Tr = Tr("sherlock-app-suggestion-crash");
    /// The composer's row (lot SH-03).
    pub const ATTACH: Tr = Tr("sherlock-app-attach");
    pub const ATTACH_TITLE: Tr = Tr("sherlock-app-attach-title");
    pub const HINT: Tr = Tr("sherlock-app-hint");
    pub const MODE_ACT: Tr = Tr("sherlock-app-mode-act");
    pub const MODE_EXPLAIN: Tr = Tr("sherlock-app-mode-explain");
    pub const EXPLAIN_LINE: Tr = Tr("sherlock-app-explain-line");
    pub const NO_CHOOSER: Tr = Tr("sherlock-app-no-chooser");
    pub const WELCOME_KEYS: Tr = Tr("sherlock-app-welcome-keys");
    pub const FIX_NETWORK: Tr = Tr("sherlock-app-fix-network");
    pub const FIX_LOGIN: Tr = Tr("sherlock-app-fix-login");
    pub const FIX_INSTALL: Tr = Tr("sherlock-app-fix-install");
    pub const DISMISS: Tr = Tr("sherlock-app-dismiss");
    /// The button of the title bar that shows the list on a narrow window (lot A-36).
    pub const SHOW_LIST: Tr = Tr("sherlock-app-show-list");
    /// The button of a code block (lot A-28d2).
    pub const COPY: Tr = Tr("sherlock-app-copy");
    /// A code block's « Insérer » (lot SH-04): the code put in the field, never run.
    pub const INSERT: Tr = Tr("sherlock-app-insert");
    pub const RUN: Tr = Tr("sherlock-app-run");
    /// Under an answer (lot A-34): its words copied, the request sent again; a code block
    /// without a language.
    pub const COPY_ANSWER: Tr = Tr("sherlock-app-copy-answer");
    pub const RETRY: Tr = Tr("sherlock-app-retry");
    pub const CODE: Tr = Tr("sherlock-app-code");
    /// The search of the list, renaming and deleting a conversation (lot A-28d3).
    pub const SEARCH: Tr = Tr("sherlock-app-search");
    pub const NOTHING_FOUND: Tr = Tr("sherlock-app-nothing-found");
    pub const RENAME: Tr = Tr("sherlock-app-rename");
    pub const RENAME_FIELD: Tr = Tr("sherlock-app-rename-field");
    pub const RENAME_DONE: Tr = Tr("sherlock-app-rename-done");
    pub const DELETE: Tr = Tr("sherlock-app-delete");
    /// Pinned conversations, first in the list (lot A-37).
    pub const PIN: Tr = Tr("sherlock-app-pin");
    pub const UNPIN: Tr = Tr("sherlock-app-unpin");
    pub const PINNED: Tr = Tr("sherlock-app-pinned");
    pub const DELETE_CONFIRM: Tr = Tr("sherlock-app-delete-confirm");
    pub const DELETE_LINE: Tr = Tr("sherlock-app-delete-line");
    /// The files attached above the field (lot A-28f), and the button that takes one off.
    pub const ATTACHED: Tr = Tr("sherlock-app-attached");
    pub const REMOVE: Tr = Tr("sherlock-app-remove");
    /// Projects (lot A-28g): the list's section, a project's settings, a conversation moved,
    /// and the mark of a conversation started in the launcher.
    pub const PROJECTS: Tr = Tr("sherlock-app-projects");
    pub const NEW_PROJECT: Tr = Tr("sherlock-app-new-project");
    pub const ALL_CONVERSATIONS: Tr = Tr("sherlock-app-all-conversations");
    pub const PROJECT_LINE: Tr = Tr("sherlock-app-project-line");
    pub const PROJECT_SETTINGS: Tr = Tr("sherlock-app-project-settings");
    pub const PROJECT_NAME: Tr = Tr("sherlock-app-project-name");
    pub const PROJECT_FOLDER_LABEL: Tr = Tr("sherlock-app-project-folder-label");
    pub const PROJECT_FOLDER: Tr = Tr("sherlock-app-project-folder");
    pub const PROJECT_FOLDER_LINE: Tr = Tr("sherlock-app-project-folder-line");
    pub const PROJECT_INSTRUCTIONS: Tr = Tr("sherlock-app-project-instructions");
    pub const PROJECT_INSTRUCTIONS_LINE: Tr = Tr("sherlock-app-project-instructions-line");
    pub const PROJECT_MEMORY: Tr = Tr("sherlock-app-project-memory");
    pub const PROJECT_MEMORY_EMPTY: Tr = Tr("sherlock-app-project-memory-empty");
    pub const FORGET: Tr = Tr("sherlock-app-forget");
    pub const PROJECT_SAVE: Tr = Tr("sherlock-app-project-save");
    pub const PROJECT_CANCEL: Tr = Tr("sherlock-app-project-cancel");
    pub const PROJECT_DELETE: Tr = Tr("sherlock-app-project-delete");
    pub const PROJECT_DELETE_LINE: Tr = Tr("sherlock-app-project-delete-line");
    pub const PROJECT_DELETE_ALL: Tr = Tr("sherlock-app-project-delete-all");
    pub const PROJECT_DELETE_KEEP: Tr = Tr("sherlock-app-project-delete-keep");
    pub const PROJECT_INVALID: Tr = Tr("sherlock-app-project-invalid");
    pub const NO_PROJECT: Tr = Tr("sherlock-app-no-project");
    pub const FROM_LAUNCHER: Tr = Tr("sherlock-app-from-launcher");
    /// An ended stream of steps, folded into one line (lot A-51): how many it holds, and the
    /// tooltip of the line.
    pub fn steps_count(count: usize) -> String {
        crate::t!("sherlock-app-plan-count", count = count)
    }
    pub const UNFOLD: Tr = Tr("sherlock-app-unfold");
    /// Sherlock's settings in the application (lot A-53): the model of Claude Code, and the
    /// way to the rest in Control Room.
    pub const SETTINGS: Tr = Tr("sherlock-app-settings");
    pub const SETTINGS_TITLE: Tr = Tr("sherlock-app-settings-title");
    pub const MODEL: Tr = Tr("sherlock-app-model");
    pub const MODEL_LINE: Tr = Tr("sherlock-app-model-line");
    pub const MODELS: [(Tr, Tr); 4] = [
        (
            Tr("sherlock-app-model-default"),
            Tr("sherlock-app-model-default-line"),
        ),
        (
            Tr("sherlock-app-model-opus"),
            Tr("sherlock-app-model-opus-line"),
        ),
        (
            Tr("sherlock-app-model-sonnet"),
            Tr("sherlock-app-model-sonnet-line"),
        ),
        (
            Tr("sherlock-app-model-haiku"),
            Tr("sherlock-app-model-haiku-line"),
        ),
    ];
    pub const MORE_SETTINGS: Tr = Tr("sherlock-app-more-settings");
    pub const MORE_SETTINGS_LINE: Tr = Tr("sherlock-app-more-settings-line");
    pub const PROJECTS_LINE: Tr = Tr("sherlock-app-projects-line");
    pub const NO_FOLDER: Tr = Tr("sherlock-app-no-folder");
    /// A project's card (lot SH-08b): « 3 conversations · Hier », or none yet.
    pub fn project_card_line(count: usize, when: Option<&str>) -> String {
        match when {
            Some(when) => crate::t!("sherlock-app-project-card-line", count = count, when = when),
            None => crate::t!("sherlock-app-project-card-empty"),
        }
    }
    pub const SETUP_TITLE: Tr = Tr("sherlock-app-setup-title");
    pub const SETUP_LINE: Tr = Tr("sherlock-app-setup-line");
    /// The three steps before the first request (lot SH-08c), each a title and a line.
    pub const SETUP_STEPS: [(Tr, Tr); 3] = [
        (
            Tr("sherlock-app-setup-installed"),
            Tr("sherlock-app-setup-installed-line"),
        ),
        (
            Tr("sherlock-app-setup-logged-in"),
            Tr("sherlock-app-setup-logged-in-line"),
        ),
        (
            Tr("sherlock-app-setup-ready"),
            Tr("sherlock-app-setup-ready-line"),
        ),
    ];
    pub const SETUP_INSTALL: Tr = Tr("sherlock-app-setup-install");
    pub const SETUP_LOGIN: Tr = Tr("sherlock-app-setup-login");
    pub const SETUP_CHECK: Tr = Tr("sherlock-app-setup-check");
    pub const SERVERS: Tr = Tr("sherlock-app-servers");
    pub const SERVERS_LINE: Tr = Tr("sherlock-app-servers-line");
    pub const NO_SERVERS: Tr = Tr("sherlock-app-no-servers");
    pub const SERVER_ON: Tr = Tr("sherlock-app-server-on");
    pub const SERVER_OFF: Tr = Tr("sherlock-app-server-off");
    pub const SERVER_ADDRESS: Tr = Tr("sherlock-app-server-address");
    pub const PERMISSIONS: Tr = Tr("sherlock-app-permissions");
    pub const PERMISSIONS_READ: Tr = Tr("sherlock-app-permissions-read");
    pub const PERMISSIONS_ACT: Tr = Tr("sherlock-app-permissions-act");
    pub const PERMISSIONS_ALWAYS: Tr = Tr("sherlock-app-permissions-always");
    pub const ABOUT: Tr = Tr("sherlock-app-about");

    /// « Sherlock 0.4.0 … »: the version and what answers (lot SH-08a).
    pub fn about(version: &str) -> String {
        crate::t!("sherlock-app-about-line", version = version)
    }
    pub const NO_SETTINGS: Tr = Tr("sherlock-app-no-settings");
    pub const FOLD: Tr = Tr("sherlock-app-fold");
    /// The layout of lot SH-02: the list folded or shown, the context panel and its sections.
    pub const HIDE_LIST: Tr = Tr("sherlock-app-hide-list");
    pub const PANEL: Tr = Tr("sherlock-app-panel");
    pub const SHOW_PANEL: Tr = Tr("sherlock-app-show-panel");
    pub const HIDE_PANEL: Tr = Tr("sherlock-app-hide-panel");
    pub const PANEL_PROJECT: Tr = Tr("sherlock-app-panel-project");
    pub const PANEL_PLAN: Tr = Tr("sherlock-app-panel-plan");
    pub const PANEL_NO_PLAN: Tr = Tr("sherlock-app-panel-no-plan");
    pub const PANEL_FILES: Tr = Tr("sherlock-app-panel-files");
    pub const PANEL_NO_FILES: Tr = Tr("sherlock-app-panel-no-files");
    /// How far the plan is: « 2 sur 4 ».
    pub fn plan_progress(done: usize, count: usize) -> String {
        crate::t!("sherlock-app-plan-progress", done = done, count = count)
    }
    /// The days of the list (lot A-31c).
    pub const TODAY: Tr = Tr("sherlock-app-today");
    pub const YESTERDAY: Tr = Tr("sherlock-app-yesterday");
    pub const THIS_WEEK: Tr = Tr("sherlock-app-this-week");
    pub const OLDER: Tr = Tr("sherlock-app-older");
}

/// When a conversation was last spoken in, as the list groups them (lot A-31c).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Day {
    Today,
    Yesterday,
    ThisWeek,
    Older,
}

impl Day {
    /// The day of `day` (days since 1970, local) seen from `today`.
    pub fn of(today: i64, day: i64) -> Self {
        match today - day {
            ..=0 => Self::Today,
            1 => Self::Yesterday,
            2..=6 => Self::ThisWeek,
            _ => Self::Older,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Today => text::TODAY.get(),
            Self::Yesterday => text::YESTERDAY.get(),
            Self::ThisWeek => text::THIS_WEEK.get(),
            Self::Older => text::OLDER.get(),
        }
    }
}

#[cfg(feature = "iced")]
pub use styles::*;

#[cfg(feature = "iced")]
mod styles {
    use iced::widget::container;
    use iced::{Background, Theme, border};

    use crate::{metrics, theme};

    /// A request of the user: the soft accent, as in the launcher's panel, without an edge
    /// (lot A-50).
    pub fn request(theme: &Theme) -> container::Style {
        let p = theme::palette(theme);
        container::Style {
            background: Some(Background::Color(p.accent_soft.into())),
            border: border::rounded(super::REQUEST_RADIUS),
            text_color: Some(p.text_primary.into()),
            ..container::Style::default()
        }
    }

    /// The field at the bottom: a card, its border.
    pub fn composer(theme: &Theme) -> container::Style {
        let p = theme::palette(theme);
        container::Style {
            background: Some(Background::Color(p.card.into())),
            border: border::width(metrics::BORDER_WIDTH)
                .color(p.card_border)
                .rounded(super::COMPOSER_RADIUS),
            ..container::Style::default()
        }
    }

    /// A conversation of the list (lot A-31c): its title, semibold when open, and a quiet
    /// second line (when, where it came from, or the line a search found); the navigation's
    /// veil, which fades in on hover and deepens while pressed, the green of the entry open.
    pub fn conversation_row<'a, M: Clone + 'a>(
        title: String,
        line: Option<String>,
        active: bool,
        on_press: Option<M>,
    ) -> crate::component::Control<'a, M> {
        conversation_row_found(
            vec![(title, false)],
            line.map(|l| vec![(l, false)]),
            active,
            on_press,
        )
    }

    /// Words in pieces as one line without wrapping, cut at the row's edge: the pieces a
    /// search found in the accent, semibold (lot A-52).
    fn found_line<'a, M: 'a>(
        pieces: Vec<(String, bool)>,
        size: f32,
        font: iced::Font,
        rest: crate::color::Color,
    ) -> iced::Element<'a, M> {
        let p = crate::color::palette();
        let spans: Vec<iced::widget::text::Span<'a, ()>> = pieces
            .into_iter()
            .map(|(words, found)| match found {
                true => iced::widget::span(words)
                    .color(p.accent_text)
                    .font(crate::typography::ui_semibold()),
                false => iced::widget::span(words).color(rest).font(font),
            })
            .collect();
        iced::widget::container(
            iced::widget::rich_text(spans)
                .size(size)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .width(iced::Length::Fill)
        .clip(true)
        .into()
    }

    /// `conversation_row` whose second line is in pieces, each said with whether a search
    /// found it there: those in the accent, semibold (lot A-52).
    pub fn conversation_row_found<'a, M: Clone + 'a>(
        title: Vec<(String, bool)>,
        line: Option<Vec<(String, bool)>>,
        active: bool,
        on_press: Option<M>,
    ) -> crate::component::Control<'a, M> {
        use iced::Length;
        use iced::widget::column;
        let p = crate::color::palette();
        let font = match active {
            true => crate::typography::ui_semibold(),
            false => crate::typography::ui(),
        };
        let title: iced::Element<'a, M> = match title.iter().any(|(_, found)| *found) {
            true => found_line(title, crate::typography::ui_size(), font, p.text_primary),
            false => {
                crate::ellipsis::ellipsis(title.into_iter().map(|(w, _)| w).collect::<String>())
                    .font(font)
                    .color(p.text_primary)
                    .width(Length::Fill)
                    .into()
            }
        };
        let mut lines = column![title].spacing(1).width(Length::Fill);
        match line {
            Some(pieces) if pieces.iter().any(|(_, found)| *found) => {
                lines = lines.push(found_line(
                    pieces,
                    super::excerpt_size(),
                    crate::typography::ui(),
                    p.text_tertiary,
                ));
            }
            Some(pieces) => {
                let line: String = pieces.into_iter().map(|(words, _)| words).collect();
                lines = lines.push(
                    crate::ellipsis::ellipsis(line)
                        .size(super::excerpt_size())
                        .color(p.text_tertiary)
                        .width(Length::Fill),
                );
            }
            None => {}
        }
        let content = iced::widget::container(lines)
            .height(Length::Fill)
            .align_y(iced::Alignment::Center);
        let mut control = crate::component::Control::new(
            content,
            theme::nav_item(active),
            on_press,
            metrics::NAV_ITEM_RADIUS,
        );
        control.button = control
            .button
            .width(Length::Fill)
            .height(super::ROW_HEIGHT)
            .padding([0.0, metrics::NAV_ITEM_PADDING]);
        control
    }

    /// The round button of the field (lot A-50): the accent while it sends, the toolbar's veil
    /// while there is nothing to send. `glyph` is `ArrowUp` (« Envoyer ») or `Stop`
    /// (« Arrêter »), `label` its tooltip.
    pub fn send_button<'a, M: Clone + 'a>(
        glyph: crate::icon::Icon,
        label: &'a str,
        on_press: Option<M>,
    ) -> crate::component::Control<'a, M> {
        let p = crate::color::palette();
        let tint = match on_press {
            Some(_) => p.text_on_accent,
            None => p.text_tertiary,
        };
        let content =
            iced::widget::container(crate::component::icon(glyph, super::SEND_GLYPH, tint))
                .center(iced::Length::Fill);
        let mut control =
            crate::component::Control::new(content, send, on_press, super::SEND_SIZE / 2.0);
        control.button = control
            .button
            .width(super::SEND_SIZE)
            .height(super::SEND_SIZE)
            .padding(0);
        control.label = Some(label);
        control
    }

    fn send(theme: &Theme, status: iced::widget::button::Status) -> iced::widget::button::Style {
        use iced::widget::button::{Status, Style};
        let p = theme::palette(theme);
        let fill = match status {
            Status::Active => p.accent,
            Status::Hovered => p.accent_hover,
            Status::Pressed => p.accent_pressed,
            Status::Disabled => p.pressed,
        };
        Style {
            background: Some(Background::Color(fill.into())),
            text_color: p.text_on_accent.into(),
            border: border::rounded(super::SEND_SIZE / 2.0),
            ..Style::default()
        }
    }

    /// The hairline under the header (lot A-31).
    pub fn divider(theme: &Theme) -> container::Style {
        let p = theme::palette(theme);
        container::Style {
            background: Some(Background::Color(p.divider.into())),
            ..container::Style::default()
        }
    }

    /// A project's instructions: written as in a text field.
    pub fn editor(
        theme: &Theme,
        status: iced::widget::text_editor::Status,
    ) -> iced::widget::text_editor::Style {
        use iced::widget::{text_editor, text_input};
        let status = match status {
            text_editor::Status::Active => text_input::Status::Active,
            text_editor::Status::Hovered => text_input::Status::Hovered,
            text_editor::Status::Focused { is_hovered } => {
                text_input::Status::Focused { is_hovered }
            }
            text_editor::Status::Disabled => text_input::Status::Disabled,
        };
        let field = theme::text_field(theme, status);
        text_editor::Style {
            background: field.background,
            border: field.border,
            placeholder: field.placeholder,
            value: field.value,
            selection: field.selection,
        }
    }

    /// The field of the composer (lot A-34): no box of its own inside the composer's card,
    /// the text field's colours for its words, its placeholder and its selection.
    pub fn composer_editor(
        theme: &Theme,
        status: iced::widget::text_editor::Status,
    ) -> iced::widget::text_editor::Style {
        let field = editor(theme, status);
        iced::widget::text_editor::Style {
            background: Background::Color(iced::Color::TRANSPARENT),
            border: iced::Border::default(),
            ..field
        }
    }

    /// A failure in the conversation (lot A-38): a soft amber card, as a warning.
    pub fn failure(theme: &Theme) -> container::Style {
        let p = theme::palette(theme);
        container::Style {
            background: Some(Background::Color(p.card.mix(p.amber, 0.10).into())),
            border: border::width(metrics::BORDER_WIDTH)
                .color(p.amber)
                .rounded(super::FAILURE_RADIUS),
            text_color: Some(p.text_primary.into()),
            ..container::Style::default()
        }
    }

    /// The dot under the words being written (lot SH-04), in the accent.
    pub fn caret(theme: &Theme) -> container::Style {
        let p = theme::palette(theme);
        container::Style {
            background: Some(Background::Color(p.accent.into())),
            border: border::rounded(super::CARET_HEIGHT / 2.0),
            ..container::Style::default()
        }
    }

    /// The model's dropdown in the composer's row (lot SH-03): the kit's dropdown without its
    /// button's fill nor edge at rest, as the toolbar's buttons.
    pub fn quiet_dropdown(
        theme: &Theme,
        status: iced::widget::pick_list::Status,
    ) -> iced::widget::pick_list::Style {
        let mut style = crate::theme::dropdown(theme, status);
        if matches!(status, iced::widget::pick_list::Status::Active) {
            style.background = Background::Color(iced::Color::TRANSPARENT);
        }
        style.border = border::rounded(metrics::BUTTON_RADIUS);
        style
    }

    /// A suggestion of the welcome (lot SH-03): a quiet card, its edge deepened under the
    /// pointer.
    pub fn suggestion(
        theme: &Theme,
        status: iced::widget::button::Status,
    ) -> iced::widget::button::Style {
        use iced::widget::button::{Status, Style};
        let p = theme::palette(theme);
        let (fill, edge) = match status {
            Status::Hovered => (p.card.mix(p.text_primary, 0.04), p.text_tertiary),
            Status::Pressed => (p.card.mix(p.text_primary, 0.08), p.text_tertiary),
            _ => (p.card, p.card_border),
        };
        Style {
            background: Some(Background::Color(fill.into())),
            text_color: p.text_primary.into(),
            border: border::width(metrics::BORDER_WIDTH)
                .color(edge)
                .rounded(super::FAILURE_RADIUS),
            ..Style::default()
        }
    }

    /// A step of the plan no call took yet, in the context panel (lot SH-02): a quiet ring,
    /// as in the stream of steps.
    pub fn plan_ring(theme: &Theme) -> container::Style {
        let p = theme::palette(theme);
        container::Style {
            border: border::width(metrics::BORDER_WIDTH * 1.5)
                .color(p.text_tertiary)
                .rounded(crate::sherlock::steps::RING / 2.0),
            ..container::Style::default()
        }
    }

    pub fn thread(theme: &Theme) -> container::Style {
        let p = theme::palette(theme);
        container::Style {
            background: Some(Background::Color(p.window.into())),
            ..container::Style::default()
        }
    }
}
