//! The other Linux systems of a disk (lot S-41a, `docs/installer.md`): which they are (their
//! `os-release`), how their root is laid out (ext4, btrfs, LUKS, LVM, XFS), whether SherlockOS
//! may make room in it, and what starts them from an EFI partition (systemd-boot, shim and GRUB).
//!
//! Read as root without writing anything: each file system is mounted read-only a moment, without
//! replaying its journal ([`Reader`]); its sizes come from its own tools (`dumpe2fs`,
//! `resize2fs -P`, `btrfs inspect-internal dump-super`), which read it unmounted.

use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::disks::{Disk, Kind};

const GIB: u64 = 1 << 30;

/// What `os-release` says of a system.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OsRelease {
    /// `NAME`: « Pop!_OS », « Ubuntu », « Fedora Linux ».
    pub name: String,
    /// `PRETTY_NAME`: « Pop!_OS 22.04 LTS ».
    pub pretty_name: String,
    /// `ID`: `pop`, `ubuntu`, `fedora`, `linuxmint`.
    pub id: String,
    /// `ID_LIKE`: `ubuntu debian` for Pop!_OS and Linux Mint.
    pub id_like: Vec<String>,
}

/// Reads an `os-release` file (os-release(5)): `KEY=value`, the value perhaps quoted.
pub fn os_release(text: &str) -> Option<OsRelease> {
    let mut found = OsRelease::default();
    for line in text.lines().map(str::trim) {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = unquote(value.trim());
        match key.trim() {
            "NAME" => found.name = value,
            "PRETTY_NAME" => found.pretty_name = value,
            "ID" => found.id = value,
            "ID_LIKE" => found.id_like = value.split_whitespace().map(str::to_owned).collect(),
            _ => {}
        }
    }
    if found.name.is_empty() {
        // os-release(5): « If not set, a default of "NAME=Linux" may be used ».
        if found.id.is_empty() && found.pretty_name.is_empty() {
            return None;
        }
        found.name = "Linux".to_owned();
    }
    if found.pretty_name.is_empty() {
        found.pretty_name = found.name.clone();
    }
    Some(found)
}

