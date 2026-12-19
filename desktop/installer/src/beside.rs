//! Beside the systems of a disk (ADR 0049, lot S-41c), without the toolkit: what the engine's
//! probe read, made into the Disk page's choices. « À côté de Pop!_OS » shrinks the system that
//! leaves SherlockOS the most room, its real name on the button; « Dans l'espace libre » takes the
//! disk's free space as it is; a system that cannot be shrunk says why, in plain words.

use std::path::PathBuf;

use install_engine::disks::{Disk, Kind};
use install_engine::others::{Layout, Linux, State};
use install_engine::probe::{self, Probe};
use install_engine::steps::WindowsState;

/// Why a system cannot be shrunk by the installer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Windows encrypted by BitLocker.
    BitLocker,
    /// Windows hibernated, or left by its fast startup.
    WindowsHibernated,
    /// Windows marked for its disk's check.
    WindowsUnclean,
    /// A Linux system hibernated in its swap.
    Hibernated,
    /// A Linux system not shut down cleanly.
    Unclean,
    /// Encrypted by LUKS: shrunk from its own tools, then the free space.
    Encrypted,
    /// LVM's volumes: the same.
    Lvm,
    /// XFS, which cannot shrink at all.
    Xfs,
    /// A file system the installer does not shrink.
    Unknown,
    /// Its files leave no room for SherlockOS.
    NoRoom,
}

/// A system of the disk, as the page names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct System {
    /// « Windows », « Pop!_OS »; « Linux » when nothing names it.
    pub name: String,
    /// Windows, which checks its disk at its next start once shrunk.
    pub windows: bool,
    pub partition: PathBuf,
    pub bytes: u64,
    /// What its files need, when it may be shrunk.
    pub needs: Option<u64>,
    pub refusal: Option<Refusal>,
}

fn linux_refusal(linux: &Linux) -> Option<Refusal> {
    match (linux.layout, linux.state) {
        (Layout::Luks, _) => Some(Refusal::Encrypted),
        (Layout::Lvm, _) => Some(Refusal::Lvm),
        (Layout::Xfs, _) => Some(Refusal::Xfs),
        (Layout::Other, _) => Some(Refusal::Unknown),
        (_, State::Hibernated) => Some(Refusal::Hibernated),
        (_, State::Unclean) => Some(Refusal::Unclean),
        _ if linux.minimum.is_none() => Some(Refusal::Unknown),
        _ => None,
    }
}

/// The systems the probe found: Windows first, then the Linux ones, in the disk's order.
pub fn systems(probe: &Probe) -> Vec<System> {
    let windows = probe.windows.iter().map(|w| System {
        name: "Windows".to_owned(),
        windows: true,
        partition: w.partition.clone(),
        bytes: w.bytes,
        needs: w.minimum,
        refusal: match w.state {
            WindowsState::BitLocker => Some(Refusal::BitLocker),
            WindowsState::Hibernated => Some(Refusal::WindowsHibernated),
            WindowsState::Unclean => Some(Refusal::WindowsUnclean),
            WindowsState::Ready if w.minimum.is_none() => Some(Refusal::NoRoom),
            WindowsState::Ready => None,
        },
    });
    let linux = probe.linux.iter().map(|l| System {
        name: if l.name.is_empty() {
            "Linux".to_owned()
        } else {
            l.name.clone()
        },
        windows: false,
        partition: l.partition.clone(),
        bytes: l.bytes,
        needs: l.minimum,
        refusal: linux_refusal(l),
    });
    windows.chain(linux).collect()
}

/// The sizes the slider offers a system: least, most and advised (`probe::shrink_range`).
pub fn range(system: &System, sherlockos_least: u64, free: u64) -> Option<(u64, u64, u64)> {
    if system.refusal.is_some() {
        return None;
    }
    probe::shrink_range(system.bytes, system.needs?, sherlockos_least, free)
}

