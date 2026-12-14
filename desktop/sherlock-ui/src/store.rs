//! Supplies, the store (ADR 0065, lot ST-04): its sizes, styles and texts. No board of its own
//! (the author's answer 6): the window follows the Labo board (`docs/design/planches/Labo.dc.html`)
//! for its title bar, its sections on the left and its cards, and the settings' board
//! (`Reglages.dc.html`) for the search field over the sections. See `docs/store.md`.

use crate::i18n::Tr;

/// Default size of the window.
pub const WINDOW: (f32, f32) = (1180.0, 720.0);
/// The column on the left: its width, its padding (vertical, horizontal), the gap under the
/// search field and before « Installées ».
pub const SIDEBAR_WIDTH: f32 = 232.0;
pub const SIDEBAR_PADDING: (f32, f32) = (12.0, 10.0);
pub const SEARCH_GAP: f32 = 10.0;
pub const SECTION_GAP: f32 = 14.0;
/// The page: its padding (vertical, horizontal), and the gap under its title.
pub const PAGE_PADDING: (f32, f32) = (22.0, 24.0);
pub const PAGE_GAP: f32 = 20.0;
/// The cards of the applications, as the board's tools: the narrowest a card gets before the
/// grid drops a column, their height, padding, radius and gap; the icon and the gaps inside.
pub const CARD_MIN_WIDTH: f32 = 250.0;
pub const CARD_HEIGHT: f32 = 96.0;
pub const CARD_PADDING: f32 = 14.0;
pub const CARD_RADIUS: f32 = 12.0;
pub const CARD_GAP: f32 = 12.0;
pub const CARD_ICON: f32 = 48.0;
pub const CARD_ICON_GAP: f32 = 12.0;
pub const CARD_LINE_GAP: f32 = 2.0;
/// The most columns of the grid.
pub const MAX_COLUMNS: usize = 4;
/// The tiles of the categories on « Découvrir ».
pub const TILE_MIN_WIDTH: f32 = 200.0;
pub const TILE_HEIGHT: f32 = 88.0;
/// An application without an icon shows its initial, this share of the icon's side.
pub const LETTER_RATIO: f32 = 0.42;
pub const INITIAL_RADIUS: f32 = 12.0;
/// Cards drawn at first, and added by each « Afficher plus »: Flathub and Arch hold thousands.
pub const PAGE: usize = 48;
/// The widest a notice grows.
pub const NOTICE_MAX_WIDTH: f32 = 560.0;
/// The sheet (lot ST-05): its icon, the widest its text grows, its screenshots' height and how
/// many share a row, the gaps between its parts, the width of a detail's label.
pub const SHEET_ICON: f32 = 64.0;
/// The cards of each part of « Découvrir »: put forward, latest released (lot ST-06b).
pub const FEATURED: usize = 8;
/// The height of a module's tile.
pub const MODULE_HEIGHT: f32 = 132.0;
/// The icon of a row of « Installées » (lot ST-06).
pub const ROW_ICON: f32 = 36.0;
pub const SHEET_MAX_WIDTH: f32 = 880.0;
pub const SHOT_HEIGHT: f32 = 220.0;
pub const SHOTS_PER_ROW: usize = 2;
pub const SHEET_GAP: f32 = 18.0;
pub const DETAIL_LABEL_WIDTH: f32 = 180.0;

/// The texts of the store (`store.ftl`).
pub mod text {
    use super::Tr;

