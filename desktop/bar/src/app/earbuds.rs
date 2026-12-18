//! The connected earbuds' battery among the indicators (lot EB-10), as an iPhone or an Android
//! phone shows it in its status bar: the earbuds' glyph and the lowest earbud's level, or each
//! one's (« G 40 % D 90 % ») when they are far apart. Hovering it shows each part's gauge, the
//! case's too, in a small popup under it, as the bar cannot hold a tooltip; a click opens the
//! control centre on its Bluetooth devices, where the earbuds' line has everything. Shown while
//! the earbuds' service (`sherlockos-earbuds`) reports a battery, unless `EarbudsBattery=false`
//! in `bar.conf` (Control Room › « Barre »).
//!
//! Lot PH-02: the popup is « Batteries », every device's (`super::batteries`), and without
//! earbuds the device with the lowest level shows here with its glyph.

use iced::futures::StreamExt;
use iced::futures::stream::{self, BoxStream};
use iced::widget::{mouse_area, row};
use iced::window::{self, Id};
use iced::{Alignment, Element, Rectangle, Task};
use iced_exwlshell::actions::{IcedNewPopupSettings, RegionActionCB};
use iced_exwlshell::reexport::{
    PixelSize, PopupAnchor, PopupConstraintAdjustment, PopupGravity, Position,
};
use sherlock_ui::component::{self as ui};
use sherlock_ui::earbuds::{self as look, DeviceRow, Part};
use sherlock_ui::surface;
use sherlock_ui::{color, metrics, panels, strings};

use super::{Bar, Message, Target};
use crate::locate::locate;
use crate::panel::{self, Panel};
use crate::quick;

/// Points between the two earbuds from which each shows its own level.
pub const APART: u8 = 20;
/// The width of a device's name in the popup.
const TIP_NAME: f32 = 150.0;
/// The width of a part in the popup: its initial, its gauge, its level.
const TIP_PART: f32 = 92.0;
/// The height of the popup's title, and of a line.
const TIP_TITLE: f32 = 20.0;
const TIP_LINE: f32 = 22.0;

/// The level the bar shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// The lowest earbud's, or a headset's.
    One(u8),
    /// Each earbud's, when they are `APART` points or more apart.
    Apart { left: u8, right: u8 },
}

/// What the bar shows of the earbuds, or of the lowest device without them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    /// The earbuds', or the device's kind's.
    pub glyph: panels::Glyph,
    pub level: Level,
    /// The lowest earbud is at `look::LOW` or under and does not charge: amber.
    pub low: bool,
    /// Every part whose battery is known, for the popup: left, right, case.
    pub parts: Vec<(Part, u8, bool)>,
}

/// The first earbuds that report an earbud's (or a headset's) battery. The case alone shows
/// nothing: it says nothing of what is in the ears.
pub fn shown(entries: &[(String, earbuds::State)]) -> Option<Shown> {
    entries.iter().find_map(|(_, state)| {
        let parts = quick::earbuds::parts(state);
        let worn: Vec<(u8, bool)> = parts
            .iter()
            .filter(|(part, ..)| *part != Part::Case)
            .map(|&(_, level, charging)| (level, charging))
            .collect();
        let &(lowest, charging) = worn.iter().min_by_key(|(level, _)| *level)?;
        let side = |which| {
            parts
                .iter()
                .find(|(part, ..)| *part == which)
                .map(|&(_, level, _)| level)
        };
        let level = match (side(Part::Left), side(Part::Right)) {
            (Some(left), Some(right)) if left.abs_diff(right) >= APART => {
                Level::Apart { left, right }
            }
            _ => Level::One(lowest),
        };
        Some(Shown {
            glyph: panels::Glyph::Earbuds,
            level,
            low: lowest <= look::LOW && !charging,
            parts,
        })
    })
}

