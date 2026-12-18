//! « Téléphone » (lot PL-07, ADR 0078): Phone Link's application. The iPhone's conversations
//! and a reply field, its calls with the keypad and the call under way, its contacts; the name
//! and state of the phone in the column. It keeps nothing: everything is asked of the session
//! service `sherlockos-phone` (`org.sherlockos.Phone1`) and read again when it says something
//! changed. See `docs/phone.md`.

pub mod app;
pub mod instance;
pub mod look;
pub mod service;
pub mod shell;
pub mod view;
pub mod when;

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