    pub const APP_NAME: Tr = Tr("store-name");
    pub const TAGLINE: Tr = Tr("store-tagline");
    pub const MINIMIZE: Tr = Tr("store-minimize");
    pub const MAXIMIZE: Tr = Tr("store-maximize");
    pub const CLOSE: Tr = Tr("store-close");
    pub const SEARCH: Tr = Tr("store-search");
    pub const DISCOVER: Tr = Tr("store-discover");
    pub const DISCOVER_LINE: Tr = Tr("store-discover-line");
    pub const CATEGORIES: Tr = Tr("store-categories");
    pub const INSTALLED: Tr = Tr("store-installed");
    pub const INSTALLED_LINE: Tr = Tr("store-installed-line");
    pub const NOTHING_INSTALLED: Tr = Tr("store-nothing-installed");
    pub const UPDATES: Tr = Tr("store-updates");
    pub const UPDATES_LINE: Tr = Tr("store-updates-line");
    pub const UPDATES_NOTICE_LINE: Tr = Tr("store-updates-notice-line");
    pub const OPEN_CONTROL_ROOM: Tr = Tr("store-open-control-room");
    pub const OPEN_FAILED: Tr = Tr("store-open-failed");
    pub const LOADING: Tr = Tr("store-loading");
    pub const EMPTY: Tr = Tr("store-empty");
    pub const EMPTY_LINE: Tr = Tr("store-empty-line");
    pub const TRUNCATED: Tr = Tr("store-truncated");
    pub const MORE: Tr = Tr("store-more");
    pub const INSTALLED_MARK: Tr = Tr("store-installed-mark");
    pub const SOURCE_SHERLOCKOS: Tr = Tr("store-source-sherlockos");
    pub const SOURCE_ARCH: Tr = Tr("store-source-arch");
    pub const SOURCE_FLATHUB: Tr = Tr("store-source-flathub");
    pub const BACK: Tr = Tr("store-back");
    pub const VERIFIED: Tr = Tr("store-verified");
    pub const END_OF_LIFE: Tr = Tr("store-end-of-life");
    pub const FROM_SHERLOCKOS: Tr = Tr("store-from-sherlockos");
    pub const FROM_ARCH: Tr = Tr("store-from-arch");
    pub const FROM_FLATHUB: Tr = Tr("store-from-flathub");
    pub const FOR_YOU_ONLY: Tr = Tr("store-for-you-only");
    pub const SOURCE: Tr = Tr("store-source");
    pub const LICENCE: Tr = Tr("store-licence");
    pub const PROPRIETARY: Tr = Tr("store-proprietary");
    pub const LICENCE_UNKNOWN: Tr = Tr("store-licence-unknown");
    pub const DEVELOPER: Tr = Tr("store-developer");
    pub const HOMEPAGE: Tr = Tr("store-homepage");
    pub const DETAILS: Tr = Tr("store-details");
    pub const DESCRIPTION_NONE: Tr = Tr("store-description-none");
    pub const SCREENSHOTS: Tr = Tr("store-screenshots");
    pub const SCREENSHOTS_LOAD: Tr = Tr("store-screenshots-load");
    pub const SCREENSHOTS_HELP: Tr = Tr("store-screenshots-help");
    pub const SCREENSHOTS_LOADING: Tr = Tr("store-screenshots-loading");
    pub const SCREENSHOTS_FAILED: Tr = Tr("store-screenshots-failed");
    pub const SCREENSHOTS_OFF: Tr = Tr("store-screenshots-off");
    pub const SANDBOX: Tr = Tr("store-sandbox");
    pub const SANDBOX_READING: Tr = Tr("store-sandbox-reading");
    pub const SANDBOX_UNKNOWN: Tr = Tr("store-sandbox-unknown");
    pub const SANDBOX_NETWORK: Tr = Tr("store-sandbox-network");
    pub const SANDBOX_NO_NETWORK: Tr = Tr("store-sandbox-no-network");
    pub const SANDBOX_HOST: Tr = Tr("store-sandbox-host");
    pub const SANDBOX_HOME: Tr = Tr("store-sandbox-home");
    pub const SANDBOX_NO_FILES: Tr = Tr("store-sandbox-no-files");
    pub const SANDBOX_DEVICES: Tr = Tr("store-sandbox-devices");
    pub const SANDBOX_SOUND: Tr = Tr("store-sandbox-sound");
    pub const FOLDER_DOWNLOAD: Tr = Tr("store-folder-download");
    pub const FOLDER_MUSIC: Tr = Tr("store-folder-music");
    pub const FOLDER_PICTURES: Tr = Tr("store-folder-pictures");
    pub const FOLDER_VIDEOS: Tr = Tr("store-folder-videos");
    pub const FOLDER_DOCUMENTS: Tr = Tr("store-folder-documents");
    pub const FOLDER_DESKTOP: Tr = Tr("store-folder-desktop");

