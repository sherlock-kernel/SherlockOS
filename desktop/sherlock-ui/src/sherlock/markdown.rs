//! Sherlock's words as Markdown (lots A-28d2 and A-31c), with iced's own parser and widgets:
//! paragraphs, emphasis, lists, tables, links, inline code and code blocks; his application and
//! the launcher's panel share it. A link opens on a click only, and only of the web or mail; a
//! code block has its « Copier » where the program can copy, and « Insérer » where it can put the
//! code in a field (lot SH-04). Compact, the launcher's: smaller text, tighter blocks. Colours
//! from our own small highlighter (`super::highlight`), not iced's, which would pull syntect.

use std::marker::PhantomData;

use iced::widget::markdown::{self, Item, Settings, Style, Text};
use iced::widget::{button, column, container, rich_text, row, scrollable, space, text};
use iced::{Element, Length, Padding, border};

use crate::sherlock_app::{self as look, text as t};
use crate::{color, theme, typography};

/// The launcher's words, compact: their size and the gap between their blocks.
pub fn compact_size() -> f32 {
    crate::typography::scaled(14.0)
}
pub const COMPACT_SPACING: f32 = 6.0;

/// What a program does with Sherlock's words: open a link, copy a code block (`None` when it
/// cannot, and the block has no « Copier »), put it in its field (« Insérer », lot SH-04: in the
/// application's composer, on Inquiry's prompt; `None` where there is no such field), ask to run
/// a one-line shell command (« Exécuter », lot SH-09: Inquiry asks the user before it runs).
pub trait Actions: Sized {
    fn link(url: String) -> Self;
    fn copy(code: String) -> Option<Self>;
    fn insert(_code: String) -> Option<Self> {
        None
    }
    fn run(_code: String) -> Option<Self> {
        None
    }
}

/// The colour of a piece of code, in the active theme (lot SH-04).
pub fn role_color(role: super::highlight::Role) -> iced::Color {
    use super::highlight::Role;
    let p = color::palette();
    match role {
        Role::Plain => p.text_code,
        Role::Keyword | Role::Hunk => p.blue_light,
        Role::Text | Role::Added => p.accent_text,
        Role::Comment => p.text_line_number,
        Role::Number => p.amber_text,
        Role::Removed => p.salmon_text,
    }
    .into()
}

/// Whether `url` may be opened: the web and mail only, never a file nor a program.
pub fn openable(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    ["https://", "http://", "mailto:"]
        .iter()
        .any(|scheme| lower.starts_with(scheme))
        && !url.chars().any(char::is_control)
}

/// How Sherlock's words look: the interface's fonts and colours; compact in the launcher.
pub fn settings(compact: bool) -> Settings {
    let p = color::palette();
    let style = Style {
        font: typography::ui(),
        inline_code_highlight: iced::advanced::text::Highlight {
            background: iced::Color::from(p.inset).into(),
            border: border::rounded(look::INLINE_CODE_PADDING * 2.0),
        },
        inline_code_padding: Padding::from([0.0, look::INLINE_CODE_PADDING]),
        inline_code_color: p.text_code.into(),
        inline_code_font: typography::code(),
        code_block_font: typography::code(),
        link_color: p.blue_light.into(),
    };
    let (size, spacing) = match compact {
        true => (compact_size(), COMPACT_SPACING),
        false => (look::text_size(), look::MARKDOWN_SPACING),
    };
    let mut settings = Settings::with_text_size(size, style);
    settings.code_size = typography::code_size().into();
    settings.spacing = spacing.into();
    // Headings a step above the words, never as large as the window's titles (lot A-34).
    let [h1, h2, h3] = match compact {
        true => [size * 1.2, size * 1.1, size],
        false => look::HEADING_SIZES,
    };
    settings.h1_size = h1.into();
    settings.h2_size = h2.into();
    settings.h3_size = h3.into();
    settings.h4_size = size.into();
    settings.h5_size = size.into();
    settings.h6_size = size.into();
    settings
}

/// The program's way of showing an item; with `run`, a one-line shell block has « Exécuter ».
struct Viewer<M> {
    run: bool,
    message: PhantomData<M>,
}

