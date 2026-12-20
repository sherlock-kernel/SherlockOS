//! iCloud in Evidence (lot IC-07): the sidebar's section, the card while no Apple account is
//! signed in, the banner while iCloud is out of reach, the state beside each file's name. Photos
//! iCloud (lot IC-09): its place under iCloud Drive, its card, the banner while iCloud prepares
//! or loads the library.

use iced::widget::{Column, column, container, row, space, text};
use iced::{Alignment, Element, Length};
use sherlock_ui::component as ui;
use sherlock_ui::evidence as look;
use sherlock_ui::icon::Icon;
use sherlock_ui::texts::evidence as t;
use sherlock_ui::{color, metrics, typography};

use crate::app::{App, Command, Location, Message};
use crate::icloud::{FileState, Standing};
use crate::listing::Entry;

/// The state of an item of iCloud Drive beside its name, as the Finder shows it: a cloud while
/// it is in iCloud only, an arrow while it goes up, nothing once it is here.
pub(crate) fn cloud_mark<'a>(entry: &Entry) -> Option<Element<'a, Message>> {
    let p = color::palette();
    let (glyph, tint) = match entry.cloud? {
        FileState::Cloud => (Icon::Cloud, p.text_tertiary),
        FileState::Downloading => (Icon::Spinner, p.accent_text),
        FileState::WaitingUpload => (Icon::ArrowUp, p.text_tertiary),
        FileState::Uploading => (Icon::ArrowUp, p.accent_text),
        FileState::Error => (Icon::Cloud, p.salmon_text),
        FileState::Local | FileState::Kept => return None,
    };
    Some(ui::icon(glyph, metrics::ICON_SIZE_SMALL, tint).into())
}

impl App {
    /// The sidebar's « iCloud » (lot IC-07), after the favourites as in the Finder: « iCloud
    /// Drive » and « Photos iCloud » (lot IC-09), always there; without an account each opens
    /// the card that signs in.
    pub(crate) fn icloud_section<'a>(&'a self, nav: Column<'a, Message>) -> Column<'a, Message> {
        let Some(root) = crate::icloud::root().filter(|_| self.icloud_section) else {
            return nav;
        };
        let photos = self.in_photos();
        let active = self.in_icloud() && !photos;
        // Offline, its icon says so; the files waiting to be sent are counted beside it.
        let glyph = match self.icloud.standing {
            Standing::Offline => Icon::NetworkOff,
            _ => Icon::Cloud,
        };
        let detail = (self.icloud.standing.signed_in() && self.icloud.pending > 0)
            .then(|| self.icloud.pending.to_string());
        let item = ui::nav_item(
            glyph,
            t::ICLOUD_DRIVE,
            detail,
            active,
            Some(Message::OpenPlace(Location::Folder(root))),
        );
        let mut nav = nav.push(ui::nav_section(t::ICLOUD.get())).push(item);
        if let Some(library) = crate::icloud::photos_root() {
            nav = nav.push(ui::nav_item(
                Icon::Photos,
                t::ICLOUD_PHOTOS,
                None,
                photos,
                Some(Message::OpenPlace(Location::Folder(library))),
            ));
        }
        nav
    }

    /// Whether the folder shown is iCloud Drive while no account is signed in: the card
    /// takes the listing's place.
    pub(crate) fn icloud_card_shown(&self) -> bool {
        self.in_icloud() && !self.icloud.standing.signed_in()
    }