fn unquote(value: &str) -> String {
    let inner = value
        .strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .or_else(|| value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')))
        .unwrap_or(value);
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(next) = chars.next() {
                out.push(next);
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Reads `inner` inside a file system mounted at `top`, its links followed inside it: an
/// absolute link (`/etc/os-release` → `/usr/lib/os-release`) means the system's own path, never
/// the key's. A file larger than 64 KiB, or a loop of links, reads nothing.
pub fn read_inside(top: &Path, inner: &str) -> Option<String> {
    let mut path = PathBuf::from(inner.trim_start_matches('/'));
    for _ in 0..8 {
        let full = top.join(&path);
        let meta = std::fs::symlink_metadata(&full).ok()?;
        if meta.file_type().is_symlink() {
            let link = std::fs::read_link(&full).ok()?;
            let base = path.parent().map(Path::to_path_buf).unwrap_or_default();
            path = normalize(&if link.is_absolute() {
                link
            } else {
                base.join(link)
            })?;
            continue;
        }
        if !meta.is_file() || meta.len() > 64 * 1024 {
            return None;
        }
        // A folder of the path may be a link too: each part is checked to stay inside.
        if !stays_inside(top, &path) {
            return None;
        }
        return std::fs::read_to_string(full).ok();
    }
    None
}

/// A path made relative to the file system's top, `..` resolved without leaving it.
fn normalize(path: &Path) -> Option<PathBuf> {
    let mut parts: Vec<&std::ffi::OsStr> = Vec::new();
    for component in path.components() {
        match component {
            Component::RootDir | Component::CurDir | Component::Prefix(_) => {}
            Component::ParentDir => {
                parts.pop();
            }
            Component::Normal(part) => parts.push(part),
        }
    }
    (!parts.is_empty()).then(|| parts.iter().collect())
}

/// Whether no folder on the way to `inner` is a link: such a link would lead out of `top`.
fn stays_inside(top: &Path, inner: &Path) -> bool {
    let mut here = top.to_path_buf();
    let parts: Vec<_> = inner.components().collect();
    for part in parts.iter().take(parts.len().saturating_sub(1)) {
        here.push(part);
        match std::fs::symlink_metadata(&here) {
            Ok(meta) if meta.is_dir() => {}
            _ => return false,
        }
    }
    true
}

/// The subvolumes where systems keep their root on btrfs, looked at first: Ubuntu's and
/// Pop!_OS's `@`, Fedora's `root`, Debian's `@rootfs`, openSUSE's `@`.
const ROOT_SUBVOLUMES: &[&str] = &["@", "root", "@rootfs", "@root"];

/// The root of a system in a file system mounted at `top` (btrfs from its top, `subvolid=5`): the
/// file system itself, or one of the folders at its top (a subvolume), each with an
/// `etc/os-release` or `usr/lib/os-release`. The folder's name comes first, empty for the top.
pub fn find_root(top: &Path) -> Option<(String, OsRelease)> {
    let at = |folder: &str| {
        ["etc/os-release", "usr/lib/os-release"]
            .iter()
            // The system's root is the folder: its absolute links are read from there.
            .find_map(|file| read_inside(&top.join(folder), file).and_then(|t| os_release(&t)))
            .map(|release| (folder.to_owned(), release))
    };
    if let Some(found) = at("") {
        return Some(found);
    }
    let mut folders: Vec<String> = std::fs::read_dir(top)
        .ok()?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| e.file_name().to_str().map(str::to_owned))
        // Snapshots hold copies of a root: the root itself is elsewhere.
        .filter(|name| !name.to_lowercase().contains("snapshot") && !name.starts_with('.'))
        .collect();
    folders.sort_by_key(|name| {
        (
            ROOT_SUBVOLUMES
                .iter()
                .position(|r| r == name)
                .unwrap_or(ROOT_SUBVOLUMES.len()),
            name.clone(),
        )
    });
    folders.iter().find_map(|folder| at(folder))
}

/// How a system's root is laid out on its partition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Layout {
    /// ext4: checked by `e2fsck -f`, shrunk by `resize2fs` unmounted.
    Ext4,
    /// btrfs on one device: shrunk by `btrfs filesystem resize`, mounted.
    Btrfs,
    /// XFS: it cannot be shrunk at all.
    Xfs,
    /// Encrypted by LUKS (with LVM inside, as Pop!_OS and Ubuntu encrypt): unreadable here.
    Luks,
    /// LVM's volumes, not encrypted.
    Lvm,
    /// Anything else: btrfs on several devices, f2fs…
    Other,
}

impl Layout {
    /// From the file system's type, as blkid names it.
    pub fn from_fstype(fstype: &str) -> Option<Self> {
        Some(match fstype {
            "ext4" => Self::Ext4,
            "btrfs" => Self::Btrfs,
            "xfs" => Self::Xfs,
            "crypto_LUKS" => Self::Luks,
            "LVM2_member" => Self::Lvm,
            "ext3" | "ext2" | "f2fs" | "jfs" | "reiserfs" | "bcachefs" => Self::Other,
            _ => return None,
        })
    }

    /// Whether the installer shrinks it itself.
    pub fn shrinkable(self) -> bool {
        matches!(self, Self::Ext4 | Self::Btrfs)
    }
}

/// Whether a system's root may be shrunk now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    /// Shut down cleanly.
    Ready,
    /// Hibernated: its memory waits in its swap, its files as it left them.
    Hibernated,
    /// Not shut down cleanly (its journal not replayed), or with errors its own check must mend.
    Unclean,
}

impl State {
    /// Why it cannot be shrunk, for the journal; the window has its own words.
    pub fn refusal(self) -> Option<&'static str> {
        match self {
            Self::Ready => None,
            Self::Hibernated => Some("the system is hibernated: start it, then shut it down fully"),
            Self::Unclean => Some(
                "its file system was not shut down cleanly or holds errors: start the system, \
                 then shut it down fully",
            ),
        }
    }
}

