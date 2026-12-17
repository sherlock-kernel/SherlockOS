//! What a click did is said (lot UX-33).
//!
//! - A button that copies sends its message and says « Copié » in place of « Copier », then
//!   is itself again 1.5 s later; the same when nothing may move.
//! - Drawn: the button at rest and just pressed, and the pill that says what a shortcut did,
//!   in both themes, into `target/tmp/confirm-<theme>-tiny-skia.png`, compared with their
//!   references (`desktop/visual-check`).

use std::borrow::Cow;
use std::path::PathBuf;

use iced::widget::{column, container, row};
use iced::{Alignment, Element, Length, Pixels, Settings};
use iced_test::simulator::Simulator;
use sherlock_ui::component as ui;
use sherlock_ui::confirm::{self, Notice};
use sherlock_ui::{color, metrics, motion, theme, typography};

fn settings() -> Settings {
    Settings {
        fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
        default_font: typography::ui(),
        default_text_size: Pixels(typography::ui_size()),
        ..Settings::default()
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Message {
    Copy,
}

fn button<'a>() -> Element<'a, Message> {
    confirm::copy_button(confirm::COPY.get(), Some(Message::Copy)).into()
}

/// Pressed, the button sends its message once and says « Copié »; 1.5 s later it says
/// « Copier » again. With and without « Réduire les animations ».
#[test]
fn a_button_that_copies_says_so_then_is_itself_again() {
    for still in [false, true] {
        motion::set_thread_still(Some(still));
        let mut ui = Simulator::with_size(settings(), (320.0, 80.0), button());
        assert!(ui.find("Copier").is_ok());
        assert!(ui.find("Copié").is_err(), "nothing done yet");
        ui.click("Copier").expect("the button");
        assert!(ui.find("Copié").is_ok(), "still: {still}");
        assert!(ui.find("Copier").is_err(), "still: {still}");
        std::thread::sleep(confirm::SHOWN + std::time::Duration::from_millis(50));
        assert!(ui.find("Copier").is_ok(), "still: {still}");
        assert!(ui.find("Copié").is_err(), "still: {still}");
        let sent: Vec<Message> = ui.into_messages().collect();
        assert_eq!(sent, [Message::Copy], "still: {still}");
    }
    motion::set_thread_still(None);
}

/// A button without a message does nothing and says nothing.
#[test]
fn a_disabled_button_says_nothing() {
    let off: Element<'_, Message> = confirm::copy_button(confirm::COPY.get(), None).into();
    let mut ui = Simulator::with_size(settings(), (320.0, 80.0), off);
    ui.click("Copier").expect("the button");
    assert!(ui.find("Copié").is_err());
    assert_eq!(ui.into_messages().count(), 0);
}

fn page(said: &Notice) -> Element<'_, Message> {
    let line = |words: &'static str, done: bool| {
        let copy = confirm::copy_button(confirm::COPY.get(), Some(Message::Copy)).forced(done);
        let path = confirm::copy_button("Copier le chemin", Some(Message::Copy)).forced(done);
        column![
            ui::description(words),
            row![copy, path]
                .spacing(metrics::GAP_INLINE)
                .align_y(Alignment::Center)
        ]
        .spacing(metrics::GAP_ICON)
    };
    let rows = column![
        line("Au repos", false),
        line("Juste après le clic", true),
        ui::description("Après un raccourci ou une entrée de menu"),
        confirm::notice(said).forced(true),
    ]
    .spacing(metrics::GAP_SECTION);
    container(rows)
        .padding(metrics::GAP_SECTION)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(theme::window)
        .into()
}

#[test]
fn captures_of_what_a_click_did() {
    let mut said = Notice::new();
    said.say(confirm::COPIED.get());
    for (which, name) in [
        (color::Theme::Dark, "confirm-dark"),
        (color::Theme::Light, "confirm-light"),
    ] {
        color::set_active(which);
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
        let mut ui = Simulator::with_size(settings(), (480.0, 260.0), page(&said));
        let snapshot = ui.snapshot(&theme::window_theme()).expect("snapshot");
        let _ = std::fs::remove_file(dir.join(format!("{name}-tiny-skia.png")));
        assert!(
            snapshot
                .matches_image(dir.join(format!("{name}.png")))
                .expect("writing")
        );
    }
    color::set_active(color::Theme::Dark);
}
