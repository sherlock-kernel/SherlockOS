//! Inquiry, the terminal of SherlockOS (lot T-01): alacritty's engine under an interface of
//! ours, with tabs, split panes, the search of the scrollback, links, and Sherlock's help on
//! the last error. See `docs/terminal.md`.

pub mod app;
pub mod args;
pub mod arrive;
pub mod blocks;
/// Typing in every pane of a tab at once (lot T-23).
pub mod broadcast;
pub mod colors;
pub mod context;
pub mod dnd;
pub mod dropped;
pub mod explain;
pub mod files;
/// A tab's host's files beside its terminal (lot T-22).
pub mod files_panel;
pub mod forwards;
pub mod graphics;
pub mod grid;
pub mod help;
pub mod history;
pub mod hosts;
pub mod hosts_view;
pub mod input;
pub mod integration;
pub mod keys;
pub mod keys_view;
pub mod kitty;
pub mod marks;
pub mod menubar;
pub mod notify;
pub mod output;
pub mod paint;
pub mod pane;
pub mod place;
pub mod prefs;
pub mod project;
pub mod reader;
pub mod recipes;
pub mod remote;
pub mod row_links;
pub mod sequences;
pub mod servers;
pub mod servers_view;
pub mod shell;
pub mod snippets;
/// Tabs dragged along the bar, torn off into windows, moved between windows.
pub mod tabs;
pub mod urls;
pub mod view;
/// The windows of the one process: each a window's state (`app::App`).
pub mod windows;

/// The fonts and the text size of the window, for the runtime and the captures.
pub fn settings() -> iced::Settings {
    use sherlock_ui::typography;
    iced::Settings {
        fonts: typography::FONTS
            .into_iter()
            .chain(typography::CODE_FACES)
            .map(std::borrow::Cow::Borrowed)
            .collect(),
        default_font: typography::ui(),
        default_text_size: typography::ui_size().into(),
        ..iced::Settings::default()
    }
}
