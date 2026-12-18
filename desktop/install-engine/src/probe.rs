//! What the window needs to offer SherlockOS beside the systems of a disk, read as root without
//! writing: each Windows partition, its state, the least size `ntfsresize` allows (ADR 0049); the
//! other Linux systems, their layout and least size, what starts them (lot S-41a, [`others`]);
//! the disk's free space; whether Secure Boot is on. The window runs
//! `pkexec sherlockos-install probe <disk>` and reads the JSON it prints.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};

use crate::disks::{self, Kind};
use crate::others::{self, Linux, Loader};
use crate::steps::{self, WindowsState};

/// A Windows partition, as the window shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Windows {
    pub partition: PathBuf,
    pub bytes: u64,
    pub state: WindowsState,
    /// The least size of the volume, when it can be read (ready volumes only).
    pub minimum: Option<u64>,
}

/// The probe of a disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Probe {
    pub device: PathBuf,
    pub windows: Vec<Windows>,
    /// The other Linux systems (lot S-41a).
    #[serde(default)]
    pub linux: Vec<Linux>,
    /// The loaders of the disk's EFI partitions, Windows' included.
    #[serde(default)]
    pub loaders: Vec<Loader>,
    /// The bytes of the disk's largest free space, aligned on 1 MiB, that no partition holds.
    #[serde(default)]
    pub free: u64,
    /// The disk's partition table is GPT: SherlockOS goes beside other systems on GPT only.
    #[serde(default)]
    pub gpt: bool,
    /// The firmware started the key with Secure Boot on.
    #[serde(default)]
    pub secure_boot: bool,
}

impl Probe {
    /// A probe that found nothing on `device`.
    pub fn empty(device: PathBuf) -> Self {
        Self {
            device,
            windows: Vec::new(),
            linux: Vec::new(),
            loaders: Vec::new(),
            free: 0,
            gpt: false,
            secure_boot: false,
        }
    }

    /// Whether a system kept on the disk can start with Secure Boot on (Windows, or a system
    /// started through shim), or Secure Boot is on now: SherlockOS then needs it turned off
    /// to start, until `sherlockos-secure-boot setup` (docs/secure-boot.md).
    pub fn secure_boot_kept(&self) -> bool {
        self.secure_boot
            || !self.windows.is_empty()
            || self.linux.iter().any(Linux::secure_boot)
            || self.loaders.iter().any(|l| l.kind.secure_boot())
    }
}

/// The firmware's variable that says whether Secure Boot is on (UEFI's global variable GUID).
pub const SECURE_BOOT_VARIABLE: &str =
    "/sys/firmware/efi/efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c";

/// Whether Secure Boot is on, from the bytes of its variable: four of attributes, then 1 or 0.
pub fn secure_boot_on(variable: &[u8]) -> bool {
    variable.get(4) == Some(&1)
}

/// Where the probe mounts a file system a moment, read-only.
const MOUNT_POINT: &str = "/run/sherlockos-install/probe";

/// The machine's own disks, read as root: their tools, and `mount` read-only.
pub struct System;

impl others::Reader for System {
    fn ask(&self, program: &str, args: &[&str]) -> Option<(bool, String)> {
        ask(program, args)
    }

    fn read_only(&self, node: &Path, fstype: &str, read: &mut dyn FnMut(&Path)) -> bool {
        // Nothing replayed, nothing written: ext4's journal and XFS's log left as they are,
        // btrfs's log tree too, and btrfs from its top so that its subvolumes show.
        let options: &[&str] = match fstype {
            "ext4" | "ext3" | "ext2" => &["ro,noload"],
            "btrfs" => &["ro,subvolid=5,rescue=nologreplay", "ro,subvolid=5"],
            "xfs" => &["ro,norecovery"],
            "vfat" => &["ro"],
            _ => &["ro"],
        };
        let point = Path::new(MOUNT_POINT);
        if std::fs::create_dir_all(point).is_err() {
            return false;
        }
        let shown = node.display().to_string();
        let mounted = options.iter().any(|option| {
            ask("mount", &["-t", fstype, "-o", option, &shown, MOUNT_POINT])
                .is_some_and(|(ok, _)| ok)
        });
        if !mounted {
            return false;
        }
        read(point);
        // The disk must be free again for the installation: a lazy unmount when the first fails.
        if !ask("umount", &[MOUNT_POINT]).is_some_and(|(ok, _)| ok) {
            let _ = ask("umount", &["--lazy", MOUNT_POINT]);
        }
        true
    }
}