    /// No Apple account: what iCloud Drive in Evidence is, and the way to it, Control Room's
    /// « Compte Apple ».
    pub(crate) fn icloud_card(&self) -> Element<'_, Message> {
        let p = color::palette();
        let mark = match self.in_photos() {
            true => Icon::Photos,
            false => Icon::Cloud,
        };
        let square = container(ui::icon(mark, 28.0, p.accent_text))
            .center(look::SERVERS_EMPTY_MARK)
            .style(look::server_mark(p.accent_text));
        let signing = self.icloud.standing == Standing::SigningIn;
        let photos = self.in_photos();
        let (line, button) = match (signing, photos) {
            (true, _) => (t::ICLOUD_CARD_SIGNING, t::ICLOUD_OPEN_SETTINGS),
            (false, true) => (t::ICLOUD_PHOTOS_CARD_LINE, t::ICLOUD_CARD_SIGN_IN),
            (false, false) => (t::ICLOUD_CARD_LINE, t::ICLOUD_CARD_SIGN_IN),
        };
        let title = match photos {
            true => t::ICLOUD_PHOTOS_CARD_TITLE,
            false => t::ICLOUD_CARD_TITLE,
        };
        let content = column![
            square,
            ui::title(title.get()),
            container(ui::description(line).align_x(Alignment::Center))
                .max_width(look::SERVERS_EMPTY_WIDTH),
            ui::primary_button(button.get(), Some(Message::Run(Command::ICloudAccount))),
        ]
        .spacing(metrics::GAP_ROW)
        .align_x(Alignment::Center);
        container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .center(Length::Fill)
            .into()
    }

    /// Whether the banner shows above the listing: in iCloud Drive or Photos iCloud, while
    /// Apple is out of reach, the session ended, or iCloud refuses; in Photos iCloud, while
    /// iCloud prepares the library or its first walk is under way.
    pub(crate) fn icloud_banner_shown(&self) -> bool {
        self.in_icloud()
            && (matches!(
                self.icloud.standing,
                Standing::Offline | Standing::NeedsPassword | Standing::Blocked
            ) || self.photos_waiting())
    }

    /// In Photos iCloud, signed in, while the library is not all there yet.
    fn photos_waiting(&self) -> bool {
        self.in_photos()
            && self.icloud.standing.signed_in()
            && self.photos_library != crate::icloud::Library::Ready
    }

    /// Height of the banner, when it shows.
    pub(crate) fn icloud_banner_height(&self) -> f32 {
        match self.icloud_banner_shown() {
            true => look::FILTER_BAR_HEIGHT + metrics::BORDER_WIDTH,
            false => 0.0,
        }
    }

    /// The banner: what happens, and the way out when there is one.
    pub(crate) fn icloud_banner(&self) -> Element<'_, Message> {
        if !self.icloud_banner_shown() {
            return space().height(0).into();
        }
        let p = color::palette();
        let (glyph, words, button) = match self.icloud.standing {
            Standing::NeedsPassword => (
                Icon::Person,
                t::ICLOUD_NEEDS_PASSWORD.get().to_owned(),
                Some(t::ICLOUD_SIGN_IN_AGAIN.get()),
            ),
            Standing::Blocked => (
                Icon::Lock,
                t::ICLOUD_BLOCKED.get().to_owned(),
                Some(t::ICLOUD_WHY.get()),
            ),
            Standing::Offline if self.in_photos() => (
                Icon::NetworkOff,
                t::ICLOUD_PHOTOS_OFFLINE.get().to_owned(),
                None,
            ),
            _ if self.photos_waiting() => match self.photos_library {
                crate::icloud::Library::Loading { done, total } => {
                    let region = sherlock_ui::i18n::Region::current();
                    let count = |n: u64| region.number(n as f64, 0);
                    (
                        Icon::Spinner,
                        t::icloud_photos_loading(&count(done), &count(total)),
                        None,
                    )
                }
                _ => (
                    Icon::Photos,
                    sherlock_ui::icloud::ERROR_INDEXING.get().to_owned(),
                    None,
                ),
            },
            _ => {
                let mut words = t::ICLOUD_OFFLINE.get().to_owned();
                if self.icloud.pending > 0 {
                    words = format!("{words} {}.", t::icloud_pending(self.icloud.pending));
                }
                (Icon::NetworkOff, words, None)
            }
        };
        let mut line = row![
            ui::icon(glyph, metrics::ICON_SIZE_SMALL, p.text_secondary),
            text(words)
                .size(typography::small_size())
                .color(p.text_secondary)
                .wrapping(text::Wrapping::None),
            space().width(Length::Fill),
        ]
        .spacing(metrics::GAP_ICON)
        .align_y(Alignment::Center);
        if let Some(label) = button {
            line = line.push(ui::secondary_button(
                label,
                Some(Message::Run(Command::ICloudAccount)),
            ));
        }
        column![
            container(line)
                .height(look::FILTER_BAR_HEIGHT)
                .padding([0.0, metrics::TOOLBAR_PADDING])
                .align_y(Alignment::Center)
                .clip(true),
            ui::divider(),
        ]
        .into()
    }
}