/// What starts a system from an EFI partition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LoaderKind {
    /// systemd-boot (`EFI/systemd/systemd-bootx64.efi`), Pop!_OS's: not signed for Secure Boot.
    SystemdBoot,
    /// shim, signed by Microsoft, then GRUB: Ubuntu's, Fedora's, Debian's, Mint's.
    Shim,
    /// GRUB alone.
    Grub,
    /// Windows' boot manager.
    Windows,
    /// rEFInd or another.
    Other,
}

impl LoaderKind {
    /// Whether the system it starts can start with Secure Boot on: shim and Windows are signed
    /// by Microsoft.
    pub fn secure_boot(self) -> bool {
        matches!(self, Self::Shim | Self::Windows)
    }
}

/// A boot loader on an EFI partition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Loader {
    /// The EFI partition.
    pub efi: PathBuf,
    /// Its path there, as GRUB's `chainloader` takes it: `/EFI/systemd/systemd-bootx64.efi`.
    pub path: String,
    pub kind: LoaderKind,
    /// The name its folder or its entries give: « Pop!_OS », « ubuntu ».
    pub name: String,
    /// The file systems its configuration names (`root=UUID=…`, `search.fs_uuid`): the systems
    /// it starts.
    #[serde(default)]
    pub uuids: Vec<String>,
}

/// The folders of `EFI/` that hold no loader of a system: the fallback path, SherlockOS's own,
/// unified kernels, Pop!_OS's kernels and recovery, firmware tools.
fn not_a_system(folder: &str) -> bool {
    let lower = folder.to_lowercase();
    [
        "boot",
        "sherlockos",
        "linux",
        "tools",
        "dell",
        "hp",
        "lenovo",
    ]
    .contains(&lower.as_str())
        || lower.starts_with("pop_os-")
        || lower.starts_with("recovery-")
}

/// Finds a file of `folder` without case, as FAT keeps names.
fn file_in(folder: &Path, name: &str) -> Option<String> {
    std::fs::read_dir(folder).ok()?.flatten().find_map(|entry| {
        let found = entry.file_name().to_str()?.to_owned();
        (found.eq_ignore_ascii_case(name) && entry.file_type().is_ok_and(|t| t.is_file()))
            .then_some(found)
    })
}

/// The UUIDs a text names: `root=UUID=…`, `search.fs_uuid …`, `--fs-uuid …`.
fn uuids_in(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for word in text.split(|c: char| c.is_whitespace() || c == '"' || c == '\'') {
        let candidate = word
            .strip_prefix("root=UUID=")
            .or_else(|| word.strip_prefix("UUID="))
            .unwrap_or(word);
        let uuid = candidate.len() == 36
            && candidate.chars().enumerate().all(|(i, c)| match i {
                8 | 13 | 18 | 23 => c == '-',
                _ => c.is_ascii_hexdigit(),
            });
        let lower = candidate.to_lowercase();
        if uuid && !found.contains(&lower) {
            found.push(lower);
        }
    }
    found
}

/// The entries of systemd-boot (`loader/entries/*.conf`), sorted by name: their titles and the
/// UUIDs of their options. Recovery entries come last.
fn systemd_entries(top: &Path) -> Vec<(String, Vec<String>)> {
    let Some(folder) = dir_in(top, "loader").and_then(|l| dir_in(&l, "entries")) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("conf"))
                })
                .collect()
        })
        .unwrap_or_default();
    files.sort_by_key(|p| {
        let name = p.to_string_lossy().to_lowercase();
        (name.contains("recovery"), name)
    });
    files
        .iter()
        .filter_map(|file| {
            let text = std::fs::read_to_string(file).ok()?;
            let title = text
                .lines()
                .find_map(|l| l.trim().strip_prefix("title"))
                .map(|t| t.trim().to_owned())?;
            Some((title, uuids_in(&text)))
        })
        .collect()
}

