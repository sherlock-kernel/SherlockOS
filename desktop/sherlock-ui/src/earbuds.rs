//! Wireless earbuds (ADR 0073, lot EB-04): the texts of their batteries and listening modes, and
//! the two controls the control centre and Control Room's Bluetooth page share. Nothing of
//! Apple's is drawn: the gauges are the kit's battery, the modes a segmented control.

use crate::i18n::Tr;

pub const LEFT: Tr = Tr("earbuds-left");
/// The initials in the bar, « G 40 % D 90 % » (lot EB-10).
pub const SIDE_LEFT: Tr = Tr("earbuds-side-left");
pub const SIDE_RIGHT: Tr = Tr("earbuds-side-right");
pub const RIGHT: Tr = Tr("earbuds-right");
pub const CASE: Tr = Tr("earbuds-case");
pub const HEADSET: Tr = Tr("earbuds-headset");
pub const LISTENING_MODE: Tr = Tr("earbuds-listening-mode");
/// What a mode that could not be set says, on the device's line.
pub const MODE_FAILED: Tr = Tr("earbuds-mode-failed");
/// AirPods' own settings (lot PH-04d), on Control Room's Bluetooth page: each label, its help
/// line, the names of the steps of the press speed and of the hold duration, and what a setting
/// that could not be changed says.
pub const EAR_DETECTION: Tr = Tr("earbuds-ear-detection");
pub const EAR_DETECTION_HELP: Tr = Tr("earbuds-ear-detection-help");
pub const CONVERSATION: Tr = Tr("earbuds-conversation");
pub const CONVERSATION_HELP: Tr = Tr("earbuds-conversation-help");
pub const LONG_PRESS: Tr = Tr("earbuds-long-press");
pub const LONG_PRESS_HELP: Tr = Tr("earbuds-long-press-help");
pub const PRESS_SPEED: Tr = Tr("earbuds-press-speed");
pub const PRESS_SPEED_HELP: Tr = Tr("earbuds-press-speed-help");
/// « Par défaut », « Lente », « La plus lente »: AAP's values 0, 1, 2.
pub const PRESS_SPEED_STEPS: [Tr; 3] = [
    Tr("earbuds-press-speed-default"),
    Tr("earbuds-press-speed-slower"),
    Tr("earbuds-press-speed-slowest"),
];
pub const HOLD_DURATION: Tr = Tr("earbuds-hold-duration");
pub const HOLD_DURATION_HELP: Tr = Tr("earbuds-hold-duration-help");
/// « Par défaut », « Plus courte », « La plus courte »: AAP's values 0, 1, 2.
pub const HOLD_DURATION_STEPS: [Tr; 3] = [
    Tr("earbuds-hold-duration-default"),
    Tr("earbuds-hold-duration-shorter"),
    Tr("earbuds-hold-duration-shortest"),
];
pub const SETTING_FAILED: Tr = Tr("earbuds-setting-failed");
/// The case opening's notification (lot EB-07b).
pub const CASE_OPEN: Tr = Tr("earbuds-case-open");
pub const CONNECT: Tr = Tr("earbuds-connect");
pub const PAIRING: Tr = Tr("earbuds-pairing");
pub const PAIRING_BODY: Tr = Tr("earbuds-pairing-body");
pub const PAIR: Tr = Tr("earbuds-pair");
/// The devices' batteries (lot PH-02): the title of the bar's popup and Control Room's section.
pub const BATTERIES: Tr = Tr("batteries-title");
/// A device's battery running low (lot PH-03): Control Room's switch, its help, the empty list.
pub const BATTERIES_WARN: Tr = Tr("batteries-warn");
pub const BATTERIES_WARN_HELP: Tr = Tr("batteries-warn-help");
pub const BATTERIES_NONE: Tr = Tr("batteries-none");
pub const BATTERIES_WORDS: Tr = Tr("batteries-words");

/// The notification of a battery running low: its title and its body, for a part of earbuds
/// (`Some`) or the device's own battery.
pub fn low_battery(name: &str, part: Option<Part>, level: u8) -> (String, String) {
    let title = crate::t!("batteries-low", name = name);
    let body = match part {
        Some(part) => crate::t!("batteries-low-part", part = part.label(), level = level),
        None => crate::t!("batteries-low-body", level = level),
    };
    (title, body)
}

/// A battery's level at or under which it shows in amber, when it does not charge.
pub const LOW: u8 = 20;

/// A part of the pair, as its battery is named.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Left,
    Right,
    Case,
    /// A headset's single battery.
    Headset,
}