/// Runs a program for what it says, nothing through a shell: success and both outputs.
fn ask(program: &str, args: &[&str]) -> Option<(bool, String)> {
    let output = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output()
        .inspect_err(|err| tracing::warn!(program, "{err}"))
        .ok()?;
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    Some((output.status.success(), text))
}

/// The partition types and file systems of `device` read as the engine reads them, without udev,
/// which may not have probed a disk just plugged in.
fn without_udev(device: &str) -> disks::Probed {
    let _ = ask("udevadm", &["settle", "--timeout=30"]);
    let types = ask("sfdisk", &["--json", device])
        .filter(|(ok, _)| *ok)
        .and_then(|(_, json)| disks::table_types(&json).ok())
        .unwrap_or_default();
    let filesystems = types
        .iter()
        .filter_map(|(node, _)| {
            let part = node.display().to_string();
            let args = ["--probe", "--match-tag", "TYPE", "--output", "value", &part];
            ask("blkid", &args)
                .filter(|(ok, said)| *ok && !said.trim().is_empty())
                .map(|(_, said)| (node.clone(), said.trim().to_owned()))
        })
        .collect();
    disks::Probed { types, filesystems }
}

/// Reads `device`'s systems and free space. Writes nothing: `ntfsfix --no-action`,
/// `ntfsresize --info`, the Linux file systems mounted read-only.
pub fn probe(device: &Path) -> Result<Probe, String> {
    let shown = device.display().to_string();
    let (ok, listing) = ask(
        "lsblk",
        &[
            "--json",
            "--bytes",
            "--output",
            disks::LSBLK_COLUMNS,
            &shown,
        ],
    )
    .ok_or("lsblk could not run")?;
    if !ok {
        return Err(format!("lsblk failed on {shown}"));
    }
    let table = ask("sfdisk", &["--json", &shown])
        .filter(|(ok, _)| *ok)
        .map(|(_, json)| json);
    let disk = disks::parse_with(&listing, &without_udev(&shown))
        .map_err(|err| err.to_string())?
        .into_iter()
        .next()
        .ok_or_else(|| format!("{shown} is in use or not a disk"))?;
    let mut windows = Vec::new();
    for part in disk.partitions.iter().filter(|p| p.kind == Kind::Windows) {
        let path = part.path.display().to_string();
        let state = if part.fstype.as_deref() == Some("BitLocker") {
            WindowsState::BitLocker
        } else {
            ask("ntfsfix", &["--no-action", &path]).map_or(WindowsState::Unclean, |(ok, said)| {
                WindowsState::from_ntfsfix(&said, ok)
            })
        };
        let minimum = (state == WindowsState::Ready)
            .then(|| ask("ntfsresize", &["--info", "--no-progress-bar", &path]))
            .flatten()
            .and_then(|(_, said)| steps::ntfs_minimum(&said));
        windows.push(Windows {
            partition: part.path.clone(),
            bytes: part.bytes,
            state,
            minimum,
        });
    }
    let survey = others::survey(&disk, &System);
    let mut probe = Probe {
        windows,
        linux: survey.linux,
        loaders: survey.loaders,
        secure_boot: std::fs::read(SECURE_BOOT_VARIABLE).is_ok_and(|v| secure_boot_on(&v)),
        ..Probe::empty(device.to_path_buf())
    };
    if let Some(json) = table {
        (probe.gpt, probe.free) = free_space(&json);
    }
    Ok(probe)
}

/// Whether `sfdisk --json` shows a GPT table, and the bytes of its largest free space.
pub fn free_space(json: &str) -> (bool, u64) {
    let gpt = serde_json::from_str::<serde_json::Value>(json)
        .is_ok_and(|v| v["partitiontable"]["label"] == "gpt");
    let free = steps::table(json).map_or(0, |table| table.largest_gap_bytes());
    (gpt, if gpt { free } else { 0 })
}

/// The sizes the window's slider offers Windows, in bytes: from what it needs, with room for
/// its updates, to what leaves SherlockOS its least room; and the size it advises, which leaves
/// SherlockOS 64 GiB when the disk allows it, counting the disk's `free` bytes that SherlockOS
/// gets too. `None` when SherlockOS does not fit.
pub fn windows_range(
    windows: &Windows,
    sherlockos_least: u64,
    free: u64,
) -> Option<(u64, u64, u64)> {
    shrink_range(windows.bytes, windows.minimum?, sherlockos_least, free)
}

