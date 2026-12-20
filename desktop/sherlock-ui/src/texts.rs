//! Interface texts and their formatting: dates, sizes, item counts. The shared formats are
//! translated (`locales/<lang>/common.ftl`, ADR 0047); the modules below are moved to the
//! translations program by program, and stay in French until then. Programs write no
//! interface text in their code: they take it from here. The `evidence` module holds the texts
//! of Evidence, the file manager; the launcher and Sherlock will reuse them to talk about files.

/// A local date and time, already converted by the program (time zone included).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalTime {
    pub year: i32,
    /// From 1 to 12.
    pub month: u8,
    /// From 1 to 31.
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl LocalTime {
    /// Days elapsed since 1 January 1970, to compare two calendar dates (Howard Hinnant's
    /// "days from civil" algorithm).
    pub fn days(self) -> i64 {
        let month = i64::from(self.month);
        let year = i64::from(self.year) - i64::from(month <= 2);
        let era = year.div_euclid(400);
        let year_of_era = year - era * 400;
        let day_of_year =
            (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(self.day) - 1;
        let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
        era * 146_097 + day_of_era - 719_468
    }
}

/// Abbreviated month, in the interface's language: « nov. », "Nov".
fn month(when: LocalTime) -> String {
    crate::t!("common-month-short", month = when.month.clamp(1, 12))
}

/// Short date of a listing: « aujourd'hui, 21:40 », « hier, 18:02 », « 22 nov. », « 3 mars 2025 »
/// for another year; the clock as the region writes it (`i18n::Region`, lot I-01).
pub fn short_date(when: LocalTime, now: LocalTime) -> String {
    let time = crate::i18n::Region::current().clock(when.hour, when.minute);
    match now.days() - when.days() {
        0 => crate::t!("common-today-at", time = time),
        1 => crate::t!("common-yesterday-at", time = time),
        _ if when.year == now.year => {
            crate::t!("common-date-this-year", day = when.day, month = month(when))
        }
        _ => crate::t!(
            "common-date-other-year",
            day = when.day,
            month = month(when),
            year = when.year
        ),
    }
}

/// Full date: « 22 nov. 2026, 18:02 ».
pub fn full_date(when: LocalTime) -> String {
    let time = crate::i18n::Region::current().clock(when.hour, when.minute);
    crate::t!(
        "common-date-full",
        day = when.day,
        month = month(when),
        year = when.year,
        time = time
    )
}

/// Size of a file: « 816 octets », « 48 Ko », « 1,5 Mo ». A kilo is a thousand, as disk
/// datasheets write it; the decimal separator is the region's.
pub fn size(bytes: u64) -> String {
    const KILO: u64 = 1000;
    const MEGA: u64 = KILO * KILO;
    const GIGA: u64 = MEGA * KILO;
    let region = crate::i18n::Region::current();
    let decimal = |unit: u64| {
        let tenths = (bytes * 10 + unit / 2) / unit;
        let digits = usize::from(!tenths.is_multiple_of(10));
        region.number(tenths as f64 / 10.0, digits)
    };
    match bytes {
        b if b < KILO => crate::t!("common-size-bytes", count = b),
        b if b < MEGA => crate::t!(
            "common-size-kilo",
            size = region.number(((b + KILO / 2) / KILO) as f64, 0)
        ),
        b if b < GIGA => crate::t!("common-size-mega", size = decimal(MEGA)),
        _ => crate::t!("common-size-giga", size = decimal(GIGA)),
    }
}

/// Content of a folder: « vide », « 1 élément », « 6 éléments ».
pub fn items(count: usize) -> String {
    crate::t!("common-items", count = count)
}

/// Texts of Evidence, the file manager.
pub mod evidence {
    use crate::i18n::Tr;

    /// Name of the application, in its title bar.
    pub const APP_NAME: Tr = Tr("evidence-app-name");

    /// The tags (lot E-18): their section, and the colours' names until the user changes them.
    pub const TAGS: Tr = Tr("evidence-tags");
    pub const TAG_NAMES: [Tr; 7] = [
        Tr("evidence-tag-rouge"),
        Tr("evidence-tag-orange"),
        Tr("evidence-tag-jaune"),
        Tr("evidence-tag-vert"),
        Tr("evidence-tag-bleu"),
        Tr("evidence-tag-violet"),
        Tr("evidence-tag-gris"),
    ];

    /// Files that kept their tags as they were.
    pub fn tags_refused(n: usize) -> String {
        crate::t!("evidence-tags-refused", count = n)
    }

    // Sidebar places.
    pub const FAVORITES: Tr = Tr("evidence-favorites");
    pub const SYSTEM: Tr = Tr("evidence-system");
    pub const HOME: Tr = Tr("evidence-home");
    pub const DESKTOP: Tr = Tr("evidence-desktop");
    pub const DOCUMENTS: Tr = Tr("evidence-documents");
    pub const DOWNLOADS: Tr = Tr("evidence-downloads");
    pub const PICTURES: Tr = Tr("evidence-pictures");
    pub const MUSIC: Tr = Tr("evidence-music");
    pub const VIDEOS: Tr = Tr("evidence-videos");
    pub const PROJECTS: Tr = Tr("evidence-projects");
    pub const TRASH: Tr = Tr("evidence-trash");
    /// Devices: disks, keys, cards.
    pub const DEVICES: Tr = Tr("evidence-devices");
    /// The file servers of the local network (lot E-07).
    pub const NETWORK: Tr = Tr("evidence-network");
    pub const NETWORK_NO_GIO: Tr = Tr("evidence-network-no-gio");
    pub const NETWORK_CREDENTIALS: Tr = Tr("evidence-network-credentials");
    pub const NETWORK_TIMEOUT: Tr = Tr("evidence-network-timeout");
    pub const NETWORK_NO_FOLDER: Tr = Tr("evidence-network-no-folder");
    /// Under the first servers of a large network: shows the others (lot E-32).
    pub const NETWORK_ALL: Tr = Tr("evidence-network-all");
    /// What is said of a server that was not reached, from what `gio` wrote (lot UX-08): a
    /// sentence of ours for what the line means, a plain one when it means none of the
    /// things we know. The line itself is never shown: it goes to the journal.
    pub fn network_failed(why: &str) -> String {
        // Evidence makes this sentence once per failure: the line is kept here.
        crate::said::keep(why);
        use crate::said::Network;
        Tr(match crate::said::network(why) {
            Some(Network::Unreachable) => "evidence-network-unreachable",
            Some(Network::Refused) => "evidence-network-refused",
            Some(Network::UnknownHost) => "evidence-network-unknown-host",
            Some(Network::TimedOut) => "evidence-network-timeout",
            Some(Network::Denied) => "evidence-network-denied",
            Some(Network::NoShare) => "evidence-network-no-share",
            Some(Network::Unsupported) => "evidence-network-unsupported",
            None => "evidence-network-failed",
        })
        .get()
        .to_owned()
    }
    pub fn connecting(server: &str) -> String {
        crate::t!("evidence-connecting", server = server)
    }
    pub const DISCONNECTED: Tr = Tr("evidence-disconnected");
    /// The sheet that asks a server's name and password (lot E-07b).
    pub fn login_title(server: &str) -> String {
        crate::t!("evidence-login-title", server = server)
    }
    pub const LOGIN_USER: Tr = Tr("evidence-login-user");
    pub const LOGIN_DOMAIN: Tr = Tr("evidence-login-domain");
    pub const LOGIN_PASSWORD: Tr = Tr("evidence-login-password");
    pub const LOGIN_REMEMBER: Tr = Tr("evidence-login-remember");
    pub const LOGIN_CONNECT: Tr = Tr("evidence-login-connect");
    /// Servers reached by address (lot E-33): the sheet « Se connecter à un serveur… », its
    /// fields and its refusals, the server's identity, the sidebar's « Serveurs ».
    pub const CONNECT_SERVER: Tr = Tr("evidence-connect-server");
    pub const CONNECT_TITLE: Tr = Tr("evidence-connect-title");
    pub const CONNECT_HINT: Tr = Tr("evidence-connect-hint");
    pub const CONNECT_ADDRESS: Tr = Tr("evidence-connect-address");
    pub const CONNECT_HOST: Tr = Tr("evidence-connect-host");
    pub const CONNECT_PORT: Tr = Tr("evidence-connect-port");
    pub const CONNECT_FOLDER: Tr = Tr("evidence-connect-folder");
    pub const CONNECT_KEY_HINT: Tr = Tr("evidence-connect-key-hint");
    pub const CONNECT_SAVE: Tr = Tr("evidence-connect-save");
    pub const SERVER_REFUSED: Tr = Tr("evidence-server-refused");
    pub const SERVER_ADDRESS_EMPTY: Tr = Tr("evidence-server-address-empty");
    pub const SERVER_ADDRESS_SCHEME: Tr = Tr("evidence-server-address-scheme");
    pub const SERVER_ADDRESS_HOST: Tr = Tr("evidence-server-address-host");
    pub const SERVER_ADDRESS_PORT: Tr = Tr("evidence-server-address-port");
    pub const SERVER_ADDRESS_USER: Tr = Tr("evidence-server-address-user");
    pub const SERVER_IDENTITY_UNKNOWN: Tr = Tr("evidence-server-identity-unknown");
    pub fn server_identity_key(server: &str, print: &str) -> String {
        crate::t!(
            "evidence-server-identity-key",
            server = server,
            print = print
        )
    }
    pub fn server_identity_certificate(server: &str, why: &str) -> String {
        crate::t!(
            "evidence-server-identity-certificate",
            server = server,
            why = why
        )
    }
    pub const SERVER_IDENTITY_ACCEPT: Tr = Tr("evidence-server-identity-accept");
    pub const SERVERS: Tr = Tr("evidence-servers");
    /// Deleting on a server, which has no trash (lot E-34).
    pub const DELETE_FOR_GOOD_QUESTION: Tr = Tr("evidence-delete-for-good-question");
    pub fn delete_for_good_detail(count: usize) -> String {
        crate::t!("evidence-delete-for-good-detail", count = count)
    }
    pub const DELETE_FOR_GOOD: Tr = Tr("evidence-delete-for-good");
    pub const DELETE_FOR_GOOD_MENU: Tr = Tr("evidence-delete-for-good-menu");
    pub fn deleted(count: usize) -> String {
        crate::t!("evidence-deleted", count = count)
    }
    pub const DISCONNECT: Tr = Tr("evidence-disconnect");
    /// A saved server not connected, and forgetting one (lot E-35).
    pub const NOT_CONNECTED: Tr = Tr("evidence-not-connected");
    pub const FORGET_SERVER: Tr = Tr("evidence-forget-server");
    /// A network machine's menu, when it announces SFTP (lot E-35).
    pub const CONNECT_SFTP: Tr = Tr("evidence-connect-sftp");
    /// The « Serveurs » page (lot E-38): its entry, search, headings, cards and empty state.
    pub const ALL_SERVERS: Tr = Tr("evidence-all-servers");
    pub const SERVERS_HINT: Tr = Tr("evidence-servers-hint");
    pub const SERVERS_SEARCH: Tr = Tr("evidence-servers-search");
    pub const SERVERS_FAVOURITES: Tr = Tr("evidence-servers-favourites");
    pub const SERVERS_OTHERS: Tr = Tr("evidence-servers-others");
    pub const SERVERS_CONNECTED: Tr = Tr("evidence-servers-connected");
    pub const SERVERS_OPEN: Tr = Tr("evidence-servers-open");
    pub const SERVERS_DISCONNECT: Tr = Tr("evidence-servers-disconnect");
    pub const SERVERS_EMPTY_TITLE: Tr = Tr("evidence-servers-empty-title");
    pub const SERVERS_EMPTY_LINE: Tr = Tr("evidence-servers-empty-line");
    /// iCloud (lot IC-07): the sidebar's section and place, the card while no Apple account is
    /// signed in, the banner while iCloud is out of reach, the menu, the deletion.
    pub const ICLOUD: Tr = Tr("evidence-icloud");
    pub const ICLOUD_DRIVE: Tr = Tr("evidence-icloud-drive");
    pub const ICLOUD_CARD_TITLE: Tr = Tr("evidence-icloud-card-title");
    pub const ICLOUD_CARD_LINE: Tr = Tr("evidence-icloud-card-line");
    pub const ICLOUD_CARD_SIGN_IN: Tr = Tr("evidence-icloud-card-sign-in");
    pub const ICLOUD_CARD_SIGNING: Tr = Tr("evidence-icloud-card-signing");
    pub const ICLOUD_OPEN_SETTINGS: Tr = Tr("evidence-icloud-open-settings");
    pub const ICLOUD_OFFLINE: Tr = Tr("evidence-icloud-offline");
    pub fn icloud_pending(count: u32) -> String {
        crate::t!("evidence-icloud-pending", count = count)
    }
    pub const ICLOUD_NEEDS_PASSWORD: Tr = Tr("evidence-icloud-needs-password");
    pub const ICLOUD_SIGN_IN_AGAIN: Tr = Tr("evidence-icloud-sign-in-again");
    pub const ICLOUD_BLOCKED: Tr = Tr("evidence-icloud-blocked");
    pub const ICLOUD_WHY: Tr = Tr("evidence-icloud-why");
    pub const ICLOUD_DOWNLOAD: Tr = Tr("evidence-icloud-download");
    pub const ICLOUD_KEEP: Tr = Tr("evidence-icloud-keep");
    pub const ICLOUD_FREE_UP: Tr = Tr("evidence-icloud-free-up");
    pub const ICLOUD_DELETE_MENU: Tr = Tr("evidence-icloud-delete-menu");
    pub const ICLOUD_DELETE_QUESTION: Tr = Tr("evidence-icloud-delete-question");
    pub fn icloud_delete_detail(count: usize) -> String {
        crate::t!("evidence-icloud-delete-detail", count = count)
    }
    /// Photos iCloud (lot IC-09): its place, its card, its banners, its menu.
    pub const ICLOUD_PHOTOS: Tr = Tr("evidence-icloud-photos");
    pub const ICLOUD_PHOTOS_CARD_TITLE: Tr = Tr("evidence-icloud-photos-card-title");
    pub const ICLOUD_PHOTOS_CARD_LINE: Tr = Tr("evidence-icloud-photos-card-line");
    pub const ICLOUD_PHOTOS_OFFLINE: Tr = Tr("evidence-icloud-photos-offline");
    /// `done` and `total` already written as numbers of the region.
    pub fn icloud_photos_loading(done: &str, total: &str) -> String {
        crate::t!("evidence-icloud-photos-loading", done = done, total = total)
    }
    pub const ICLOUD_PHOTOS_READ_ONLY: Tr = Tr("evidence-icloud-photos-read-only");
    pub const ICLOUD_PHOTOS_COPY_TO_PICTURES: Tr = Tr("evidence-icloud-photos-copy-to-pictures");
    pub const SERVERS_KEYS: Tr = Tr("evidence-servers-keys");
    pub fn servers_count(count: usize) -> String {
        crate::t!("evidence-servers-count", count = count)
    }
    pub fn servers_no_match(query: &str) -> String {
        crate::t!("evidence-servers-no-match", query = query)
    }
    /// The two panes (lot E-39).
    pub const TWO_PANES: Tr = Tr("evidence-two-panes");
    pub const COPY_ACROSS: Tr = Tr("evidence-copy-across");
    pub const SIDE_UNREADABLE: Tr = Tr("evidence-side-unreadable");
    pub const SIDE_KEYS: Tr = Tr("evidence-side-keys");
    /// A server's folder (lot E-41).
    pub const ADD_BOOKMARK: Tr = Tr("evidence-add-bookmark");
    pub const REMOVE_BOOKMARK: Tr = Tr("evidence-remove-bookmark");
    pub const OPEN_TERMINAL_HERE: Tr = Tr("evidence-open-terminal-here");
    pub fn bookmarks_more(count: usize) -> String {
        crate::t!("evidence-bookmarks-more", count = count)
    }
    /// A saved server changed, starred, removed (lot E-43).
    pub const HOST_EDIT: Tr = Tr("evidence-host-edit");
    pub fn host_edit_title(name: &str) -> String {
        crate::t!("evidence-host-edit-title", name = name)
    }
    pub const HOST_EDIT_HINT: Tr = Tr("evidence-host-edit-hint");
    pub const HOST_NAME: Tr = Tr("evidence-host-name");
    pub const HOST_GROUP: Tr = Tr("evidence-host-group");
    pub const HOST_FAVOURITE: Tr = Tr("evidence-host-favourite");
    pub const HOST_BY_HAND: Tr = Tr("evidence-host-by-hand");
    pub const HOST_BOOKMARKS: Tr = Tr("evidence-host-bookmarks");
    pub const HOST_SAVE: Tr = Tr("evidence-host-save");
    pub const HOST_REMOVE: Tr = Tr("evidence-host-remove");
    pub fn host_remove_question(name: &str) -> String {
        crate::t!("evidence-host-remove-question", name = name)
    }
    pub const HOST_REMOVE_DETAIL: Tr = Tr("evidence-host-remove-detail");
    pub const HOST_REMOVE_CONFIRM: Tr = Tr("evidence-host-remove-confirm");
    pub fn host_invalid(field: &str) -> String {
        crate::t!("evidence-host-invalid", field = field)
    }
    pub const HOST_NOT_SAVED: Tr = Tr("evidence-host-not-saved");
    pub const ADD_FAVOURITE: Tr = Tr("evidence-add-favourite");
    pub const REMOVE_FAVOURITE: Tr = Tr("evidence-remove-favourite");
    /// The queue of transfers (lot E-40).
    pub const TRANSFERS: Tr = Tr("evidence-transfers");
    pub const TRANSFERS_NONE: Tr = Tr("evidence-transfers-none");
    /// « Copie de 3 éléments vers « Documents » »: `what`, the items' count or the one's name.
    pub fn transfer(moving: bool, what: &str, folder: &str) -> String {
        match moving {
            true => crate::t!("evidence-transfer-move", what = what, folder = folder),
            false => crate::t!("evidence-transfer-copy", what = what, folder = folder),
        }
    }
    /// « 12 Mo sur 40 Mo ».
    pub fn transfer_bytes(done: u64, total: u64) -> String {
        crate::t!(
            "evidence-transfer-bytes",
            done = super::size(done),
            total = super::size(total)
        )
    }
    pub const TRANSFER_WAITING: Tr = Tr("evidence-transfer-waiting");
    pub const TRANSFER_PAUSED: Tr = Tr("evidence-transfer-paused");
    pub const TRANSFER_DONE: Tr = Tr("evidence-transfer-done");
    pub const TRANSFER_STOPPED: Tr = Tr("evidence-transfer-stopped");
    pub const TRANSFER_FAILED: Tr = Tr("evidence-transfer-failed");
    pub const PAUSE: Tr = Tr("evidence-pause");
    pub const RESUME: Tr = Tr("evidence-resume");
    pub const RETRY: Tr = Tr("evidence-retry");
    pub const REMOVE_TRANSFER: Tr = Tr("evidence-remove-transfer");
    /// Lot E-44: a move on one disk, and the transfers left when Evidence closed.
    pub const TRANSFER_INSTANT: Tr = Tr("evidence-transfer-instant");
    pub const TRANSFER_RUNNING: Tr = Tr("evidence-transfer-running");
    pub const TRANSFER_INTERRUPTED: Tr = Tr("evidence-transfer-interrupted");
    pub const ABANDON: Tr = Tr("evidence-abandon");
    pub const CLEAR_FINISHED: Tr = Tr("evidence-clear-finished");
    /// A server gone in the middle of a transfer: gvfs answers « not connected ».
    pub const SERVER_LOST: Tr = Tr("evidence-server-lost");
    /// Archives (lot E-28): the menu's entries, the preview's button, the work, the password.
    pub const EXTRACT: Tr = Tr("evidence-extract");
    pub const EXTRACT_HERE: Tr = Tr("evidence-extract-here");
    pub const EXTRACT_FOLDER: Tr = Tr("evidence-extract-folder");
    pub fn extracting(name: &str) -> String {
        crate::t!("evidence-extracting", name = name)
    }
    pub fn compressing(count: usize) -> String {
        crate::t!("evidence-compressing", items = super::items(count))
    }
    pub const ARCHIVE_NAME: Tr = Tr("evidence-archive-name");
    pub const ARCHIVE_TOOL_MISSING: Tr = Tr("evidence-archive-tool-missing");
    /// What is said of an archive that was not read, from what `bsdtar` wrote (lot UX-08),
    /// as `network_failed`.
    pub fn archive_unreadable(reason: &str) -> String {
        // Evidence makes this sentence once per failure: the line is kept here.
        crate::said::keep(reason);
        use crate::said::Archive;
        Tr(match crate::said::archive(reason) {
            Some(Archive::Format) => "evidence-archive-format",
            Some(Archive::Damaged) => "evidence-archive-damaged",
            Some(Archive::Unsupported) => "evidence-archive-unsupported",
            Some(Archive::Full) => "evidence-disk-full",
            Some(Archive::Denied) => "evidence-not-allowed",
            None => "evidence-archive-unreadable",
        })
        .get()
        .to_owned()
    }
    pub fn archive_password_title(name: &str) -> String {
        crate::t!("evidence-archive-password-title", name = name)
    }
    pub const ARCHIVE_PASSWORD_DETAIL: Tr = Tr("evidence-archive-password-detail");
    pub const ARCHIVE_PASSWORD_WRONG: Tr = Tr("evidence-archive-password-wrong");
    pub const ARCHIVE_PASSWORD: Tr = Tr("evidence-archive-password");
    /// « Propriétés » (lot E-29): the sheet's lines and its permissions.
    pub const KEY_PROPERTIES: Tr = Tr("evidence-key-properties");
    pub fn properties_contents(items: usize, bytes: u64) -> String {
        crate::t!(
            "evidence-properties-contents",
            items = super::items(items),
            size = super::size(bytes)
        )
    }
    pub const PROPERTIES_COUNTING: Tr = Tr("evidence-properties-counting");
    pub const PROPERTIES_OWNER: Tr = Tr("evidence-properties-owner");
    pub const PROPERTIES_LINK: Tr = Tr("evidence-properties-link");
    pub const PROPERTIES_CREATED: Tr = Tr("evidence-properties-created");
    pub const PROPERTIES_OPENED: Tr = Tr("evidence-properties-opened");
    pub const PROPERTIES_ACCESS: Tr = Tr("evidence-properties-access");
    pub fn access_owner(name: &str) -> String {
        crate::t!("evidence-access-owner", name = name)
    }
    pub fn access_group(name: &str) -> String {
        crate::t!("evidence-access-group", name = name)
    }
    pub const ACCESS_OTHERS: Tr = Tr("evidence-access-others");
    pub const ACCESS_NONE: Tr = Tr("evidence-access-none");
    pub const ACCESS_READ: Tr = Tr("evidence-access-read");
    pub const ACCESS_READ_WRITE: Tr = Tr("evidence-access-read-write");
    pub const EXECUTABLE: Tr = Tr("evidence-executable");
    pub const PROPERTIES_NOT_MINE: Tr = Tr("evidence-properties-not-mine");
    /// The search's tokens (lot E-15): their names, their choices, where it looks.
    pub const FILTER_KIND: Tr = Tr("evidence-filter-kind");
    pub const FILTER_TAG: Tr = Tr("evidence-filter-tag");
    pub const FILTER_DATE: Tr = Tr("evidence-filter-date");
    pub const FILTER_SIZE: Tr = Tr("evidence-filter-size");
    pub const FILTER_ANY: Tr = Tr("evidence-filter-any");
    pub const FILTER_IMAGES: Tr = Tr("evidence-filter-images");
    pub const FILTER_DOCUMENTS: Tr = Tr("evidence-filter-documents");
    pub const FILTER_VIDEOS: Tr = Tr("evidence-filter-videos");
    pub const FILTER_AUDIO: Tr = Tr("evidence-filter-audio");
    pub const FILTER_ARCHIVES: Tr = Tr("evidence-filter-archives");
    pub const FILTER_FOLDERS: Tr = Tr("evidence-filter-folders");
    pub const FILTER_TODAY: Tr = Tr("evidence-filter-today");
    pub const FILTER_WEEK: Tr = Tr("evidence-filter-week");
    pub const FILTER_MONTH: Tr = Tr("evidence-filter-month");
    pub const FILTER_YEAR: Tr = Tr("evidence-filter-year");
    pub const FILTER_SMALL: Tr = Tr("evidence-filter-small");
    pub const FILTER_MEDIUM: Tr = Tr("evidence-filter-medium");
    pub const FILTER_LARGE: Tr = Tr("evidence-filter-large");
    pub const SCOPE_FOLDER: Tr = Tr("evidence-scope-folder");
    pub const SCOPE_SUBFOLDERS: Tr = Tr("evidence-scope-subfolders");
    pub const FILTER_CLEAR: Tr = Tr("evidence-filter-clear");
    /// The « Présentation » menu (lot E-15b): the list's groups.
    pub const PRESENTATION: Tr = Tr("evidence-presentation");
    pub const GROUP_BY: Tr = Tr("evidence-group-by");
    pub const GROUP_NONE: Tr = Tr("evidence-group-none");
    pub const GROUP_OTHER: Tr = Tr("evidence-group-other");
    pub const GROUP_YESTERDAY: Tr = Tr("evidence-group-yesterday");
    pub const GROUP_OLDER: Tr = Tr("evidence-group-older");
    /// A token and what it keeps: « Type : Images, Vidéos ».
    pub fn token(name: &str, chosen: &str) -> String {
        crate::t!("evidence-token", name = name, chosen = chosen)
    }
    /// On a server of the « Réseau » section: choose the name and the password, even when
    /// the guest gets in (lot Q-56).
    pub const LOGIN_AS: Tr = Tr("evidence-login-as");
    pub const SYSTEM_DISK: Tr = Tr("evidence-system-disk");
    pub const MOUNT: Tr = Tr("evidence-mount");
    pub const UNMOUNT: Tr = Tr("evidence-unmount");
    pub const EJECT: Tr = Tr("evidence-eject");
    pub const LOCKED: Tr = Tr("evidence-locked");
    pub const EJECTED: Tr = Tr("evidence-ejected");
    pub const UNMOUNTED: Tr = Tr("evidence-unmounted");
    pub fn free_space(size: &str) -> String {
        crate::t!("evidence-free-space", size = size)
    }
    /// Name of a volume without a label: « SanDisk Cruzer de 16 Go ».
    pub fn model_of(model: &str, size: &str) -> String {
        crate::t!("evidence-model-of", model = model, size = size)
    }
    /// Name of a volume without label nor model: « Volume de 64 Go ».
    pub fn volume_of(size: &str) -> String {
        crate::t!("evidence-volume-of", size = size)
    }
    pub const DEVICE_BUSY: Tr = Tr("evidence-device-busy");
    pub const DEVICE_NOT_ALLOWED: Tr = Tr("evidence-device-not-allowed");
    pub const DEVICE_LOCKED: Tr = Tr("evidence-device-locked");
    pub const DEVICE_UNAVAILABLE: Tr = Tr("evidence-device-unavailable");
    pub const DEVICE_FAILED: Tr = Tr("evidence-device-failed");
    /// Name of the root folder in the breadcrumb.
    pub const ROOT: Tr = Tr("evidence-root");
    /// Folded breadcrumb segments.
    pub const FOLDED: Tr = Tr("evidence-folded");

    // Toolbar.
    pub const BACK: Tr = Tr("evidence-back");
    pub const FORWARD: Tr = Tr("evidence-forward");
    /// The close button of a tab (lot D-27b).
    pub const CLOSE_TAB: Tr = Tr("evidence-close-tab");
    /// The tabs' commands (lot E-37): the menus in the bar, the tab's right-click menu, the
    /// « + » of the tab bar, a folder's « Ouvrir dans un nouvel onglet ».
    pub const NEW_TAB: Tr = Tr("evidence-new-tab");
    pub const CLOSE_OTHER_TABS: Tr = Tr("evidence-close-other-tabs");
    pub const DUPLICATE_TAB: Tr = Tr("evidence-duplicate-tab");
    pub const TAB_TO_WINDOW: Tr = Tr("evidence-tab-to-window");
    pub const MOVE_TAB_TO_WINDOW: Tr = Tr("evidence-move-tab-to-window");
    pub const SHOW_TAB_BAR: Tr = Tr("evidence-show-tab-bar");
    pub const HIDE_TAB_BAR: Tr = Tr("evidence-hide-tab-bar");
    pub const NEXT_TAB: Tr = Tr("evidence-next-tab");
    pub const PREVIOUS_TAB: Tr = Tr("evidence-previous-tab");
    pub const OPEN_IN_NEW_TAB: Tr = Tr("evidence-open-in-new-tab");
    pub const RESTORE_TABS: Tr = Tr("evidence-restore-tabs");
    pub const KEY_NEW_TAB: Tr = Tr("evidence-key-new-tab");
    pub const KEY_CLOSE_TAB: Tr = Tr("evidence-key-close-tab");
    /// The path bar in text mode, and the « Aller au dossier » sheet (lot E-04).
    pub const PATH_PLACEHOLDER: Tr = Tr("evidence-path-placeholder");
    pub const GO_TO_FOLDER: Tr = Tr("evidence-go-to-folder");
    pub const GO_TO_FOLDER_MENU: Tr = Tr("evidence-go-to-folder-menu");
    pub const EDIT_PATH: Tr = Tr("evidence-edit-path");
    pub const GO: Tr = Tr("evidence-go");
    pub const RECENT_FOLDERS: Tr = Tr("evidence-recent-folders");
    pub const SEARCH: Tr = Tr("evidence-search");
    /// A file whose name hides what it is (lot E-06): « malgré son nom en .pdf, ce fichier est
    /// un programme ».
    pub fn disguised(extension: &str, real: &str) -> String {
        crate::t!("evidence-disguised", extension = extension, real = real)
    }
    pub const REAL_PROGRAM: Tr = Tr("evidence-real-program");
    pub const REAL_PNG: Tr = Tr("evidence-real-png");
    pub const REAL_JPEG: Tr = Tr("evidence-real-jpeg");
    pub const REAL_GIF: Tr = Tr("evidence-real-gif");
    pub const REAL_PDF: Tr = Tr("evidence-real-pdf");
    pub const REAL_ZIP: Tr = Tr("evidence-real-zip");
    /// Opening a program or a launcher that no application opens (lot E-06).
    pub const IS_PROGRAM: Tr = Tr("evidence-is-program");
    /// A rename to a name with a control character (a line feed, an escape).
    pub const CONTROL_IN_NAME: Tr = Tr("evidence-control-in-name");
    pub const PATH_NOT_FOUND: Tr = Tr("evidence-path-not-found");
    pub const PATH_DENIED: Tr = Tr("evidence-path-denied");
    pub fn search_placeholder(folder: &str) -> String {
        crate::t!("evidence-search-placeholder", folder = folder)
    }
    pub fn branch(name: &str) -> String {
        crate::t!("evidence-branch", name = name)
    }

    // Window buttons.
    pub const MINIMIZE: Tr = Tr("evidence-minimize");
    pub const MAXIMIZE: Tr = Tr("evidence-maximize");
    pub const CLOSE: Tr = Tr("evidence-close");

    // Listing headers.
    pub const COLUMN_NAME: Tr = Tr("evidence-column-name");
    pub const COLUMN_MODIFIED: Tr = Tr("evidence-column-modified");
    pub const COLUMN_SIZE: Tr = Tr("evidence-column-size");
    pub const COLUMN_KIND: Tr = Tr("evidence-column-kind");
    pub const COLUMN_GIT: Tr = Tr("evidence-column-git");
    pub const COLUMN_DELETED: Tr = Tr("evidence-column-deleted");
    pub const COLUMN_ORIGIN: Tr = Tr("evidence-column-origin");

    // Git status of a file.
    pub const GIT_MODIFIED: Tr = Tr("evidence-git-modified");
    pub const GIT_NEW: Tr = Tr("evidence-git-new");
    pub const GIT_IGNORED: Tr = Tr("evidence-git-ignored");

    // File kinds.
    pub const KIND_FOLDER: Tr = Tr("evidence-kind-folder");
    pub const KIND_LINK: Tr = Tr("evidence-kind-link");
    /// Named pipe, socket or device: never opened by the file manager.
    pub const KIND_SPECIAL: Tr = Tr("evidence-kind-special");
    pub const KIND_FILE: Tr = Tr("evidence-kind-file");
    /// Kind of a file from its exact name, checked before the extension.
    pub const KINDS_BY_NAME: [(&str, Tr); 7] = [
        ("Dockerfile", Tr("evidence-kind-dockerfile")),
        ("Cargo.lock", Tr("evidence-kind-verrou-cargo")),
        ("justfile", Tr("evidence-kind-recettes-just")),
        ("Makefile", Tr("evidence-kind-recettes-make")),
        ("LICENSE", Tr("evidence-kind-licence")),
        (".gitignore", Tr("evidence-kind-exclusions-git")),
        (".editorconfig", Tr("evidence-kind-reglages-dediteur")),
    ];
    /// Kind of a file from its lowercase extension.
    pub const KINDS_BY_EXTENSION: [(&str, Tr); 38] = [
        ("txt", Tr("evidence-kind-texte")),
        ("md", Tr("evidence-kind-markdown")),
        ("toml", Tr("evidence-kind-toml")),
        ("json", Tr("evidence-kind-json")),
        ("yml", Tr("evidence-kind-yaml")),
        ("yaml", Tr("evidence-kind-yaml")),
        ("xml", Tr("evidence-kind-xml")),
        ("csv", Tr("evidence-kind-tableau-csv")),
        ("log", Tr("evidence-kind-journal")),
        ("conf", Tr("evidence-kind-configuration")),
        ("ini", Tr("evidence-kind-configuration")),
        ("rs", Tr("evidence-kind-rust")),
        ("py", Tr("evidence-kind-python")),
        ("sh", Tr("evidence-kind-script-shell")),
        ("js", Tr("evidence-kind-javascript")),
        ("ts", Tr("evidence-kind-typescript")),
        ("tsx", Tr("evidence-kind-typescript")),
        ("jsx", Tr("evidence-kind-javascript")),
        ("html", Tr("evidence-kind-html")),
        ("css", Tr("evidence-kind-css")),
        ("java", Tr("evidence-kind-java")),
        ("c", Tr("evidence-kind-c")),
        ("h", Tr("evidence-kind-en-tete-c")),
        ("cpp", Tr("evidence-kind-cpp")),
        ("go", Tr("evidence-kind-go")),
        ("sql", Tr("evidence-kind-sql")),
        ("png", Tr("evidence-kind-image-png")),
        ("jpg", Tr("evidence-kind-image-jpeg")),
        ("jpeg", Tr("evidence-kind-image-jpeg")),
        ("gif", Tr("evidence-kind-image-gif")),
        ("webp", Tr("evidence-kind-image-webp")),
        ("svg", Tr("evidence-kind-image-svg")),
        ("pdf", Tr("evidence-kind-pdf")),
        ("zip", Tr("evidence-kind-archive")),
        ("gz", Tr("evidence-kind-archive")),
        ("mp4", Tr("evidence-kind-video")),
        ("mp3", Tr("evidence-kind-son")),
        ("ttf", Tr("evidence-kind-police")),
    ];
    /// Kind of a file with an unknown extension: « Fichier XYZ ».
    pub fn kind_from_extension(extension: &str) -> String {
        crate::t!(
            "evidence-kind-from-extension",
            extension = extension.to_uppercase()
        )
    }

    // Right-click menu and shortcuts.
    pub const OPEN: Tr = Tr("evidence-open");
    pub const OPEN_WITH: Tr = Tr("evidence-open-with");
    /// The submenu « Demander à Sherlock » and its entries (lot A-32).
    pub const ASK_SHERLOCK: Tr = Tr("evidence-ask-sherlock");
    pub const ASK_EXPLAIN: Tr = Tr("evidence-ask-explain");
    pub const ASK_SUMMARIZE: Tr = Tr("evidence-ask-summarize");
    pub const ASK_TIDY: Tr = Tr("evidence-ask-tidy");
    pub const ASK_RENAME: Tr = Tr("evidence-ask-rename");
    pub const ASK_CONVERT: Tr = Tr("evidence-ask-convert");
    pub const ASK_DUPLICATES: Tr = Tr("evidence-ask-duplicates");
    /// The search in sentences (lot SH-11): the line beside the tokens a sentence became.
    pub const SENTENCE_READ: Tr = Tr("evidence-sentence-read");
    pub const SENTENCE_AS_TYPED: Tr = Tr("evidence-sentence-as-typed");
    /// Sherlock's panel beside the files (lot SH-10).
    pub const SHERLOCK_TITLE: Tr = Tr("evidence-sherlock-title");
    pub const SHERLOCK_CLOSE: Tr = Tr("evidence-sherlock-close");
    pub const SHERLOCK_NOTHING: Tr = Tr("evidence-sherlock-nothing");
    pub const SHERLOCK_EMPTY: Tr = Tr("evidence-sherlock-empty");
    pub const SHERLOCK_LINE: Tr = Tr("evidence-sherlock-line");
    pub const SHERLOCK_FIELD: Tr = Tr("evidence-sherlock-field");
    pub const SHERLOCK_SEND: Tr = Tr("evidence-sherlock-send");
    pub const SHERLOCK_CONSENT: Tr = Tr("evidence-sherlock-consent");
    pub const SHERLOCK_TOGGLE: Tr = Tr("evidence-sherlock-toggle");
    /// What the panel is about: « 3 éléments : a, b, c », « … et 2 autres ».
    pub fn sherlock_about(count: usize, names: &str, others: usize) -> String {
        crate::t!(
            "evidence-sherlock-about",
            count = count,
            names = names,
            others = others
        )
    }
    pub const DEFAULT_APP: Tr = Tr("evidence-default-app");
    pub const TERMINAL_HERE: Tr = Tr("evidence-terminal-here");
    pub const OPEN_IN_SANDBOX: Tr = Tr("evidence-open-in-sandbox");
    pub const OTHER_APP: Tr = Tr("evidence-other-app");
    /// In the « Ouvrir avec » submenu: the switch that makes the chosen application the default.
    pub const ALWAYS_SHORT: Tr = Tr("evidence-always-short");
    /// The same switch in the chooser of every application.
    pub const ALWAYS: Tr = Tr("evidence-always");
    pub const CHOOSER_TITLE: Tr = Tr("evidence-chooser-title");
    pub const CHOOSER_SEARCH: Tr = Tr("evidence-chooser-search");
    pub const CHOOSER_EMPTY: Tr = Tr("evidence-chooser-empty");
    pub const DEFAULT_NOT_SAVED: Tr = Tr("evidence-default-not-saved");
    pub const RENAME: Tr = Tr("evidence-rename");
    pub const DUPLICATE: Tr = Tr("evidence-duplicate");
    pub const COPY_PATH: Tr = Tr("evidence-copy-path");
    pub const COPY: Tr = Tr("evidence-copy");
    pub const CUT: Tr = Tr("evidence-cut");
    pub const PASTE: Tr = Tr("evidence-paste");
    pub const NEW_FOLDER: Tr = Tr("evidence-new-folder");
    pub const SHOW_HIDDEN: Tr = Tr("evidence-show-hidden");
    pub const MOVE_TO_TRASH: Tr = Tr("evidence-move-to-trash");
    pub const RESTORE: Tr = Tr("evidence-restore");
    pub const EMPTY_TRASH: Tr = Tr("evidence-empty-trash");
    pub const KEY_OPEN: Tr = Tr("evidence-key-open");
    pub const KEY_RENAME: Tr = Tr("evidence-key-rename");
    pub const KEY_DUPLICATE: Tr = Tr("evidence-key-duplicate");
    pub const KEY_COPY_PATH: Tr = Tr("evidence-key-copy-path");
    pub const KEY_COPY: Tr = Tr("evidence-key-copy");
    pub const KEY_CUT: Tr = Tr("evidence-key-cut");
    pub const KEY_PASTE: Tr = Tr("evidence-key-paste");
    pub const KEY_NEW_FOLDER: Tr = Tr("evidence-key-new-folder");
    pub const KEY_HIDDEN: Tr = Tr("evidence-key-hidden");
    pub const KEY_TRASH: Tr = Tr("evidence-key-trash");

    // Menus in the bar (lot D-36c).
    pub const MENU_FILE: Tr = Tr("evidence-menu-file");
    pub const MENU_EDIT: Tr = Tr("evidence-menu-edit");
    pub const MENU_VIEW: Tr = Tr("evidence-menu-view");
    pub const MENU_GO: Tr = Tr("evidence-menu-go");
    pub const MENU_WINDOW: Tr = Tr("evidence-menu-window");
    pub const PARENT_FOLDER: Tr = Tr("evidence-parent-folder");
    pub const SHOW_PREVIEW: Tr = Tr("evidence-show-preview");
    /// The widths of the columns (lot E-46): each to its content, or back to the defaults.
    pub const FIT_COLUMNS: Tr = Tr("evidence-fit-columns");
    pub const RESET_COLUMNS: Tr = Tr("evidence-reset-columns");
    /// The toolbar button that shows or hides the preview (lot E-08).
    pub const PREVIEW_BUTTON: Tr = Tr("evidence-preview-button");
    pub const REFRESH: Tr = Tr("evidence-refresh");
    pub const SELECT_ALL: Tr = Tr("evidence-select-all");
    pub const CLOSE_WINDOW: Tr = Tr("evidence-close-window");

    // Names given by the application.
    /// Name of a new folder, then « Nouveau dossier 2 »…
    pub fn new_folder_name(n: usize) -> String {
        match n {
            0 | 1 => NEW_FOLDER.get().to_owned(),
            n => crate::t!("evidence-new-folder-numbered", n = n),
        }
    }
    /// What a copy adds to its name: « (copie) », « (copie 2) »… Kept apart so that names
    /// that are not UTF-8 can be built from their raw bytes.
    pub fn copy_suffix(n: usize) -> String {
        // A space, then the words: Fluent keeps no space at the start of a message.
        format!(" {}", crate::t!("evidence-copy-suffix", n = n))
    }
    /// Name of a copy when the name is taken: « notes (copie).txt », « notes (copie 2).txt ».
    pub fn copy_name(stem: &str, n: usize, extension: Option<&str>) -> String {
        let suffix = copy_suffix(n);
        match extension {
            Some(extension) => format!("{stem}{suffix}.{extension}"),
            None => format!("{stem}{suffix}"),
        }
    }

    // Status bar.
    pub fn status(count: usize, selected: usize) -> String {
        let items = if count == 0 {
            crate::t!("evidence-status-empty")
        } else {
            super::items(count)
        };
        match selected {
            0 => items,
            n => crate::t!("evidence-status-selected", items = items, count = n),
        }
    }
    pub const HINT: Tr = Tr("evidence-hint");
    pub fn copying(count: usize) -> String {
        crate::t!("evidence-copying", items = super::items(count))
    }
    pub fn moving(count: usize) -> String {
        crate::t!("evidence-moving", items = super::items(count))
    }
    /// Links made by a drop with Alt (lot E-26).
    pub fn linking(count: usize) -> String {
        crate::t!("evidence-linking", items = super::items(count))
    }
    pub fn trashed(count: usize) -> String {
        crate::t!("evidence-trashed", count = count)
    }
    pub fn restored(count: usize) -> String {
        crate::t!("evidence-restored", count = count)
    }
    /// A copy that left special files (sockets, devices) aside.
    pub fn done_skipping(skipped: usize) -> String {
        crate::t!("evidence-done-skipping", count = skipped)
    }
    pub const DONE: Tr = Tr("evidence-done");
    /// Undo and redo (lot E-10).
    pub const UNDO: Tr = Tr("evidence-undo");
    pub const REDO: Tr = Tr("evidence-redo");
    pub const UNDONE: Tr = Tr("evidence-undone");
    pub const REDONE: Tr = Tr("evidence-redone");
    pub const NOTHING_TO_UNDO: Tr = Tr("evidence-nothing-to-undo");
    /// Copies and moves: stopped, and the question on taken names (lot E-11).
    pub const STOPPED: Tr = Tr("evidence-stopped");
    pub const STOP: Tr = Tr("evidence-stop");
    pub fn taken_question(count: usize, first: &str) -> String {
        match count {
            1 => already_exists(first),
            n => crate::t!("evidence-taken-many", first = first, others = n - 1),
        }
    }
    pub const TAKEN_DETAIL: Tr = Tr("evidence-taken-detail");
    pub const TAKEN_DETAIL_SERVER: Tr = Tr("evidence-taken-detail-server");
    pub const REPLACE: Tr = Tr("evidence-replace");
    pub const KEEP_BOTH: Tr = Tr("evidence-keep-both");
    pub const SKIP: Tr = Tr("evidence-skip");
    pub const PATH_COPIED: Tr = Tr("evidence-path-copied");
    pub const TRASH_EMPTIED: Tr = Tr("evidence-trash-emptied");

    // Confirmation before emptying the trash.
    pub const EMPTY_TRASH_QUESTION: Tr = Tr("evidence-empty-trash-question");
    pub fn empty_trash_detail(count: usize) -> String {
        crate::t!("evidence-empty-trash-detail", count = count)
    }
    pub const CANCEL: Tr = Tr("evidence-cancel");

    // The file picker of the portal (lot D-75): its titles when the application gives none,
    // its buttons, its fields.
    pub const PICK_OPEN_TITLE: Tr = Tr("evidence-pick-open-title");
    pub const PICK_OPEN_MANY_TITLE: Tr = Tr("evidence-pick-open-many-title");
    pub const PICK_FOLDER_TITLE: Tr = Tr("evidence-pick-folder-title");
    pub const PICK_SAVE_TITLE: Tr = Tr("evidence-pick-save-title");
    pub const PICK_SAVE_FILES_TITLE: Tr = Tr("evidence-pick-save-files-title");
    pub const PICK_OPEN: Tr = Tr("evidence-pick-open");
    pub const PICK_CHOOSE: Tr = Tr("evidence-pick-choose");
    pub const PICK_SAVE: Tr = Tr("evidence-pick-save");
    pub const PICK_NAME: Tr = Tr("evidence-pick-name");
    pub const PICK_NAME_PLACEHOLDER: Tr = Tr("evidence-pick-name-placeholder");
    pub const PICK_READ_ONLY: Tr = Tr("evidence-pick-read-only");
    pub const PICK_FILTER: Tr = Tr("evidence-pick-filter");
    pub const PICK_NO_FOLDER: Tr = Tr("evidence-pick-no-folder");
    pub const PICK_REPLACE_DETAIL: Tr = Tr("evidence-pick-replace-detail");
    /// Who asks: « pour Zen ».
    pub fn pick_for(app: &str) -> String {
        crate::t!("evidence-pick-for", app = app)
    }
    /// The files `SaveFiles` saves: « 3 fichiers à enregistrer ».
    pub fn pick_files(count: usize) -> String {
        crate::t!("evidence-pick-files", count = count)
    }
    pub const CONFIRM_EMPTY: Tr = Tr("evidence-confirm-empty");

    // Empty content.
    pub const EMPTY_FOLDER: Tr = Tr("evidence-empty-folder");
    pub const EMPTY_TRASH_VIEW: Tr = Tr("evidence-empty-trash-view");
    pub const NO_MATCH: Tr = Tr("evidence-no-match");

    // Preview.
    pub fn in_git(size: &str, state: &str) -> String {
        crate::t!("evidence-in-git", size = size, state = state)
    }
    pub const NO_PREVIEW: Tr = Tr("evidence-no-preview");
    pub const NOTHING_SELECTED: Tr = Tr("evidence-nothing-selected");
    pub const LOCATION: Tr = Tr("evidence-location");

    // Errors, said simply.
    pub fn already_exists(name: &str) -> String {
        crate::t!("evidence-already-exists", name = name)
    }
    pub const INVALID_NAME: Tr = Tr("evidence-invalid-name");
    pub const INTO_ITSELF: Tr = Tr("evidence-into-itself");
    pub const NOT_ALLOWED: Tr = Tr("evidence-not-allowed");
    pub const NOT_FOUND: Tr = Tr("evidence-not-found");
    pub const DISK_FULL: Tr = Tr("evidence-disk-full");
    pub const OTHER_DISK: Tr = Tr("evidence-other-disk");
    pub const NOT_IN_TRASH: Tr = Tr("evidence-not-in-trash");
    pub const CANNOT_OPEN: Tr = Tr("evidence-cannot-open");
    pub const UNREADABLE: Tr = Tr("evidence-unreadable");
    /// What is said of an operation the system refused, from the text of its error (lot
    /// UX-08), as `network_failed`.
    pub fn system_error(detail: &str) -> String {
        // Evidence makes this sentence once per failure: the line is kept here.
        crate::said::keep(detail);
        use crate::said::System;
        Tr(match crate::said::system(detail) {
            Some(System::Disk) => "evidence-system-disk",
            Some(System::Busy) => "evidence-system-busy",
            Some(System::NameTooLong) => "evidence-system-name-long",
            Some(System::NotEmpty) => "evidence-system-not-empty",
            Some(System::Gone) => "evidence-system-gone",
            Some(System::Unsupported) => "evidence-system-unsupported",
            Some(System::TooBig) => "evidence-system-too-big",
            None => "evidence-system-error",
        })
        .get()
        .to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(year: i32, month: u8, day: u8, hour: u8, minute: u8) -> LocalTime {
        LocalTime {
            year,
            month,
            day,
            hour,
            minute,
            second: 0,
        }
    }

    #[test]
    fn days_are_counted_from_1970() {
        assert_eq!(at(1970, 1, 1, 0, 0).days(), 0);
        assert_eq!(at(2000, 3, 1, 0, 0).days(), 11_017);
        assert_eq!(
            at(2026, 1, 1, 0, 0).days() - at(2025, 12, 31, 0, 0).days(),
            1
        );
    }

    #[test]
    fn short_date_follows_the_mockups() {
        let now = at(2026, 11, 24, 21, 46);
        assert_eq!(
            short_date(at(2026, 11, 24, 21, 40), now),
            "aujourd'hui, 21:40"
        );
        assert_eq!(short_date(at(2026, 11, 23, 18, 2), now), "hier, 18:02");
        assert_eq!(short_date(at(2026, 11, 22, 9, 0), now), "22 nov.");
        assert_eq!(short_date(at(2025, 3, 3, 9, 0), now), "3 mars 2025");
        // Yesterday, even across two years.
        assert_eq!(
            short_date(at(2025, 12, 31, 23, 59), at(2026, 1, 1, 0, 1)),
            "hier, 23:59"
        );
    }

    #[test]
    fn sizes_are_in_octets_ko_mo_go() {
        assert_eq!(size(0), "0 octet");
        assert_eq!(size(816), "816 octets");
        assert_eq!(size(1_000), "1 Ko");
        assert_eq!(size(48_400), "48 Ko");
        assert_eq!(size(1_500_000), "1,5 Mo");
        assert_eq!(size(2_000_000_000), "2 Go");
    }

    #[test]
    fn copy_names_keep_the_extension() {
        assert_eq!(
            evidence::copy_name("notes", 1, Some("txt")),
            "notes (copie).txt"
        );
        assert_eq!(evidence::copy_name("src", 3, None), "src (copie 3)");
        assert_eq!(evidence::new_folder_name(2), "Nouveau dossier 2");
        assert_eq!(evidence::status(10, 1), "10 éléments, 1 sélectionné");
    }
}

/// What Sherlock's watchers say (lot A-22): a notification each, and the request its action
/// « Sherlock peut s'en occuper » writes in Sherlock's panel.
pub mod alerts {
    /// The application named in the notifications.
    pub const APP: &str = "Sherlock";
    /// The action of every alert.
    pub const TAKE_CARE: &str = "Sherlock peut s'en occuper";

    pub const DISK_TITLE: &str = "Ton disque est presque plein";
    /// `free` and `total` already formatted (`texts::size`).
    pub fn disk_body(place: &str, free: &str, total: &str) -> String {
        format!("Il reste {free} sur {total} ({place}).")
    }
    pub fn disk_request(place: &str) -> String {
        format!(
            "Mon disque est presque plein ({place}) : regarde ce qui prend de la place et \
             propose-moi quoi faire."
        )
    }

    /// What « Expliquer » writes in Sherlock's panel for an error (lot A-32, `sherlock.ftl`).
    pub fn disk_explain(place: &str) -> String {
        crate::t!("sherlock-alert-disk-explain", place = place)
    }
    pub fn unit_explain(unit: &str) -> String {
        crate::t!("sherlock-alert-unit-explain", unit = unit)
    }

    pub const UNIT_TITLE: &str = "Un service est en panne";
    pub fn unit_body(unit: &str) -> String {
        format!("{unit} s'est arrêté sur une erreur.")
    }
    pub fn unit_request(unit: &str) -> String {
        format!(
            "Le service {unit} est en panne : regarde ce qui se passe et propose-moi de le réparer."
        )
    }

    pub const UPDATES_TITLE: &str = "Des mises à jour attendent";
    pub fn updates_body(count: usize) -> String {
        match count {
            1 => String::from("Une mise à jour attend que tu l'installes."),
            n => format!("{n} mises à jour attendent que tu les installes."),
        }
    }
    pub const UPDATES_REQUEST: &str =
        "Des mises à jour attendent : montre-moi lesquelles et installe-les.";

    pub const BATTERY_TITLE: &str = "Ta batterie s'use";
    pub fn battery_body(percent: u32) -> String {
        format!("Elle ne tient plus que {percent}\u{202F}% de sa charge d'origine.")
    }
    pub fn battery_request(percent: u32) -> String {
        format!(
            "Ma batterie ne tient plus que {percent}\u{202F}% de sa charge d'origine : qu'est-ce que je \
             peux faire pour la ménager ?"
        )
    }
}