    pub const INSTALL: Tr = Tr("store-install");
    pub const REMOVE: Tr = Tr("store-remove");
    pub const CANCEL: Tr = Tr("store-cancel");
    pub const VERSION: Tr = Tr("store-version");
    pub const SIZE: Tr = Tr("store-size");
    pub const PLANNING: Tr = Tr("store-planning");
    pub const PLAN_ADDED: Tr = Tr("store-plan-added");
    pub const PLAN_REMOVED: Tr = Tr("store-plan-removed");
    pub const PLAN_KEPT: Tr = Tr("store-plan-kept");
    pub const PLAN_CACHED: Tr = Tr("store-plan-cached");
    pub const KEPT_HOME: Tr = Tr("store-kept-home");
    pub const PASSWORD: Tr = Tr("store-password");
    pub const OFFLINE: Tr = Tr("store-offline");
    pub const ALREADY_INSTALLED: Tr = Tr("store-already-installed");
    pub const NOT_INSTALLED: Tr = Tr("store-not-installed");
    pub const REFUSED_SHERLOCKOS: Tr = Tr("store-refused-sherlockos");
    pub const REFUSED_PROTECTED: Tr = Tr("store-refused-protected");
    pub const REFUSED_OUTDATED: Tr = Tr("store-refused-outdated");
    pub const REFUSED_UNKNOWN: Tr = Tr("store-refused-unknown");
    pub const PLAN_DATABASES: Tr = Tr("store-plan-databases");
    pub const PLAN_FAILED: Tr = Tr("store-plan-failed");
    pub const WAITING_PASSWORD: Tr = Tr("store-waiting-password");
    pub const STEP_CHECK: Tr = Tr("store-step-check");
    pub const STEP_INSTALL: Tr = Tr("store-step-install");
    pub const STEP_REMOVE: Tr = Tr("store-step-remove");
    pub const STEP_FLATPAK: Tr = Tr("store-step-flatpak");
    pub const STEP_STARTING: Tr = Tr("store-step-starting");
    pub const CLOSING_IS_FINE: Tr = Tr("store-closing-is-fine");
    pub const DONE_ADD: Tr = Tr("store-done-add");
    pub const DONE_REMOVE: Tr = Tr("store-done-remove");
    pub const DENIED: Tr = Tr("store-denied");
    pub const NOT_STARTED: Tr = Tr("store-not-started");
    pub const LOST: Tr = Tr("store-lost");
    pub const FAILED_BUSY: Tr = Tr("store-failed-busy");
    pub const FAILED_REFUSED: Tr = Tr("store-failed-refused");
    pub const FAILED_SNAPSHOT: Tr = Tr("store-failed-snapshot");
    pub const FAILED_PACMAN_NO_SNAPSHOT: Tr = Tr("store-failed-pacman-no-snapshot");
    pub const FAILED_FLATHUB: Tr = Tr("store-failed-flathub");
    pub const FAILED_COMMIT: Tr = Tr("store-failed-commit");
    pub const FAILED_REMOVAL: Tr = Tr("store-failed-removal");
    pub const FAILED_STOPPED: Tr = Tr("store-failed-stopped");
    pub const DATA_KEPT: Tr = Tr("store-data-kept");

    /// « 233 Mo à télécharger, 1,1 Go sur le disque ».
    pub fn size_add(download: &str, disk: &str) -> String {
        crate::t!("store-size-add", download = download, disk = disk)
    }

    pub fn size_remove(size: &str) -> String {
        crate::t!("store-size-remove", size = size)
    }

    pub fn plan_total_add(download: &str, disk: &str) -> String {
        crate::t!("store-plan-total-add", download = download, disk = disk)
    }

    pub fn plan_total_remove(size: &str) -> String {
        crate::t!("store-plan-total-remove", size = size)
    }

    /// « Ses données, dans ~/.var/app/<id>. »
    pub fn kept_data(folder: &str) -> String {
        crate::t!("store-kept-data", folder = folder)
    }

    pub fn delete_data(size: &str) -> String {
        crate::t!("store-delete-data", size = size)
    }

    pub fn refused_module(module: &str) -> String {
        crate::t!("store-refused-module", module = module)
    }

    pub fn refused_required(names: &str) -> String {
        crate::t!("store-refused-required", names = names)
    }

    pub fn failed_pacman(snapshot: u32) -> String {
        crate::t!("store-failed-pacman", snapshot = snapshot)
    }