impl Part {
    /// From its name on the earbuds' bus: `left`, `right`, `case`, `single`.
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            "case" => Some(Self::Case),
            "single" => Some(Self::Headset),
            _ => None,
        }
    }

    /// Short, before its gauge in a line of batteries: « G », « D », « Boîtier ».
    pub fn initial(self) -> &'static str {
        match self {
            Self::Left => SIDE_LEFT.get(),
            Self::Right => SIDE_RIGHT.get(),
            Self::Case => CASE.get(),
            Self::Headset => HEADSET.get(),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Left => LEFT.get(),
            Self::Right => RIGHT.get(),
            Self::Case => CASE.get(),
            Self::Headset => HEADSET.get(),
        }
    }
}

/// A listening mode, in the order they show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Mode {
    Off,
    NoiseCancellation,
    Transparency,
    Adaptive,
}

impl Mode {
    pub const ALL: [Self; 4] = [
        Self::Off,
        Self::NoiseCancellation,
        Self::Transparency,
        Self::Adaptive,
    ];

    /// Its name on the earbuds' bus: `off`, `noise-cancellation`, `transparency`, `adaptive`.
    pub fn id(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::NoiseCancellation => "noise-cancellation",
            Self::Transparency => "transparency",
            Self::Adaptive => "adaptive",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.id() == id)
    }

    /// Its full name: « Réduction de bruit ».
    pub fn name(self) -> &'static str {
        match self {
            Self::Off => Tr("earbuds-mode-off").get(),
            Self::NoiseCancellation => Tr("earbuds-mode-noise-cancellation").get(),
            Self::Transparency => Tr("earbuds-mode-transparency").get(),
            Self::Adaptive => Tr("earbuds-mode-adaptive").get(),
        }
    }

    /// Its name in a segment where room is scarce: « Réduction ».
    pub fn short(self) -> &'static str {
        match self {
            Self::Off => Tr("earbuds-short-off").get(),
            Self::NoiseCancellation => Tr("earbuds-short-noise-cancellation").get(),
            Self::Transparency => Tr("earbuds-short-transparency").get(),
            Self::Adaptive => Tr("earbuds-short-adaptive").get(),
        }
    }
}

/// A device in the list of batteries (lot PH-02): its glyph, its name, its parts' levels and
/// charging. A part without a name (`None`) is the device's own battery.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceRow {
    pub glyph: crate::panels::Glyph,
    pub name: String,
    pub parts: Vec<(Option<Part>, u8, bool)>,
}

impl DeviceRow {
    /// From the words of `system_services::batteries`: its kind's (`phone`, `earbuds`…) and
    /// each part's (`main`, `left`, `right`, `case`); an unknown part is the device's own.
    pub fn of(kind: &str, name: &str, parts: &[(&str, u8, bool)]) -> Self {
        Self {
            glyph: glyph_of(kind),
            name: name.to_owned(),
            parts: parts
                .iter()
                .map(|&(part, level, charging)| {
                    let part = match part {
                        "left" => Some(Part::Left),
                        "right" => Some(Part::Right),
                        "case" => Some(Part::Case),
                        _ => None,
                    };
                    (part, level, charging)
                })
                .collect(),
        }
    }
}

/// The glyph of a kind of device, by its word in `system_services::batteries`.
pub fn glyph_of(kind: &str) -> crate::panels::Glyph {
    use crate::panels::Glyph;
    match kind {
        "phone" | "tablet" => Glyph::Phone,
        "watch" => Glyph::Watch,
        "earbuds" => Glyph::Earbuds,
        "headphones" => Glyph::Headphones,
        "headset" => Glyph::Headset,
        "speaker" => Glyph::Speaker,
        "mouse" | "touchpad" | "pen" => Glyph::Mouse,
        "keyboard" | "remote" => Glyph::Keyboard,
        "gamepad" => Glyph::Gamepad,
        "computer" => Glyph::Computer,
        _ => Glyph::Bluetooth,
    }
}

#[cfg(feature = "iced")]
pub use view::{batteries, devices, modes};

#[cfg(feature = "iced")]
mod view {
    use iced::widget::{Row, column};
    use iced::{Alignment, Element, Length};

    use super::{DeviceRow, LOW, Mode, Part};
    use crate::icon::BatteryMark;
    use crate::{color, component, metrics, strings};