/// A folder of `parent` found without case.
fn dir_in(parent: &Path, name: &str) -> Option<PathBuf> {
    std::fs::read_dir(parent).ok()?.flatten().find_map(|entry| {
        let found = entry.file_name();
        (found.to_str()?.eq_ignore_ascii_case(name) && entry.file_type().is_ok_and(|t| t.is_dir()))
            .then(|| entry.path())
    })
}

/// The loaders on an EFI partition mounted at `top`: in each folder of `EFI/`, shim before GRUB
/// (shim starts GRUB), systemd-boot, Windows' boot manager. SherlockOS's folder and the fallback
/// path are left out: they are no other system's.
pub fn loaders(top: &Path, efi: &Path) -> Vec<Loader> {
    let Some(efi_dir) = dir_in(top, "EFI") else {
        return Vec::new();
    };
    let mut folders: Vec<(String, PathBuf)> = std::fs::read_dir(&efi_dir)
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                .filter_map(|e| Some((e.file_name().to_str()?.to_owned(), e.path())))
                .collect()
        })
        .unwrap_or_default();
    folders.sort();
    let efi_name = efi_dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("EFI")
        .to_owned();
    let mut found = Vec::new();
    for (folder, path) in folders {
        if not_a_system(&folder) {
            continue;
        }
        let at = |file: &str| format!("/{efi_name}/{folder}/{file}");
        if folder.eq_ignore_ascii_case("microsoft") {
            let boot = dir_in(&path, "Boot");
            if let Some(file) = boot.as_deref().and_then(|b| file_in(b, "bootmgfw.efi")) {
                let boot_name = boot
                    .as_deref()
                    .and_then(|b| b.file_name())
                    .and_then(|n| n.to_str())
                    .unwrap_or("Boot")
                    .to_owned();
                found.push(Loader {
                    efi: efi.to_path_buf(),
                    path: at(&format!("{boot_name}/{file}")),
                    kind: LoaderKind::Windows,
                    name: "Windows Boot Manager".to_owned(),
                    uuids: Vec::new(),
                });
            }
            continue;
        }
        let config_uuids = file_in(&path, "grub.cfg")
            .and_then(|f| std::fs::read_to_string(path.join(f)).ok())
            .map(|text| uuids_in(&text))
            .unwrap_or_default();
        let candidates = [
            ("shimx64.efi", LoaderKind::Shim),
            ("grubx64.efi", LoaderKind::Grub),
            ("systemd-bootx64.efi", LoaderKind::SystemdBoot),
            ("refind_x64.efi", LoaderKind::Other),
        ];
        let Some((file, kind)) = candidates
            .iter()
            .find_map(|(name, kind)| file_in(&path, name).map(|f| (f, *kind)))
        else {
            continue;
        };
        let (name, uuids) = if kind == LoaderKind::SystemdBoot {
            let entries = systemd_entries(top);
            let title = entries
                .first()
                .map_or_else(|| "Linux Boot Manager".to_owned(), |(t, _)| t.clone());
            let mut uuids: Vec<String> = Vec::new();
            for (_, list) in &entries {
                for uuid in list {
                    if !uuids.contains(uuid) {
                        uuids.push(uuid.clone());
                    }
                }
            }
            (title, uuids)
        } else {
            (folder.clone(), config_uuids)
        };
        found.push(Loader {
            efi: efi.to_path_buf(),
            path: at(&file),
            kind,
            name,
            uuids,
        });
    }
    found
}