/// The size of the popup's glass for `rows`, its border included.
pub fn tip_size(rows: &[DeviceRow]) -> (f32, f32) {
    let lines = rows.len().max(1) as f32;
    let parts = rows.iter().map(|r| r.parts.len()).max().unwrap_or(1).max(1) as f32;
    let inset = 2.0 * (panels::PADDING + metrics::BORDER_WIDTH);
    (
        inset
            + metrics::STATUS_ICON
            + metrics::GAP_INLINE
            + TIP_NAME
            + parts * (metrics::GAP_INLINE + TIP_PART),
        inset
            + TIP_TITLE
            + metrics::GAP_INLINE
            + lines * TIP_LINE
            + (lines - 1.0) * metrics::GAP_INLINE,
    )
}

/// The service's changes, whether the control centre is open or not, after a first read.
pub fn watch() -> BoxStream<'static, ()> {
    stream::once(async {})
        .chain(quick::earbuds::watch())
        .boxed()
}

impl Bar {
    /// What the bar shows of the earbuds, else of the device with the lowest level, unless
    /// `bar.conf` hides it.
    pub fn earbuds_shown(&self) -> Option<Shown> {
        if !self.settings.earbuds_battery {
            return None;
        }
        shown(&self.quick.earbuds.entries).or_else(|| {
            let (glyph, level, charging) = super::batteries::lowest(&self.batteries)?;
            Some(Shown {
                glyph,
                level: Level::One(level),
                low: level <= look::LOW && !charging,
                parts: Vec::new(),
            })
        })
    }

    /// The popup's lines: every device's, or the earbuds' alone while the list is not read.
    pub fn tip_rows(&self) -> Vec<DeviceRow> {
        if !self.batteries.is_empty() {
            return self.batteries.iter().map(super::batteries::row).collect();
        }
        let parts = self
            .earbuds_shown()
            .map(|shown| shown.parts)
            .unwrap_or_default();
        vec![DeviceRow {
            glyph: panels::Glyph::Earbuds,
            name: String::new(),
            parts: parts.into_iter().map(|(p, l, c)| (Some(p), l, c)).collect(),
        }]
    }