/// The system « À côté de » shrinks: the one that may give SherlockOS the most room. Else the
/// first system found, with why it cannot be shrunk (`NoRoom` when its files leave too little).
pub fn target(probe: &Probe, sherlockos_least: u64, free: u64) -> Option<System> {
    let all = systems(probe);
    let best = all
        .iter()
        .filter_map(|s| range(s, sherlockos_least, free).map(|(least, most, _)| (s, most - least)))
        .max_by_key(|(_, room)| *room)
        .map(|(s, _)| s.clone());
    best.or_else(|| {
        let mut first = all.into_iter().next()?;
        first.refusal.get_or_insert(Refusal::NoRoom);
        Some(first)
    })
}

/// Why SherlockOS cannot go beside anything on this disk, whatever the choice: an MBR table, or
/// no EFI partition (the firmware starts SherlockOS from one).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiskRefusal {
    NotGpt,
    NoEfi,
}

pub fn disk_refusal(probe: &Probe, disk: &Disk) -> Option<DiskRefusal> {
    if !probe.gpt {
        Some(DiskRefusal::NotGpt)
    } else if !disk.partitions.iter().any(|p| p.kind == Kind::Efi) {
        Some(DiskRefusal::NoEfi)
    } else {
        None
    }
}

/// Whether « Dans l'espace libre » is offered: the free space holds SherlockOS.
pub fn free_possible(probe: &Probe, disk: &Disk, minimum: u64) -> bool {
    disk_refusal(probe, disk).is_none() && probe.free >= minimum
}

/// The name of a system kept on the disk that can start with Secure Boot on (Windows, or one
/// started through shim): SherlockOS then needs it off to start (docs/secure-boot.md). `None`
/// when no system can; `Some("")` when only the firmware says it is on.
pub fn secure_boot_system(probe: &Probe) -> Option<String> {
    if !probe.windows.is_empty() {
        return Some("Windows".to_owned());
    }
    if let Some(linux) = probe.linux.iter().find(|l| l.secure_boot()) {
        return Some(if linux.name.is_empty() {
            "Linux".to_owned()
        } else {
            linux.name.clone()
        });
    }
    probe.secure_boot_kept().then(String::new)
}