/// Another Linux system of the disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Linux {
    /// Its name, from `os-release` (« Pop!_OS »), or from its loader when its root cannot be
    /// read (encrypted); empty when nothing names it.
    pub name: String,
    /// « Pop!_OS 22.04 LTS ».
    pub pretty_name: String,
    /// `os-release`'s `ID`: `pop`.
    pub id: String,
    /// `os-release`'s `ID_LIKE`: `ubuntu debian`.
    #[serde(default)]
    pub id_like: Vec<String>,
    /// The partition of its root.
    pub partition: PathBuf,
    pub bytes: u64,
    pub layout: Layout,
    pub state: State,
    /// The least size of its file system (ext4 and btrfs, ready ones only).
    pub minimum: Option<u64>,
    /// What starts it from an EFI partition, when found.
    pub loader: Option<Loader>,
}

impl Linux {
    /// Whether SherlockOS may shrink it: ext4 or btrfs, shut down cleanly, its least size read.
    pub fn shrinkable(&self) -> bool {
        self.layout.shrinkable() && self.state == State::Ready && self.minimum.is_some()
    }

    /// Whether it can start with Secure Boot on: started through shim.
    pub fn secure_boot(&self) -> bool {
        self.loader.as_ref().is_some_and(|l| l.kind.secure_boot())
    }
}

/// An ext4 file system's header, as `dumpe2fs -h` prints it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ext4Header {
    pub block_size: u64,
    pub block_count: u64,
    pub free_blocks: u64,
    /// `Filesystem state: clean`, without errors.
    pub clean: bool,
    /// Its journal waits to be replayed: the system was not shut down cleanly.
    pub needs_recovery: bool,
}

/// Reads `dumpe2fs -h` (with `LC_ALL=C`).
pub fn ext4_header(said: &str) -> Option<Ext4Header> {
    let field = |name: &str| {
        said.lines().find_map(|line| {
            let (key, value) = line.split_once(':')?;
            (key.trim() == name).then(|| value.trim().to_owned())
        })
    };
    let number = |name: &str| field(name)?.parse::<u64>().ok();
    Some(Ext4Header {
        block_size: number("Block size")?,
        block_count: number("Block count")?,
        free_blocks: number("Free blocks")?,
        clean: field("Filesystem state").is_some_and(|s| s == "clean"),
        needs_recovery: field("Filesystem features")
            .is_some_and(|f| f.split_whitespace().any(|w| w == "needs_recovery")),
    })
}

/// The least size of an ext4 file system in bytes, from `resize2fs -P` (« Estimated minimum
/// size of the filesystem: N », in blocks).
pub fn ext4_minimum(said: &str, block_size: u64) -> Option<u64> {
    let blocks: u64 = said
        .lines()
        .find_map(|l| {
            l.trim()
                .strip_prefix("Estimated minimum size of the filesystem:")
        })?
        .trim()
        .parse()
        .ok()?;
    Some(blocks * block_size)
}

/// A btrfs file system's superblock, as `btrfs inspect-internal dump-super` prints it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BtrfsSuper {
    pub total_bytes: u64,
    /// What its files and metadata hold.
    pub bytes_used: u64,
    pub devices: u64,
}

/// Reads `btrfs inspect-internal dump-super`.
pub fn btrfs_super(said: &str) -> Option<BtrfsSuper> {
    let number = |name: &str| {
        said.lines().find_map(|line| {
            let mut words = line.split_whitespace();
            (words.next()? == name).then_some(())?;
            words.next()?.parse::<u64>().ok()
        })
    };
    Some(BtrfsSuper {
        total_bytes: number("total_bytes")?,
        bytes_used: number("bytes_used")?,
        devices: number("num_devices")?,
    })
}

/// The least size btrfs is shrunk to: what it holds, a quarter more for its metadata, kept twice
/// on one device, and its chunks, and 1 GiB. A resize btrfs cannot do fails without a change.
pub fn btrfs_minimum(block: &BtrfsSuper) -> u64 {
    (block.bytes_used + block.bytes_used / 4 + GIB).min(block.total_bytes)
}

/// How the disks are read: by running their tools, and mounting a file system read-only.
pub trait Reader {
    /// Runs a program, nothing through a shell (`LC_ALL=C`): its success and both its outputs.
    fn ask(&self, program: &str, args: &[&str]) -> Option<(bool, String)>;

