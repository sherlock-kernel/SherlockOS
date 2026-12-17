//! The Lab (J9, lot L-10): a window for what a developer runs on the machine, its sections on
//! the left. « Bacs à sable » and « Conteneurs » read Docker through its API (`docker-engine`,
//! ADR 0034); « Modèles de projet » writes a new project's folder; « Outils » reads and pins a
//! project's versions of Rust, Node.js, Python and Java. See `docs/lab.md`.

pub mod app;
pub mod chooser;
pub mod shell;
pub mod templates;
pub mod tools;
pub mod view;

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