    pub const INSTALLED_ARCH: Tr = Tr("store-installed-arch");
    pub const INSTALLED_FLATHUB: Tr = Tr("store-installed-flathub");
    pub const INSTALLED_USER: Tr = Tr("store-installed-user");
    pub const INSTALLED_SHERLOCKOS: Tr = Tr("store-installed-sherlockos");
    pub const UPDATES_UP_TO_DATE: Tr = Tr("store-updates-up-to-date");
    pub const UPDATES_READY: Tr = Tr("store-updates-ready");
    pub const UPDATES_RESTART: Tr = Tr("store-updates-restart");
    pub const UPDATES_PROBLEM: Tr = Tr("store-updates-problem");
    pub const UPDATES_NEVER: Tr = Tr("store-updates-never");
    pub const UPDATES_APPS: Tr = Tr("store-updates-apps");
    pub const UPDATES_FLATHUB: Tr = Tr("store-updates-flathub");
    pub const UPDATES_FLATHUB_NONE: Tr = Tr("store-updates-flathub-none");
    pub const UPDATES_FLATHUB_OFFLINE: Tr = Tr("store-updates-flathub-offline");
    pub const UPDATES_FLATHUB_FAILED: Tr = Tr("store-updates-flathub-failed");
    pub const UPDATES_READING: Tr = Tr("store-updates-reading");
    pub const OFFLINE_BANNER: Tr = Tr("store-offline-banner");
    pub const SCREENSHOTS_OFFLINE: Tr = Tr("store-screenshots-offline");

    /// « 12 mises à jour attendent. »
    pub fn updates_waiting(count: u32) -> String {
        crate::t!("store-updates-waiting", count = count)
    }

    pub fn flathub_age(days: u64) -> String {
        crate::t!("store-flathub-age", days = days)
    }

    pub const FEATURED: Tr = Tr("store-featured");
    pub const RECENT: Tr = Tr("store-recent");
    pub const MODULES: Tr = Tr("store-modules");
    pub const MODULE_INSTALLED: Tr = Tr("store-module-installed");
    pub const MODULE_ADD: Tr = Tr("store-module-add");

    /// « Ces dossiers : Musique, Images ».
    pub fn sandbox_folders(folders: &str) -> String {
        crate::t!("store-sandbox-folders", folders = folders)
    }

    /// « 12 applications ».
    pub fn count(count: usize) -> String {
        crate::t!("store-count", count = count)
    }

    /// The title of a search's results.
    pub fn results(query: &str) -> String {
        crate::t!("store-results", query = query)
    }

    pub fn no_result(query: &str) -> String {
        crate::t!("store-no-result", query = query)
    }
}

#[cfg(feature = "iced")]
pub use styles::*;

#[cfg(feature = "iced")]
mod styles {
    use iced::widget::{button, container};
    use iced::{Background, Theme, border};

    use crate::{metrics, theme};

    /// An application's card: the board's, the card's ground and edge.
    pub fn card(theme: &Theme) -> container::Style {
        let p = theme::palette(theme);
        container::Style {
            background: Some(Background::Color(p.card.into())),
            border: border::width(metrics::BORDER_WIDTH)
                .color(p.card_border)
                .rounded(super::CARD_RADIUS),
            text_color: Some(p.text_primary.into()),
            ..container::Style::default()
        }
    }

    /// A category's tile on « Découvrir »: a card whose edge stands out under the pointer.
    pub fn tile(theme: &Theme, status: button::Status) -> button::Style {
        let p = theme::palette(theme);
        let edge = match status {
            button::Status::Hovered | button::Status::Pressed => p.secondary_border,
            _ => p.card_border,
        };
        button::Style {
            background: Some(Background::Color(p.card.into())),
            text_color: p.text_primary.into(),
            border: border::width(metrics::BORDER_WIDTH)
                .color(edge)
                .rounded(super::CARD_RADIUS),
            ..button::Style::default()
        }
    }

    /// The ground of an initial, in place of a missing icon.
    pub fn initial(theme: &Theme) -> container::Style {
        let p = theme::palette(theme);
        container::Style {
            background: Some(Background::Color(p.chip.into())),
            border: border::rounded(super::INITIAL_RADIUS),
            ..container::Style::default()
        }
    }

    /// The hairline between the sections and the page.
    pub fn divider(theme: &Theme) -> container::Style {
        let p = theme::palette(theme);
        container::Style {
            background: Some(Background::Color(p.divider.into())),
            ..container::Style::default()
        }
    }
}
