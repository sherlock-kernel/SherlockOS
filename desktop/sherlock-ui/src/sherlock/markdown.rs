//! Sherlock's words as Markdown (lots A-28d2 and A-31c), with iced's own parser and widgets:
//! paragraphs, emphasis, lists, tables, links, inline code and code blocks; his application and
//! the launcher's panel share it. A link opens on a click only, and only of the web or mail; a
//! code block has its « Copier » where the program can copy. Compact, the launcher's: smaller
//! text, tighter blocks. No syntax colours: iced's highlighter would pull syntect.

use std::marker::PhantomData;

use iced::widget::markdown::{self, Item, Settings, Style, Text};
use iced::widget::{button, column, container, rich_text, row, scrollable, space, text};
use iced::{Element, Length, Padding, border};

use crate::sherlock_app::{self as look, text as t};
use crate::{color, theme, typography};

/// The launcher's words, compact: their size and the gap between their blocks.
pub const COMPACT_SIZE: f32 = 14.0;
pub const COMPACT_SPACING: f32 = 6.0;

/// What a program does with Sherlock's words: open a link, copy a code block (`None` when it
/// cannot, and the block has no « Copier »).
pub trait Actions: Sized {
    fn link(url: String) -> Self;
    fn copy(code: String) -> Option<Self>;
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
        font: typography::UI,
        inline_code_highlight: iced::advanced::text::Highlight {
            background: iced::Color::from(p.inset).into(),
            border: border::rounded(look::INLINE_CODE_PADDING * 2.0),
        },
        inline_code_padding: Padding::from([0.0, look::INLINE_CODE_PADDING]),
        inline_code_color: p.text_code.into(),
        inline_code_font: typography::CODE,
        code_block_font: typography::CODE,
        link_color: p.blue_light.into(),
    };
    let (size, spacing) = match compact {
        true => (COMPACT_SIZE, COMPACT_SPACING),
        false => (look::TEXT_SIZE, look::MARKDOWN_SPACING),
    };
    let mut settings = Settings::with_text_size(size, style);
    settings.code_size = typography::CODE_SIZE.into();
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

/// The program's way of showing an item.
struct Viewer<M>(PhantomData<M>);

impl<'a, M: Actions + Clone + 'a> markdown::Viewer<'a, M> for Viewer<M> {
    fn on_link_click(url: markdown::Uri) -> M {
        M::link(url)
    }

    fn code_block(
        &self,
        settings: Settings,
        language: Option<&'a str>,
        code: &'a str,
        lines: &'a [Text],
    ) -> Element<'a, M> {
        // In the code font, scrolled sideways when a line is long; on the window's code area,
        // not iced's own block.
        let style = Style {
            font: typography::CODE,
            ..settings.style
        };
        let lines = column(lines.iter().map(|line| {
            rich_text(line.spans(style))
                .on_link_click(M::link)
                .font(typography::CODE)
                .size(settings.code_size)
                .into()
        }));
        let block = scrollable(container(lines).padding(look::CODE_PADDING)).direction(
            scrollable::Direction::Horizontal(scrollable::Scrollbar::default()),
        );
        // A header: its language (« Code » without one), and « Copier » on the right; no
        // empty band above the code (lot A-34).
        let language = language
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map_or_else(|| t::CODE.get().to_owned(), str::to_owned);
        // « Copier » says « Copié » for a moment once pressed (lot UX-33).
        let copy = M::copy(code.to_owned()).map(|copy| {
            let words = crate::confirm::swap(
                crate::confirm::words(
                    t::COPY.get(),
                    look::ACTION_SIZE,
                    color::palette().text_secondary,
                ),
                crate::confirm::done_label(crate::confirm::COPIED.get(), look::ACTION_SIZE),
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
                    .font(typography::CODE)
                    .size(look::ACTION_SIZE)
                    .color(color::palette().text_tertiary),
                space::horizontal(),
            ]
            .push(copy)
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
    markdown::view_with(items, settings(compact), &Viewer(PhantomData))
}