    /// Mounts `node`'s file system of type `fstype` read-only, without replaying its journal,
    /// gives its top to `read`, then unmounts it. False when it could not be mounted.
    fn read_only(&self, node: &Path, fstype: &str, read: &mut dyn FnMut(&Path)) -> bool;
}

/// What the probe found of the other systems of a disk.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Survey {
    pub linux: Vec<Linux>,
    /// Every loader of the disk's EFI partitions.
    pub loaders: Vec<Loader>,
}

/// The file system's UUID of a partition, from blkid.
fn uuid_of(reader: &dyn Reader, node: &str) -> Option<String> {
    reader
        .ask(
            "blkid",
            &["--probe", "--match-tag", "UUID", "--output", "value", node],
        )
        .filter(|(ok, _)| *ok)
        .map(|(_, said)| said.trim().to_lowercase())
        .filter(|uuid| !uuid.is_empty())
}

/// Reads the Linux systems of `disk` and the loaders of its EFI partitions.
pub fn survey(disk: &Disk, reader: &dyn Reader) -> Survey {
    // A swap partition holding a hibernated memory: blkid names its signature swsuspend.
    let hibernated = disk
        .partitions
        .iter()
        .any(|p| p.fstype.as_deref() == Some("swsuspend"));
    let mut survey = Survey::default();
    let mut uuids: Vec<(usize, String)> = Vec::new();
    for part in &disk.partitions {
        let node = part.path.display().to_string();
        let fstype = part.fstype.clone().unwrap_or_default();
        if part.kind == Kind::Efi {
            let mut found = Vec::new();
            reader.read_only(&part.path, "vfat", &mut |top| {
                found = loaders(top, &part.path);
            });
            survey.loaders.extend(found);
            continue;
        }
        let Some(layout) = Layout::from_fstype(&fstype) else {
            continue;
        };
        let mut linux = Linux {
            name: String::new(),
            pretty_name: String::new(),
            id: String::new(),
            id_like: Vec::new(),
            partition: part.path.clone(),
            bytes: part.bytes,
            layout,
            state: if hibernated {
                State::Hibernated
            } else {
                State::Ready
            },
            minimum: None,
            loader: None,
        };
        if matches!(layout, Layout::Luks | Layout::Lvm) {
            // Unreadable without its passphrase, or LVM's volumes: named by its loader below.
            survey.linux.push(linux);
            continue;
        }
        let mut release = None;
        let readable = reader.read_only(&part.path, &fstype, &mut |top| {
            release = find_root(top);
        });
        let Some((_, release)) = release.filter(|_| readable) else {
            // A file system without a system: another one's /home, data.
            continue;
        };
        linux.name = release.name;
        linux.pretty_name = release.pretty_name;
        linux.id = release.id;
        linux.id_like = release.id_like;
        match layout {
            Layout::Ext4 => {
                let header = reader
                    .ask("dumpe2fs", &["-h", &node])
                    .and_then(|(_, said)| ext4_header(&said));
                if let Some(header) = header {
                    if (!header.clean || header.needs_recovery) && linux.state == State::Ready {
                        linux.state = State::Unclean;
                    }
                    if linux.state == State::Ready {
                        linux.minimum = reader
                            .ask("resize2fs", &["-P", &node])
                            .and_then(|(_, said)| ext4_minimum(&said, header.block_size));
                    }
                }
            }
            Layout::Btrfs => {
                let block = reader
                    .ask("btrfs", &["inspect-internal", "dump-super", &node])
                    .and_then(|(_, said)| btrfs_super(&said));
                match block {
                    Some(block) if block.devices == 1 => {
                        if linux.state == State::Ready {
                            linux.minimum = Some(btrfs_minimum(&block));
                        }
                    }
                    // On several devices: not shrunk here.
                    _ => linux.layout = Layout::Other,
                }
            }
            _ => {}
        }
        if let Some(uuid) = uuid_of(reader, &node) {
            uuids.push((survey.linux.len(), uuid));
        }
        survey.linux.push(linux);
    }
    attach_loaders(&mut survey, &uuids);
    survey
}