impl<'a, M: Actions + Clone + 'a> markdown::Viewer<'a, M> for Viewer<M> {
    fn on_link_click(url: markdown::Uri) -> M {
        M::link(url)
    }

    fn code_block(
        &self,
        settings: Settings,
        language: Option<&'a str>,
        code: &'a str,
        _lines: &'a [Text],
    ) -> Element<'a, M> {
        // In the code font, coloured by our highlighter rather than iced's spans (lot SH-04),
        // scrolled sideways when a line is long; on the window's code area, not iced's block.
        let coloured = super::highlight::lines(language, code);
        let lines = column(code.lines().zip(coloured).map(|(line, pieces)| {
            let spans: Vec<iced::widget::text::Span<'a, ()>> = pieces
                .into_iter()
                .map(|(range, role)| iced::widget::span(&line[range]).color(role_color(role)))
                .collect();
            rich_text(spans)
                .font(typography::code())
                .size(settings.code_size)
                .wrapping(text::Wrapping::None)
                .into()
        }));
        let block = scrollable(container(lines).padding(Padding {
            top: look::ACTION_PADDING,
            ..Padding::new(look::CODE_PADDING)
        }))
        .direction(scrollable::Direction::Horizontal(
            scrollable::Scrollbar::default(),
        ));
        // A header: its language (« Code » without one), and on the right « Insérer » where
        // the program has a field, then « Copier »; no empty band above the code (lot A-34).
        let shell = super::highlight::is_shell(language);
        let language = language
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map_or_else(|| t::CODE.get().to_owned(), str::to_owned);
        let quiet = |label: &'static str, message: M| {
            button(
                text(label)
                    .size(look::action_size())
                    .color(color::palette().text_secondary),
            )
            .padding([2.0, look::ACTION_PADDING])
            .on_press(message)
            .style(theme::toolbar_button)
        };
        let insert = M::insert(code.trim_end().to_owned()).map(|m| quiet(t::INSERT.get(), m));
        let one_line = code.trim().lines().count() == 1;
        let run = (self.run && one_line && shell)
            .then(|| M::run(code.trim().to_owned()))
            .flatten()
            .map(|m| quiet(t::RUN.get(), m));
        // « Copier » says « Copié » for a moment once pressed (lot UX-33).
        let copy = M::copy(code.to_owned()).map(|copy| {
            let words = crate::confirm::swap(
                crate::confirm::words(
                    t::COPY.get(),
                    look::action_size(),
                    color::palette().text_secondary,
                ),
                crate::confirm::done_label(crate::confirm::COPIED.get(), look::action_size()),
            );
            crate::confirm::said(crate::component::pressable(
                button(words)
                    .padding([2.0, look::ACTION_PADDING])
                    .on_press(copy)
                    .style(theme::toolbar_button),
                true,
            ))
        });
        let header = container(
            row![
                text(language)
                    .font(typography::code())
                    .size(look::action_size())
                    .color(color::palette().text_tertiary),
                space::horizontal(),
            ]
            .push(run)
            .push(insert)
            .push(copy)
            .spacing(2)
            .align_y(iced::Alignment::Center),
        )
        .padding(Padding {
            top: look::ACTION_PADDING,
            bottom: 0.0,
            left: look::CODE_PADDING,
            right: look::ACTION_PADDING,
        });
        container(column![header, block])
            .width(Length::Fill)
            .style(theme::code_block)
            .into()
    }
}

/// `items` shown; `compact` in the launcher.
pub fn view<'a, M: Actions + Clone + 'a>(items: &'a [Item], compact: bool) -> Element<'a, M> {
    view_with(items, compact, false)
}

/// `items` shown, with « Exécuter » on one-line shell blocks when `run` (Inquiry, lot SH-09).
pub fn view_with<'a, M: Actions + Clone + 'a>(
    items: &'a [Item],
    compact: bool,
    run: bool,
) -> Element<'a, M> {
    let viewer = Viewer {
        run,
        message: PhantomData,
    };
    markdown::view_with(items, settings(compact), &viewer)
}
