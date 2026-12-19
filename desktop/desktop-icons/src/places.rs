//! The places shown beside the files of the desktop folder (lot DK-04), as GNOME's and the
//! Finder's desktops show them: the home folder, the trash, the external disks mounted and the
//! servers connected, each when `desktop.conf` says so. They are items of the desktop as the
//! files are: placed, selected, opened, moved on the grid; but never renamed, copied, dragged
//! out or put in the trash. Files dropped on one go into it, into the trash for the trash.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use desktop_config::desktop::Config;
use evidence::devices::{DeviceKind, Volume};
use evidence::listing::{Entry, Kind, Labels};
use evidence::remote::Address;
use sherlock_ui::icon::Icon;

/// What a place is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    Home,
    /// The trash, with something in it or not.
    Trash {
        full: bool,
    },
    /// A volume UDisks mounted: its id, its kind, whether it can be ejected.
    Disk {
        id: String,
        kind: DeviceKind,
        ejectable: bool,
    },
    Server(Address),
}

impl Place {
    /// Its key among the places kept (`positions`): it starts with `/`, which no file name can.
    pub fn key(&self) -> OsString {
        match self {
            Self::Home => "/home".into(),
            Self::Trash { .. } => "/trash".into(),
            Self::Disk { id, .. } => format!("/disk{id}").into(),
            Self::Server(address) => format!("/server/{}", address.uri()).into(),
        }
    }

    /// The name of its picture among the places of SherlockOS's icon theme.
    pub fn icon_name(&self) -> &'static str {
        match self {
            Self::Home => "user-home",
            Self::Trash { full: false } => "user-trash",
            Self::Trash { full: true } => "user-trash-full",
            Self::Disk { kind, .. } => match kind {
                DeviceKind::UsbKey => "drive-removable-media-usb",
                DeviceKind::Card => "media-flash",
                DeviceKind::Optical => "media-optical",
                DeviceKind::External => "drive-removable-media",
                DeviceKind::Internal => "drive-harddisk",
            },
            Self::Server(_) => "network-server",
        }
    }

    /// Its glyph, until the picture of the theme is read.
    pub fn glyph(&self) -> Icon {
        match self {
            Self::Home => Icon::Home,
            Self::Trash { .. } => Icon::Trash,
            Self::Disk { kind, .. } => kind.icon(),
            Self::Server(_) => Icon::Network,
        }
    }

    pub fn is_trash(&self) -> bool {
        matches!(self, Self::Trash { .. })
    }
}

/// What the places come from: the session's folders, and what UDisks and gvfs say.
#[derive(Debug, Clone, Default)]
pub struct Sources<'a> {
    pub home: Option<&'a Path>,
    /// The folder of the trash's files, and whether it holds any.
    pub trash: Option<(&'a Path, bool)>,
    pub volumes: &'a [Volume],
    pub servers: &'a [(Address, PathBuf)],
}

/// The places `config` shows, in their order on the desktop: the home folder, the trash, the
/// disks, the servers. Each is an item of the kind of a folder, at the path it opens.
pub fn places(config: &Config, from: &Sources<'_>) -> Vec<(Entry, Place)> {
    let mut found = Vec::new();
    if config.home
        && let Some(home) = from.home
    {
        found.push((
            item(home, sherlock_ui::desktop::text::HOME.get()),
            Place::Home,
        ));
    }
    if config.trash
        && let Some((files, full)) = from.trash
    {
        found.push((
            item(files, sherlock_ui::texts::evidence::TRASH.get()),
            Place::Trash { full },
        ));
    }
    if config.disks {
        // The external disks mounted, as the Finder's « Disques externes »; the internal ones
        // stay in Evidence's sidebar.
        for volume in from.volumes {
            let Some(mount) = &volume.mount_point else {
                continue;
            };
            if volume.kind == DeviceKind::Internal || volume.locked {
                continue;
            }
            found.push((
                item(mount, &volume.name),
                Place::Disk {
                    id: volume.id.clone(),
                    kind: volume.kind,
                    ejectable: volume.ejectable,
                },
            ));
        }
    }
    if config.servers {
        for (address, mount) in from.servers {
            found.push((
                item(mount, &address.display()),
                Place::Server(address.clone()),
            ));
        }
    }
    found
}

/// An item of the desktop for a place at `path`, named `name`: no `stat`, a server's folder
/// is never read for it.
fn item(path: &Path, name: &str) -> Entry {
    Entry {
        name: name.to_owned(),
        path: path.to_path_buf(),
        kind: Kind::Folder,
        size: 0,
        children: None,
        modified: None,
        git: None,
        origin: None,
        labels: Labels::default(),
        depth: 0,
        tags: Vec::new(),
        cloud: None,
    }
}

/// Whether the trash's folder of files holds anything.
pub fn trash_full(files: &Path) -> bool {
    std::fs::read_dir(files).is_ok_and(|mut items| items.next().is_some())
}

/// The places shown, by the path of their item.
pub type ByPath = HashMap<PathBuf, Place>;

#[cfg(test)]
mod tests {
    use super::*;

    fn volume(name: &str, kind: DeviceKind, mounted: bool) -> Volume {
        Volume {
            id: format!("/org/freedesktop/UDisks2/block_devices/{name}"),
            name: name.to_owned(),
            kind,
            mount_point: mounted.then(|| PathBuf::from("/run/media/u").join(name)),
            size: 1 << 30,
            free: None,
            locked: false,
            ejectable: kind != DeviceKind::Internal,
        }
    }

    #[test]
    fn the_places_shown_follow_the_settings_in_their_order() {
        let volumes = [
            volume("KEY", DeviceKind::UsbKey, true),
            volume("Data", DeviceKind::Internal, true),
            volume("CARD", DeviceKind::Card, false),
        ];
        let server = Address::parse("sftp://nas.local/photos")
            .expect("address")
            .0;
        let servers = [(
            server,
            PathBuf::from("/run/user/1000/gvfs/sftp:host=nas.local"),
        )];
        let from = Sources {
            home: Some(Path::new("/home/u")),
            trash: Some((Path::new("/home/u/.local/share/Trash/files"), true)),
            volumes: &volumes,
            servers: &servers,
        };
        let all = places(&Config::default(), &from);
        let names: Vec<&str> = all.iter().map(|(e, _)| e.name.as_str()).collect();
        assert_eq!(
            names.len(),
            4,
            "{names:?}: the internal disk and the unmounted card left out"
        );
        assert_eq!(all[0].1, Place::Home);
        assert_eq!(all[1].1, Place::Trash { full: true });
        assert_eq!(all[1].1.icon_name(), "user-trash-full");
        assert_eq!(names[2], "KEY");
        assert_eq!(all[2].1.icon_name(), "drive-removable-media-usb");
        assert!(matches!(all[3].1, Place::Server(_)));
        assert!(all.iter().all(|(e, _)| e.kind == Kind::Folder));
        // Keys no file name can take.
        assert!(
            all.iter()
                .all(|(_, p)| p.key().to_string_lossy().starts_with('/'))
        );
        let none = Config {
            home: false,
            trash: false,
            disks: false,
            servers: false,
            ..Config::default()
        };
        assert!(places(&none, &from).is_empty());
        // Without a home folder nor a trash, nothing for them.
        assert_eq!(places(&Config::default(), &Sources::default()).len(), 0);
    }
}