    /// The batteries known, side by side in equal columns: the kit's battery gauge filled to
    /// its level with a bolt when it charges and « 82 % », the part's name under it. A low one
    /// that does not charge is amber.
    pub fn batteries<'a, Message: 'a>(parts: &[(Part, u8, bool)]) -> Element<'a, Message> {
        let p = color::palette();
        let items = parts.iter().map(|&(part, level, charging)| {
            let mark = if charging {
                BatteryMark::Charging
            } else {
                BatteryMark::None
            };
            let tint = if level <= LOW && !charging {
                p.amber_text
            } else {
                p.text_secondary
            };
            let gauge = component::battery(level, mark, Some(strings::percent(level)), tint);
            column![gauge, component::description(part.label())]
                .spacing(metrics::GAP_TIGHT)
                .align_x(Alignment::Center)
                .width(Length::Fill)
                .into()
        });
        Row::with_children(items)
            .spacing(metrics::GAP_INLINE)
            .width(Length::Fill)
            .into()
    }

    /// The modes offered as a segmented control, the current one chosen; `short` names where
    /// room is scarce (the control centre). What a click asks while a change is under way, or
    /// on the current mode, is for the caller to ignore.
    /// The devices' batteries, one line each: the glyph, the name, then each part's initial or
    /// name, its gauge and its level, amber at `LOW` and under when it does not charge.
    pub fn devices<'a, Message: 'a>(rows: &[DeviceRow]) -> Element<'a, Message> {
        let p = color::palette();
        let lines = rows.iter().map(|device| {
            let mut line = Row::new()
                .spacing(metrics::GAP_INLINE)
                .align_y(Alignment::Center)
                .push(component::live_icon(
                    vec![device.glyph.svg()],
                    p.text_secondary,
                ))
                // A long name (« CORSAIR VOID ELITE Wireless Gaming Dongle ») is cut with « … »
                // before the levels: it ran over them.
                .push(component::ellipsis(device.name.clone()).width(Length::Fill));
            for &(part, level, charging) in &device.parts {
                let mark = if charging {
                    BatteryMark::Charging
                } else {
                    BatteryMark::None
                };
                let tint = if level <= LOW && !charging {
                    p.amber_text
                } else {
                    p.text_secondary
                };
                let gauge = component::battery(level, mark, Some(strings::percent(level)), tint);
                let item: Element<'a, Message> = match part {
                    Some(part) => Row::new()
                        .spacing(metrics::GAP_TIGHT * 2.0)
                        .align_y(Alignment::Center)
                        .push(component::description(part.initial()))
                        .push(gauge)
                        .into(),
                    None => gauge,
                };
                line = line.push(item);
            }
            line.into()
        });
        column(lines)
            .spacing(metrics::GAP_INLINE)
            .width(Length::Fill)
            .into()
    }

    pub fn modes<'a, Message: Clone + 'a>(
        offered: &[Mode],
        current: Option<Mode>,
        short: bool,
        choose: impl Fn(Mode) -> Message,
    ) -> Element<'a, Message> {
        let choices = offered
            .iter()
            .map(|&mode| {
                let label = if short { mode.short() } else { mode.name() };
                (label, Some(mode) == current, Some(choose(mode)))
            })
            .collect();
        component::segmented(choices)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Language, set_thread_language};

    #[test]
    fn every_name_is_written_in_both_languages() {
        for language in [Language::French, Language::English] {
            set_thread_language(Some(language));
            for part in [Part::Left, Part::Right, Part::Case, Part::Headset] {
                assert!(!part.label().starts_with("earbuds-"), "{part:?}");
            }
            // AirPods' own settings (lot PH-04d).
            let settings = [
                EAR_DETECTION,
                EAR_DETECTION_HELP,
                CONVERSATION,
                CONVERSATION_HELP,
                LONG_PRESS,
                LONG_PRESS_HELP,
                PRESS_SPEED,
                PRESS_SPEED_HELP,
                HOLD_DURATION,
                HOLD_DURATION_HELP,
                SETTING_FAILED,
            ];
            for text in settings
                .iter()
                .chain(&PRESS_SPEED_STEPS)
                .chain(&HOLD_DURATION_STEPS)
            {
                assert!(!text.get().starts_with("earbuds-"), "{}", text.key());
            }
            for mode in Mode::ALL {
                assert_eq!(Mode::from_id(mode.id()), Some(mode));
                assert!(!mode.name().starts_with("earbuds-"), "{mode:?}");
                assert!(mode.short().chars().count() <= mode.name().chars().count());
            }
        }
        set_thread_language(None);
    }
}
