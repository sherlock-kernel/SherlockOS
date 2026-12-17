//! Sherlock's application (ADR 0058, lot A-28d): a window of its own for the conversations
//! with Sherlock, kept by the conversations' service of the session
//! (`sherlock/sherlock-conversations`). See `docs/sherlock-app.md`.

pub mod app;
pub mod chooser;
pub mod conversations;
pub mod dnd;
pub mod dropped;
pub mod instance;
pub mod journal;
pub mod markdown;
pub mod mention;
pub mod outside;
pub mod project;
pub mod servers;
pub mod setup;
pub mod shell;
pub mod thread;
pub mod view;
pub mod welcome;

/// The fonts and the text size of the window, for the runtime and the captures.
pub fn settings() -> iced::Settings {
    use sherlock_ui::typography;
    iced::Settings {
        fonts: typography::FONTS.map(std::borrow::Cow::Borrowed).to_vec(),
        default_font: typography::ui(),
        default_text_size: typography::ui_size().into(),
        ..iced::Settings::default()
    }
}
