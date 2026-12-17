//! The Touchpad and mouse page: the right click (two fingers, the macOS way, by default, or the
//! bottom right corner), tap to click, natural scrolling, speed, typing, the gestures (tap and
//! drag, drag lock, three fingers down; the others listed), showing the clicks, and the pointer's
//! size and theme (lot PZ-09, `pointer.conf`, which the compositor and `toolkit-theme` follow).

use desktop_config::touchpad::{Click, SwipeDown};
use iced::Element;
use iced::widget::column;
use sherlock_ui::component as ui;
use sherlock_ui::control_room::texts as t;
use sherlock_ui::metrics;

use sherlock_ui::control_room as cr;

use crate::app::{App, Change, Message};
use crate::search::Setting;
use crate::settings::File;

impl App {
    pub(crate) fn touchpad(&self, width: f32) -> Vec<Element<'_, Message>> {
        let pad = &self.settings.touchpad;
        let click = |label, which| -> Element<'_, Message> {
            let choose = self.message(Change::Click(which));
            ui::radio(label, pad.click == which, choose).into()
        };
        let clicks: Element<'_, Message> = column![
            click(t::TWO_FINGERS.get(), Click::Fingers),
            click(t::CORNER.get(), Click::Areas),
        ]
        .spacing(metrics::GAP_TIGHT)
        .into();
        let toggle = |on: bool, change: fn(bool) -> Message| {
            let file = match change(on) {
                Message::Set(change) => crate::app::file_of(change),
                _ => File::Touchpad,
            };
            ui::toggle(on, self.enabled(file, change)).into()
        };
        let tap = toggle(pad.tap_to_click, |on| Message::Set(Change::TapToClick(on)));
        let natural = toggle(pad.natural_scroll, |on| {
            Message::Set(Change::NaturalScroll(on))
        });
        let typing = toggle(pad.disable_while_typing, |on| {
            Message::Set(Change::Typing(on))
        });
        let shown = self.settings.pointer.show_clicks;
        let show_clicks = toggle(shown, |on| Message::Set(Change::ShowClicks(on)));
        // Tap and drag needs tap to click, and drag lock needs both: they wait for them.
        let tap_and_drag = ui::toggle(
            pad.tap_and_drag,
            self.enabled(File::Touchpad, |on| Message::Set(Change::TapAndDrag(on)))
                .filter(|_| pad.tap_to_click),
        )
        .into();
        let drag_lock = ui::toggle(
            pad.drag_lock,
            self.enabled(File::Touchpad, |on| Message::Set(Change::DragLock(on)))
                .filter(|_| pad.tap_to_click && pad.tap_and_drag),
        )
        .into();
        let swipe = [
            (t::SWIPE_NOTHING, SwipeDown::Nothing),
            (t::SWIPE_MINIMIZE, SwipeDown::Minimize),
        ]
        .map(|(label, what)| {
            let choose = self.message(Change::SwipeDown(what));
            (label, pad.swipe_down == what, choose)
        });
        let mut gestures = vec![
            self.row(
                Setting::SwipeDown,
                width,
                t::SWIPE_DOWN_HELP.get(),
                ui::segmented(swipe.to_vec()),
                true,
            ),
            self.row(
                Setting::TapAndDrag,
                width,
                t::TAP_AND_DRAG_HELP.get(),
                tap_and_drag,
                false,
            ),
            self.row(
                Setting::DragLock,
                width,
                t::DRAG_LOCK_HELP.get(),
                drag_lock,
                false,
            ),
        ];
        gestures.extend(
            t::FIXED_GESTURES
                .iter()
                .map(|(fingers, action)| super::keyboard::line(fingers.get(), action.get())),
        );
        let pointer = &self.settings.pointer;
        let size = pointer.cursor_size.unwrap_or_else(session_cursor_size);
        let cursor_size = ui::slider(
            crate::app::cursor_share(size),
            self.enabled(File::Pointer, |v| Message::Set(Change::CursorSize(v))),
        );
        let mut themes: Vec<CursorChoice> = std::iter::once(CursorChoice(None))
            .chain(
                installed_cursor_themes()
                    .iter()
                    .map(|name| CursorChoice(Some(crate::app::intern_name(name)))),
            )
            .collect();
        let chosen = CursorChoice(pointer.cursor_theme.as_deref().map(crate::app::intern_name));
        // A theme named in the file but not installed (any more) stays shown as chosen.
        if !themes.contains(&chosen) {
            themes.push(chosen);
        }
        let cursor_theme: Element<'_, Message> = match self.can_change(File::Pointer) {
            true => self.dropdown(
                themes,
                Some(chosen),
                |choice| Message::Set(Change::CursorTheme(choice.0)),
                cr::DELAY_WIDTH,
            ),
            false => ui::description(chosen.to_string()).into(),
        };
        let speed = ui::slider(
            self.speed(),
            self.enabled(File::Touchpad, |v| Message::Set(Change::Speed(v))),
        );
        vec![
            self.card(
                Some(t::CLICKS.get()),
                vec![
                    self.row(
                        Setting::RightClick,
                        width,
                        t::RIGHT_CLICK_HELP.get(),
                        clicks,
                        true,
                    ),
                    self.row(
                        Setting::TapToClick,
                        width,
                        t::TAP_TO_CLICK_HELP.get(),
                        tap,
                        false,
                    ),
                ],
            ),
            self.card(
                Some(t::SCROLL_AND_SPEED.get()),
                vec![
                    self.row(
                        Setting::NaturalScroll,
                        width,
                        t::NATURAL_SCROLL_HELP.get(),
                        natural,
                        false,
                    ),
                    self.row(Setting::Speed, width, t::SPEED_HELP.get(), speed, true),
                    self.row(Setting::Typing, width, t::TYPING_HELP.get(), typing, false),
                ],
            ),
            self.card(Some(t::GESTURES.get()), gestures),
            self.card(
                Some(t::POINTER.get()),
                vec![
                    self.row(
                        Setting::ShowClicks,
                        width,
                        t::SHOW_CLICKS_HELP.get(),
                        show_clicks,
                        false,
                    ),
                    // Lot PZ-09: its size and theme.
                    self.row(
                        Setting::CursorSize,
                        width,
                        t::CURSOR_SIZE_HELP.get(),
                        cursor_size,
                        true,
                    ),
                    self.row(
                        Setting::CursorTheme,
                        width,
                        t::CURSOR_THEME_HELP.get(),
                        cursor_theme,
                        false,
                    ),
                ],
            ),
        ]
    }
}

/// A cursor theme in the dropdown: SherlockOS's (`None`) or an installed one (lot PZ-09).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CursorChoice(pub Option<&'static str>);

impl std::fmt::Display for CursorChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0.unwrap_or(t::CURSOR_THEME_HOUSE.get()))
    }
}

/// The cursor themes installed, read once (`desktop_config::pointer::installed_themes`).
fn installed_cursor_themes() -> &'static [String] {
    static FOUND: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    FOUND.get_or_init(|| {
        let dirs = desktop_config::pointer::icon_dirs(|key| std::env::var_os(key));
        desktop_config::pointer::installed_themes(&dirs)
    })
}

/// The session's pointer size, `XCURSOR_SIZE`, 24 by default: what the slider shows while
/// `pointer.conf` names none.
fn session_cursor_size() -> u32 {
    let (low, high) = desktop_config::pointer::CURSOR_SIZES;
    std::env::var("XCURSOR_SIZE")
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .map_or(low, |n: u32| n.clamp(low, high))
}
