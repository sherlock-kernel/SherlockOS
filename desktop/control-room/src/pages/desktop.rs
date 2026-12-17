//! The « Bureau » page (lot DK-04): the files of the desktop folder on the wallpaper, their
//! size and their names', their order and the grid, previews and hidden files, and the places
//! shown beside them (the home folder, the trash, the external disks, the servers). All in
//! `desktop.conf`, which the desktop follows live; it writes « Ranger par » there too, from its
//! own menu, as the Finder's View Options and its desktop share one setting.

use desktop_config::desktop::{Arrange, HotCorner};
use iced::Element;
use sherlock_ui::component as ui;
use sherlock_ui::control_room::{self as cr, texts as t};
use sherlock_ui::desktop::text as desktop;

use crate::app::{App, Change, Message};
use crate::search::Setting;
use crate::settings::File;

/// An order of « Ranger les icônes par », or none: each icon where it was put.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArrangeChoice(pub Option<Arrange>);

impl ArrangeChoice {
    pub const ALL: [Self; 5] = [
        Self(None),
        Self(Some(Arrange::Name)),
        Self(Some(Arrange::Kind)),
        Self(Some(Arrange::Date)),
        Self(Some(Arrange::Size)),
    ];
}

impl std::fmt::Display for ArrangeChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The words of the desktop's own menu.
        f.write_str(match self.0 {
            None => t::DESKTOP_ARRANGE_NONE.get(),
            Some(Arrange::Name) => desktop::ARRANGE_NAME.get(),
            Some(Arrange::Kind) => desktop::ARRANGE_KIND.get(),
            Some(Arrange::Date) => desktop::ARRANGE_DATE.get(),
            Some(Arrange::Size) => desktop::ARRANGE_SIZE.get(),
        })
    }
}

/// A corner in the menu, by its words (lot DK-06).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CornerChoice(pub HotCorner);

impl std::fmt::Display for CornerChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self.0 {
            HotCorner::None => t::DESKTOP_CORNER_NONE.get(),
            HotCorner::TopLeft => t::DESKTOP_CORNER_TOP_LEFT.get(),
            HotCorner::TopRight => t::DESKTOP_CORNER_TOP_RIGHT.get(),
            HotCorner::BottomLeft => t::DESKTOP_CORNER_BOTTOM_LEFT.get(),
            HotCorner::BottomRight => t::DESKTOP_CORNER_BOTTOM_RIGHT.get(),
        })
    }
}