/// As [`windows_range`], for any system's partition of `bytes` whose files need `needs` bytes:
/// Windows, or another Linux system's ext4 or btrfs (lot S-41c).
pub fn shrink_range(
    bytes: u64,
    needs: u64,
    sherlockos_least: u64,
    free: u64,
) -> Option<(u64, u64, u64)> {
    const GIB: u64 = 1 << 30;
    // The system keeps a tenth more than its files and 8 GiB for its updates.
    let least = (needs + needs / 10 + 8 * GIB).max(crate::plan::SHRINK_MIN_BYTES);
    let most = bytes.checked_sub(sherlockos_least)?;
    if least > most {
        return None;
    }
    let advised = (bytes + free).saturating_sub(64 * GIB).clamp(least, most);
    Some((least, most, advised))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1 << 30;

    fn windows(bytes: u64, minimum: u64) -> Windows {
        Windows {
            partition: PathBuf::from("/dev/nvme0n1p3"),
            bytes,
            state: WindowsState::Ready,
            minimum: Some(minimum),
        }
    }

    #[test]
    fn the_range_leaves_windows_room_and_advises_64_gib() {
        let (least, most, advised) =
            windows_range(&windows(500 * GIB, 100 * GIB), 12 * GIB, 0).unwrap();
        assert_eq!(least, 118 * GIB);
        assert_eq!(most, 488 * GIB);
        assert_eq!(advised, 436 * GIB);
        // A small disk: SherlockOS gets what it can.
        let (least, most, advised) =
            windows_range(&windows(80 * GIB, 30 * GIB), 12 * GIB, 0).unwrap();
        assert_eq!((least, most, advised), (41 * GIB, 68 * GIB, 41 * GIB));
        // No room at all.
        assert!(windows_range(&windows(60 * GIB, 40 * GIB), 12 * GIB, 0).is_none());
    }

    /// The disk's free room counts in SherlockOS's 64 GiB: with 40 GiB free, Windows is advised
    /// to give 24 GiB only; with more than 64 GiB free, the least shrink.
    #[test]
    fn the_free_room_counts_in_the_advice() {
        let (_, most, advised) =
            windows_range(&windows(500 * GIB, 100 * GIB), 12 * GIB, 40 * GIB).unwrap();
        assert_eq!(advised, 476 * GIB);
        assert_eq!(500 * GIB - advised + 40 * GIB, 64 * GIB);
        let (_, _, advised) =
            windows_range(&windows(500 * GIB, 100 * GIB), 12 * GIB, 400 * GIB).unwrap();
        assert_eq!(advised, most);
    }

    #[test]
    fn the_probe_is_read_back() {
        let probe = Probe {
            windows: vec![windows(40 * GIB, 5 * GIB)],
            ..Probe::empty(PathBuf::from("/dev/vdb"))
        };
        let json = serde_json::to_string(&probe).unwrap();
        assert!(json.contains("\"state\":\"ready\""));
        assert_eq!(serde_json::from_str::<Probe>(&json).unwrap(), probe);
        // An older engine's probe, without the Linux systems, is read too.
        let older = r#"{"device":"/dev/vdb","windows":[]}"#;
        assert_eq!(
            serde_json::from_str::<Probe>(older).unwrap(),
            Probe::empty(PathBuf::from("/dev/vdb"))
        );
    }

    #[test]
    fn secure_boot_is_read_from_its_variable() {
        assert!(secure_boot_on(&[6, 0, 0, 0, 1]));
        assert!(!secure_boot_on(&[6, 0, 0, 0, 0]));
        assert!(!secure_boot_on(&[]));
    }

    #[test]
    fn the_free_space_is_counted_on_gpt_only() {
        let gpt = r#"{ "partitiontable": { "label": "gpt", "sectorsize": 512,
            "firstlba": 2048, "lastlba": 41943006, "partitions": [
              { "node": "/dev/vdb1", "start": 2048, "size": 1048576 } ] } }"#;
        let (is_gpt, free) = free_space(gpt);
        assert!(is_gpt);
        assert_eq!(free, (41943007 - 1050624) / 2048 * 2048 * 512);
        let dos = gpt.replace("\"gpt\"", "\"dos\"");
        assert_eq!(free_space(&dos), (false, 0));
        assert_eq!(free_space("not json"), (false, 0));
    }
}