    /// The glyph and the level, as a button that opens the earbuds' settings in the control
    /// centre; hovering it shows the popup.
    pub fn view_earbuds(&self) -> Option<Element<'static, Message>> {
        let shown = self.earbuds_shown()?;
        let p = color::palette();
        let tint = if shown.low {
            p.amber_text
        } else {
            p.text_secondary
        };
        let glyph = ui::live_icon(vec![shown.glyph.svg()], tint);
        let figure = |words: String| ui::body(words).color(tint);
        let mut line = row![glyph]
            .spacing(metrics::STATUS_ICON_GAP)
            .align_y(Alignment::Center);
        match shown.level {
            Level::One(level) => line = line.push(figure(strings::percent(level))),
            Level::Apart { left, right } => {
                for (side, level) in [(look::SIDE_LEFT, left), (look::SIDE_RIGHT, right)] {
                    let words = format!("{}\u{A0}{}", side.get(), strings::percent(level));
                    line = line.push(figure(words));
                }
            }
        }
        let open = self.panel_open() == Some(Panel::Control);
        let mut button = panels::bar_button(line, open, Some(Message::OpenEarbuds));
        if self.focused() == Some(Target::Earbuds) {
            button = button.focus_ring();
        }
        let hover = mouse_area(button)
            .on_enter(Message::EarbudsHover(true))
            .on_exit(Message::EarbudsHover(false));
        Some(locate(hover, Message::EarbudsButton))
    }

    /// A click: the control centre opens on its Bluetooth devices, or turns to them.
    pub(super) fn open_earbuds(&mut self) -> Task<Message> {
        let tip = self.close_earbuds_tip();
        let opened = match self.panel_open() {
            Some(Panel::Control) => Task::none(),
            _ => self.toggle_panel(Panel::Control),
        };
        let devices = self
            .quick
            .update(quick::Message::ShowDevices(true))
            .map(Message::Quick);
        tip.chain(opened).chain(devices)
    }

    /// The pointer comes on the button, or leaves it.
    pub(super) fn earbuds_hover(&mut self, on: bool) -> Task<Message> {
        if !on {
            return self.close_earbuds_tip();
        }
        // Over a panel or a menu, nothing more opens.
        let busy = self.panel.is_some()
            || self.menu.is_some()
            || self.tray.popup.is_some()
            || !self.global.levels.is_empty();
        let (None, false, Some(surface), Some(button), Some(_)) = (
            self.earbuds_tip,
            busy,
            self.surface,
            self.earbuds_button,
            self.earbuds_shown(),
        ) else {
            return Task::none();
        };
        let margins = panel::margins(surface::gpu_drawn() == Some(true));
        let (width, height) = tip_size(&self.tip_rows());
        let size = PixelSize::px(
            (width + margins.left + margins.right).ceil() as u32,
            (height + margins.top + margins.bottom).ceil() as u32,
        );
        // As for the panels: under the bar, centred on the button, slid along the screen's
        // edges; the popup takes no grab and no input, the pointer stays the bar's.
        let top = metrics::TOP_BAR_HEIGHT + panels::BELOW_BAR - margins.top;
        let centre = (button.x + button.width / 2.0).round() as i32;
        let settings = IcedNewPopupSettings::new(
            surface,
            size,
            Position::new(centre - 1, 0),
            PixelSize::px(2, top.max(1.0) as u32),
        )
        .anchor(PopupAnchor::Bottom)
        .gravity(PopupGravity::Bottom)
        .constraint_adjustment(
            PopupConstraintAdjustment::SlideX | PopupConstraintAdjustment::SlideY,
        )
        .grab(false);
        let id = Id::unique();
        self.earbuds_tip = Some(id);
        self.earbuds_margins = margins;
        Task::done(Message::NewPopUp { settings, id }).chain(Task::done(Message::SetInputRegion {
            id,
            callback: RegionActionCB::new(|_| {}),
        }))
    }

    pub(super) fn close_earbuds_tip(&mut self) -> Task<Message> {
        match self.earbuds_tip.take() {
            Some(id) => window::close(id),
            None => Task::none(),
        }
    }

    /// After a read or a change of `bar.conf`: the popup goes with the earbuds.
    pub(super) fn settle_earbuds(&mut self) -> Task<Message> {
        if self.earbuds_tip.is_some() && self.earbuds_shown().is_none() {
            return self.close_earbuds_tip();
        }
        Task::none()
    }

    pub(super) fn earbuds_button_at(&mut self, bounds: Rectangle) {
        self.earbuds_button = Some(bounds);
    }

    /// The popup, « Batteries »: each device's line on the panels' glass.
    pub fn view_earbuds_tip(&self) -> Element<'_, Message> {
        let rows = self.tip_rows();
        let (width, height) = tip_size(&rows);
        let content = iced::widget::column![
            ui::section_label(look::BATTERIES.get()),
            look::devices(&rows)
        ]
        .spacing(metrics::GAP_INLINE);
        panel::frame(panel::glass(content, width, height), self.earbuds_margins)
    }
}

#[cfg(test)]
mod tests {
    use earbuds::{Batteries, Battery, State};

    use super::*;

    fn entry(left: Option<u8>, right: Option<u8>, case: Option<u8>) -> (String, State) {
        let state = State {
            batteries: Batteries {
                left: left.and_then(|l| Battery::new(l, false)),
                right: right.and_then(|r| Battery::new(r, false)),
                case: case.and_then(|c| Battery::new(c, true)),
                single: None,
            },
            ..State::default()
        };
        (String::from("/org/bluez/hci0/dev_1"), state)
    }

