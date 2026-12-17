//! Rows that arrive and leave (lot UX-12), drawn: a list at rest, and the same with a row
//! halfway in and a row halfway out, into `target/tmp/rows-<state>-tiny-skia.png`. The second
//! is shorter than a list of five rows and taller than a list of three: the places of the two
//! rows that move take a part of their height.

use std::borrow::Cow;
use std::path::PathBuf;

use iced::widget::{Column, container};
use iced::{Element, Length, Pixels, Settings};
use iced_test::simulator;
use sherlock_ui::component as ui;
use sherlock_ui::motion::Pose;
use sherlock_ui::rows::{self, Row};
use sherlock_ui::{color, metrics, theme, typography};

fn settings() -> Settings {
    Settings {
        fonts: typography::FONTS.map(Cow::Borrowed).to_vec(),
        default_font: typography::ui(),
        default_text_size: Pixels(typography::ui_size()),
        ..Settings::default()
    }
}

const NAMES: [&str; 5] = [
    "Casque",
    "Souris",
    "Enceinte du salon",
    "Clavier",
    "Manette",
];

/// The five rows in a card; `moving` gives the second its way in and the fourth its way out.
fn list(moving: bool) -> Element<'static, ()> {
    let mut column = Column::new();
    for (index, name) in NAMES.iter().enumerate() {
        let (pose, share, leaving) = match (moving, index) {
            (true, 1) => (
                Pose {
                    opacity: 0.5,
                    offset: 4.0,
                    scale: 1.0,
                },
                0.5,
                false,
            ),
            (true, 3) => (
                Pose {
                    opacity: 0.4,
                    offset: 0.0,
                    scale: 1.0,
                },
                0.4,
                true,
            ),
            _ => (Pose::REST, 1.0, false),
        };
        let row = Row {
            key: &index,
            value: name,
            pose,
            share,
            leaving,
        };
        let line = container(ui::body(*name)).padding([metrics::GAP_ICON, 0.0]);
        column = column.push(rows::slot(&row, line));
    }
    container(ui::raised_card(column))
        .padding(metrics::GAP_SECTION)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(theme::desktop)
        .into()
}

#[test]
fn rows_on_their_way_take_a_part_of_their_height() {
    color::set_active(color::Theme::Dark);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let mut last = Vec::new();
    for (name, moving) in [("rows-rest", false), ("rows-moving", true)] {
        let mut ui = simulator::Simulator::with_size(settings(), (360.0, 320.0), list(moving));
        let snapshot = ui.snapshot(&theme::theme()).expect("snapshot");
        let written = dir.join(format!("{name}-tiny-skia.png"));
        let _ = std::fs::remove_file(&written);
        assert!(
            snapshot
                .matches_image(dir.join(format!("{name}.png")))
                .expect("writing")
        );
        // Where the last row is laid out, from the top of the window.
        last.push(ui.find("Manette").expect("the last row").bounds().y);
    }
    // The places of the two rows on their way take 0.5 and 0.4 of a row: the last row is
    // 1.1 row higher than at rest.
    let row = (last[0] - last[1]) / 1.1;
    let line = typography::ui_size() + 2.0 * metrics::GAP_ICON;
    assert!(
        row > line && row < line + 12.0,
        "one row is about {line} px: {row} ({last:?})"
    );
}