/// Gives each system the loader that starts it: the one whose configuration names its file
/// system's UUID, else the folder of its `ID` (or systemd-boot's entries by their title), else
/// the folder of one of its `ID_LIKE` (Mint's shim is in `EFI/ubuntu`). A system whose root
/// cannot be read (encrypted) takes a loader nobody took, and its name.
fn attach_loaders(survey: &mut Survey, uuids: &[(usize, String)]) {
    let mut taken = vec![false; survey.loaders.len()];
    let pick = |loaders: &[Loader], taken: &mut [bool], test: &dyn Fn(&Loader) -> bool| {
        let index = (0..loaders.len())
            .find(|&i| !taken[i] && loaders[i].kind != LoaderKind::Windows && test(&loaders[i]))?;
        taken[index] = true;
        Some(loaders[index].clone())
    };
    let folder = |l: &Loader| l.path.split('/').nth(2).unwrap_or_default().to_lowercase();
    for (index, uuid) in uuids {
        let found = pick(&survey.loaders, &mut taken, &|l| l.uuids.contains(uuid));
        if found.is_some() {
            survey.linux[*index].loader = found;
        }
    }
    for pass in 0..2 {
        for index in 0..survey.linux.len() {
            let linux = &survey.linux[index];
            if linux.loader.is_some() || linux.id.is_empty() {
                continue;
            }
            let (id, like, name) = (linux.id.clone(), linux.id_like.clone(), linux.name.clone());
            let found = pick(&survey.loaders, &mut taken, &|l| match pass {
                0 => folder(l) == id || (l.kind == LoaderKind::SystemdBoot && l.name == name),
                _ => like.contains(&folder(l)),
            });
            survey.linux[index].loader = found;
        }
    }
    for index in 0..survey.linux.len() {
        if survey.linux[index].loader.is_some() || !survey.linux[index].name.is_empty() {
            continue;
        }
        if let Some(loader) = pick(&survey.loaders, &mut taken, &|_| true) {
            survey.linux[index].name = display_name(&loader);
            survey.linux[index].pretty_name = survey.linux[index].name.clone();
            survey.linux[index].loader = Some(loader);
        }
    }
}