/// The name of each system's partition, for the bars of the disk.
pub fn names(probe: &Probe) -> Vec<(PathBuf, String)> {
    systems(probe)
        .into_iter()
        .map(|s| (s.partition, s.name))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use install_engine::others::{Loader, LoaderKind};
    use install_engine::probe::Windows;

    const GIB: u64 = 1 << 30;

    fn pop(layout: Layout, state: State, minimum: Option<u64>) -> Linux {
        Linux {
            name: "Pop!_OS".to_owned(),
            pretty_name: "Pop!_OS 22.04 LTS".to_owned(),
            id: "pop".to_owned(),
            id_like: vec!["ubuntu".to_owned()],
            partition: PathBuf::from("/dev/nvme0n1p3"),
            bytes: 500 * GIB,
            layout,
            state,
            minimum,
            loader: Some(Loader {
                efi: PathBuf::from("/dev/nvme0n1p1"),
                path: "/EFI/systemd/systemd-bootx64.efi".to_owned(),
                kind: LoaderKind::SystemdBoot,
                name: "Pop!_OS".to_owned(),
                uuids: Vec::new(),
            }),
        }
    }

    fn probe_with(linux: Vec<Linux>) -> Probe {
        Probe {
            linux,
            gpt: true,
            ..Probe::empty(PathBuf::from("/dev/nvme0n1"))
        }
    }

    #[test]
    fn pop_os_is_shrunk_under_its_name() {
        let probe = probe_with(vec![pop(Layout::Ext4, State::Ready, Some(60 * GIB))]);
        let target = target(&probe, 12 * GIB, 0).unwrap();
        assert_eq!(target.name, "Pop!_OS");
        assert_eq!(target.refusal, None);
        let (least, most, advised) = range(&target, 12 * GIB, 0).unwrap();
        assert_eq!(least, 74 * GIB);
        assert_eq!(most, 488 * GIB);
        assert_eq!(advised, 436 * GIB);
        // Pop!_OS starts with systemd-boot: no Secure Boot to warn about.
        assert_eq!(secure_boot_system(&probe), None);
    }

    #[test]
    fn each_refusal_is_named() {
        for (layout, state, minimum, refusal) in [
            (Layout::Luks, State::Ready, None, Refusal::Encrypted),
            (Layout::Lvm, State::Ready, None, Refusal::Lvm),
            (Layout::Xfs, State::Ready, None, Refusal::Xfs),
            (Layout::Other, State::Ready, None, Refusal::Unknown),
            (Layout::Ext4, State::Hibernated, None, Refusal::Hibernated),
            (Layout::Btrfs, State::Unclean, None, Refusal::Unclean),
            // Its files fill it: no room beside it.
            (Layout::Ext4, State::Ready, Some(495 * GIB), Refusal::NoRoom),
        ] {
            let probe = probe_with(vec![pop(layout, state, minimum)]);
            let target = target(&probe, 12 * GIB, 0).unwrap();
            assert_eq!(target.refusal, Some(refusal), "{layout:?} {state:?}");
            assert_eq!(target.name, "Pop!_OS");
        }
        assert!(target(&probe_with(Vec::new()), 12 * GIB, 0).is_none());
    }

    /// Windows and Pop!_OS on one disk: the one that gives the most room is shrunk; Windows
    /// warns about Secure Boot.
    #[test]
    fn the_system_with_the_most_room_is_shrunk() {
        let mut probe = probe_with(vec![pop(Layout::Ext4, State::Ready, Some(60 * GIB))]);
        probe.windows.push(Windows {
            partition: PathBuf::from("/dev/nvme0n1p2"),
            bytes: 200 * GIB,
            state: WindowsState::Ready,
            minimum: Some(100 * GIB),
        });
        assert_eq!(target(&probe, 12 * GIB, 0).unwrap().name, "Pop!_OS");
        assert_eq!(secure_boot_system(&probe).as_deref(), Some("Windows"));
        let names: Vec<String> = names(&probe).into_iter().map(|(_, n)| n).collect();
        assert_eq!(names, ["Windows", "Pop!_OS"]);
    }

    #[test]
    fn the_free_space_needs_gpt_an_efi_partition_and_room() {
        let disk = |efi: bool| Disk {
            path: PathBuf::from("/dev/nvme0n1"),
            model: String::new(),
            bytes: 1000 * GIB,
            removable: false,
            partitions: vec![install_engine::disks::Partition {
                path: PathBuf::from("/dev/nvme0n1p1"),
                bytes: GIB,
                fstype: Some("vfat".to_owned()),
                label: None,
                kind: if efi { Kind::Efi } else { Kind::Other },
            }],
        };
        let mut probe = probe_with(Vec::new());
        probe.free = 100 * GIB;
        assert!(free_possible(&probe, &disk(true), 12 * GIB));
        assert!(!free_possible(&probe, &disk(true), 120 * GIB));
        assert_eq!(disk_refusal(&probe, &disk(false)), Some(DiskRefusal::NoEfi));
        probe.gpt = false;
        assert_eq!(disk_refusal(&probe, &disk(true)), Some(DiskRefusal::NotGpt));
        assert!(!free_possible(&probe, &disk(true), 12 * GIB));
    }

    #[test]
    fn ubuntu_through_shim_warns_about_secure_boot() {
        let mut ubuntu = pop(Layout::Ext4, State::Ready, Some(20 * GIB));
        ubuntu.name = "Ubuntu".to_owned();
        if let Some(loader) = &mut ubuntu.loader {
            loader.kind = LoaderKind::Shim;
        }
        assert_eq!(
            secure_boot_system(&probe_with(vec![ubuntu])).as_deref(),
            Some("Ubuntu")
        );
        let mut on = probe_with(Vec::new());
        on.secure_boot = true;
        assert_eq!(secure_boot_system(&on).as_deref(), Some(""));
    }
}