impl App {
    pub(crate) fn desktop_page(&self, width: f32) -> Vec<Element<'_, Message>> {
        let config = self.settings.desktop;
        let can = self.can_change(File::Desktop);
        // Everything but the main switch means nothing while the icons are hidden.
        let shown = can && config.icons;
        let switch = |on: bool, change: fn(bool) -> Message| -> Element<'_, Message> {
            ui::toggle(on, shown.then_some(change)).into()
        };
        let icons = ui::toggle(
            config.icons,
            self.enabled(File::Desktop, |on| Message::Set(Change::DesktopIcons(on))),
        );
        let main = vec![self.row(
            Setting::DesktopIcons,
            width,
            t::DESKTOP_ICONS_HELP.get(),
            icons.into(),
            false,
        )];
        let icon_size = ui::slider(
            self.desktop_icon_size(),
            shown.then_some(|v| Message::Set(Change::DesktopIconSize(v))),
        );
        let label_size = ui::slider(
            self.desktop_label_size(),
            shown.then_some(|v| Message::Set(Change::DesktopLabelSize(v))),
        );
        let sizes = vec![
            self.row(
                Setting::DesktopIconSize,
                width,
                t::DESKTOP_ICON_SIZE_HELP.get(),
                icon_size,
                true,
            ),
            self.row(
                Setting::DesktopLabelSize,
                width,
                t::DESKTOP_LABEL_SIZE_HELP.get(),
                label_size,
                true,
            ),
            self.row(
                Setting::DesktopPreviews,
                width,
                t::DESKTOP_PREVIEWS_HELP.get(),
                switch(config.previews, |on| {
                    Message::Set(Change::DesktopPreviews(on))
                }),
                false,
            ),
        ];
        let arrange: Element<'_, Message> = match shown {
            true => self.dropdown(
                ArrangeChoice::ALL.to_vec(),
                Some(ArrangeChoice(config.arrange)),
                |choice| Message::Set(Change::DesktopArrange(choice.0)),
                cr::DELAY_WIDTH,
            ),
            false => ui::description(ArrangeChoice(config.arrange).to_string()).into(),
        };
        let layout = vec![
            self.row(
                Setting::DesktopArrange,
                width,
                t::DESKTOP_ARRANGE_HELP.get(),
                arrange,
                false,
            ),
            self.row(
                Setting::DesktopSnap,
                width,
                t::DESKTOP_SNAP_HELP.get(),
                switch(config.snap, |on| Message::Set(Change::DesktopSnap(on))),
                false,
            ),
            self.row(
                Setting::DesktopHidden,
                width,
                t::DESKTOP_HIDDEN_HELP.get(),
                switch(config.hidden, |on| Message::Set(Change::DesktopHidden(on))),
                false,
            ),
        ];
        let items = vec![
            self.row(
                Setting::DesktopHome,
                width,
                t::DESKTOP_HOME_HELP.get(),
                switch(config.home, |on| Message::Set(Change::DesktopHome(on))),
                false,
            ),
            self.row(
                Setting::DesktopTrash,
                width,
                t::DESKTOP_TRASH_HELP.get(),
                switch(config.trash, |on| Message::Set(Change::DesktopTrash(on))),
                false,
            ),
            self.row(
                Setting::DesktopDisks,
                width,
                t::DESKTOP_DISKS_HELP.get(),
                switch(config.disks, |on| Message::Set(Change::DesktopDisks(on))),
                false,
            ),
            self.row(
                Setting::DesktopServers,
                width,
                t::DESKTOP_SERVERS_HELP.get(),
                switch(config.servers, |on| {
                    Message::Set(Change::DesktopServers(on))
                }),
                false,
            ),
        ];
        // What lands on the desktop (lot DK-05): AirDrop and the downloads whether the icons
        // show or not, the mark with them.
        let land = |on: bool, change: fn(bool) -> Message| -> Element<'_, Message> {
            ui::toggle(on, can.then_some(change)).into()
        };
        let arrivals = vec![
            self.row(
                Setting::DesktopAirdrop,
                width,
                t::DESKTOP_AIRDROP_HELP.get(),
                land(config.airdrop_on_desktop, |on| {
                    Message::Set(Change::DesktopAirdrop(on))
                }),
                false,
            ),
            self.row(
                Setting::DesktopDownloads,
                width,
                t::DESKTOP_DOWNLOADS_HELP.get(),
                land(config.downloads_on_desktop, |on| {
                    Message::Set(Change::DesktopDownloads(on))
                }),
                false,
            ),
            self.row(
                Setting::DesktopMarkNew,
                width,
                t::DESKTOP_MARK_NEW_HELP.get(),
                switch(config.mark_new, |on| {
                    Message::Set(Change::DesktopMarkNew(on))
                }),
                false,
            ),
        ];
        // « Afficher le bureau » (lot DK-06): the windows aside whether the icons show or not.
        let corner: Element<'_, Message> = match can {
            true => self.dropdown(
                HotCorner::ALL.map(CornerChoice).to_vec(),
                Some(CornerChoice(config.corner)),
                |choice| Message::Set(Change::DesktopHotCorner(choice.0)),
                cr::DELAY_WIDTH,
            ),
            false => ui::description(CornerChoice(config.corner).to_string()).into(),
        };
        let show = vec![self.row(
            Setting::DesktopHotCorner,
            width,
            t::DESKTOP_HOT_CORNER_HELP.get(),
            corner,
            false,
        )];
        vec![
            self.card(None, main),
            self.card(Some(t::DESKTOP_ICONS_CARD.get()), sizes),
            self.card(Some(t::DESKTOP_LAYOUT_CARD.get()), layout),
            self.card(Some(t::DESKTOP_ITEMS_CARD.get()), items),
            self.card(Some(t::DESKTOP_ARRIVALS_CARD.get()), arrivals),
            self.card(Some(t::DESKTOP_SHOW_CARD.get()), show),
        ]
    }
}