/// The name a loader gives its system when nothing else does: systemd-boot's entry title
/// (« Pop!_OS »), or the folder's name as its makers write it.
pub fn display_name(loader: &Loader) -> String {
    if loader.kind == LoaderKind::SystemdBoot || loader.kind == LoaderKind::Windows {
        return loader.name.clone();
    }
    match loader.name.to_lowercase().as_str() {
        "ubuntu" => "Ubuntu".to_owned(),
        "fedora" => "Fedora Linux".to_owned(),
        "debian" => "Debian".to_owned(),
        "opensuse" | "opensuse-secureboot" => "openSUSE".to_owned(),
        "pop" | "pop_os" => "Pop!_OS".to_owned(),
        "linuxmint" => "Linux Mint".to_owned(),
        "manjaro" => "Manjaro".to_owned(),
        "arch" | "grub" => "Arch Linux".to_owned(),
        "centos" => "CentOS".to_owned(),
        "rocky" => "Rocky Linux".to_owned(),
        "almalinux" => "AlmaLinux".to_owned(),
        _ => loader.name.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn os_release_is_read_as_os_release_5_says() {
        let pop = os_release(
            "NAME=\"Pop!_OS\"\nVERSION=\"22.04 LTS\"\nID=pop\nID_LIKE=\"ubuntu debian\"\n\
             PRETTY_NAME=\"Pop!_OS 22.04 LTS\"\n# a comment\n",
        )
        .unwrap();
        assert_eq!(pop.name, "Pop!_OS");
        assert_eq!(pop.pretty_name, "Pop!_OS 22.04 LTS");
        assert_eq!(pop.id, "pop");
        assert_eq!(pop.id_like, ["ubuntu", "debian"]);
        let fedora = os_release("NAME='Fedora Linux'\nID=fedora\n").unwrap();
        assert_eq!(fedora.pretty_name, "Fedora Linux");
        let escaped = os_release("NAME=\"A \\\"quoted\\\" one\"").unwrap();
        assert_eq!(escaped.name, "A \"quoted\" one");
        assert_eq!(os_release("ID=x\n").unwrap().name, "Linux");
        assert!(os_release("nothing here\n").is_none());
    }

    #[test]
    fn dumpe2fs_tells_a_clean_ext4_from_one_to_mend() {
        let clean = "Filesystem volume name:   <none>\nFilesystem features:      has_journal \
                     ext_attr extent 64bit\nFilesystem state:         clean\n\
                     Block count:              65536\nFree blocks:              55989\n\
                     Block size:               4096\n";
        let header = ext4_header(clean).unwrap();
        assert_eq!(header.block_size, 4096);
        assert_eq!(header.block_count, 65536);
        assert_eq!(header.free_blocks, 55989);
        assert!(header.clean && !header.needs_recovery);
        let left = clean.replace("64bit", "64bit needs_recovery");
        assert!(ext4_header(&left).unwrap().needs_recovery);
        let errors = clean.replace("state:         clean", "state:         clean with errors");
        assert!(!ext4_header(&errors).unwrap().clean);
        assert_eq!(
            ext4_minimum(
                "resize2fs 1.47.4 (6-Mar-2025)\nEstimated minimum size of the filesystem: 13695\n",
                4096
            ),
            Some(13695 * 4096)
        );
    }

    #[test]
    fn btrfs_s_superblock_gives_its_least_size() {
        let said = "superblock: bytenr=65536, device=b.img\n\
                    total_bytes\t\t1099511627776\nbytes_used\t\t214748364800\n\
                    num_devices\t\t1\ndev_item.total_bytes\t1099511627776\n";
        let block = btrfs_super(said).unwrap();
        assert_eq!(block.devices, 1);
        assert_eq!(block.bytes_used, 200 * GIB);
        assert_eq!(btrfs_minimum(&block), 251 * GIB);
        let small = BtrfsSuper {
            total_bytes: GIB,
            bytes_used: GIB / 2,
            devices: 1,
        };
        assert_eq!(btrfs_minimum(&small), GIB);
    }

    #[test]
    fn uuids_are_read_from_loader_configurations() {
        let entry = "title Pop!_OS\nlinux /EFI/Pop_OS-abc/vmlinuz.efi\n\
                     options root=UUID=2B3C4D5E-1111-2222-3333-444455556666 ro quiet\n";
        assert_eq!(uuids_in(entry), ["2b3c4d5e-1111-2222-3333-444455556666"]);
        let grub = "search.fs_uuid 0f0e0d0c-aaaa-bbbb-cccc-ddddeeeeffff root hd0,gpt2\n";
        assert_eq!(uuids_in(grub), ["0f0e0d0c-aaaa-bbbb-cccc-ddddeeeeffff"]);
        assert!(uuids_in("set prefix=($root)'/boot/grub'").is_empty());
    }

    #[test]
    fn layouts_are_named_and_only_ext4_and_btrfs_are_shrunk() {
        for (fstype, layout, shrunk) in [
            ("ext4", Layout::Ext4, true),
            ("btrfs", Layout::Btrfs, true),
            ("xfs", Layout::Xfs, false),
            ("crypto_LUKS", Layout::Luks, false),
            ("LVM2_member", Layout::Lvm, false),
            ("f2fs", Layout::Other, false),
        ] {
            let found = Layout::from_fstype(fstype).unwrap();
            assert_eq!(found, layout);
            assert_eq!(found.shrinkable(), shrunk, "{fstype}");
        }
        assert_eq!(Layout::from_fstype("vfat"), None);
        assert_eq!(Layout::from_fstype("swap"), None);
    }
}