    #[test]
    fn the_lowest_earbud_shows_or_each_when_far_apart() {
        let one = shown(&[entry(Some(78), Some(79), Some(60))]).unwrap();
        assert_eq!(one.level, Level::One(78));
        assert!(!one.low);
        assert_eq!(one.parts.len(), 3);
        let apart = shown(&[entry(Some(40), Some(90), None)]).unwrap();
        assert_eq!(
            apart.level,
            Level::Apart {
                left: 40,
                right: 90
            }
        );
        let near = shown(&[entry(Some(40), Some(59), None)]).unwrap();
        assert_eq!(near.level, Level::One(40));
        let low = shown(&[entry(Some(15), Some(18), None)]).unwrap();
        assert!(low.low);
        // One earbud in the case, which reports only the other's.
        assert_eq!(
            shown(&[entry(None, Some(50), Some(80))]).unwrap().level,
            Level::One(50)
        );
    }

    #[test]
    fn the_case_alone_or_nothing_shows_nothing() {
        assert_eq!(shown(&[]), None);
        assert_eq!(shown(&[entry(None, None, Some(80))]), None);
        assert_eq!(shown(&[entry(None, None, None)]), None);
    }

    #[test]
    fn the_setting_hides_it_and_the_popup_goes_with_it() {
        let mut bar = Bar::default();
        bar.quick.earbuds.entries = vec![entry(Some(70), Some(72), Some(40))];
        assert!(bar.earbuds_shown().is_some());
        assert!(bar.view_earbuds().is_some());
        bar.settings.earbuds_battery = false;
        assert!(bar.earbuds_shown().is_none() && bar.view_earbuds().is_none());
        bar.earbuds_tip = Some(Id::unique());
        let _ = bar.settle_earbuds();
        assert_eq!(bar.earbuds_tip, None);
    }

    #[test]
    fn without_a_bar_surface_or_over_a_panel_no_popup_opens() {
        let mut bar = Bar::default();
        bar.quick.earbuds.entries = vec![entry(Some(70), Some(72), None)];
        let _ = bar.earbuds_hover(true);
        assert_eq!(bar.earbuds_tip, None, "no surface, no button known");
        bar.surface = Some(Id::unique());
        bar.earbuds_button = Some(Rectangle::new(
            iced::Point::new(900.0, 4.0),
            iced::Size::new(80.0, 28.0),
        ));
        bar.menu = Some(Id::unique());
        let _ = bar.earbuds_hover(true);
        assert_eq!(bar.earbuds_tip, None, "the menu is open");
        bar.menu = None;
        let _ = bar.earbuds_hover(true);
        assert!(bar.earbuds_tip.is_some());
        let _ = bar.earbuds_hover(false);
        assert_eq!(bar.earbuds_tip, None);
    }

    #[test]
    fn the_popup_holds_every_device_and_part() {
        let line = |parts: usize| DeviceRow {
            glyph: panels::Glyph::Mouse,
            name: String::from("MX"),
            parts: vec![(None, 50, false); parts],
        };
        let (one, short) = tip_size(&[line(1)]);
        let (three, tall) = tip_size(&[line(1), line(3), line(1)]);
        assert!(three > one + 2.0 * TIP_PART);
        assert!(tall > short + 2.0 * TIP_LINE);
    }

    #[test]
    fn without_earbuds_the_lowest_device_shows() {
        use system_services::batteries::{Device, Kind, Level as L, Origin, Part as P};
        let mut bar = Bar::default();
        assert!(bar.earbuds_shown().is_none());
        bar.batteries = vec![Device {
            id: String::from("m"),
            name: String::from("MX Master 3"),
            kind: Kind::Mouse,
            levels: vec![L {
                part: P::Main,
                percent: 12,
                charging: false,
            }],
            origin: Origin::UPower,
            bluez: None,
        }];
        let shown = bar.earbuds_shown().unwrap();
        assert_eq!(shown.glyph, panels::Glyph::Mouse);
        assert_eq!(shown.level, Level::One(12));
        assert!(shown.low);
        assert_eq!(bar.tip_rows()[0].name, "MX Master 3");
        // Earbuds come first in the bar.
        bar.quick.earbuds.entries = vec![entry(Some(70), Some(72), None)];
        assert_eq!(bar.earbuds_shown().unwrap().glyph, panels::Glyph::Earbuds);
    }
}
