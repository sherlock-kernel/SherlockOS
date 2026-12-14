//! Choice of the renderer of the shell programs, before iced starts (ADR 0018).
//!
//! iced picks its renderer and its graphics adapter from environment variables only. Left
//! alone, wgpu asks every Vulkan driver of the machine for its adapters, and on a laptop with
//! a dedicated NVIDIA card that alone wakes the card up. So a program decides first, from
//! `/sys` (which never wakes a card): Vulkan through the driver of the chip that drives the
//! screen (AMD, Intel, NVIDIA's own driver), and that driver only; otherwise Vulkan on the
//! processor (Mesa's lavapipe), which keeps the glass translucent and the animations; and only
//! without lavapipe software rendering with tiny-skia, whose buffers are opaque (lot UI-09). A
//! dedicated card that does not drive the screen is never asked anything.
//!
//! Every program that draws with iced does this first thing in `main` (a test of sherlock-ui
//! checks it for every program of the workspace):
//!
//! ```no_run
//! let choice = sherlock_ui::gpu::Choice::detect();
//! // SAFETY: first statement of `main`, no other thread exists yet.
//! unsafe { choice.apply() };
//! ```
//!
//! If wgpu still finds no adapter (a compositor that cannot take GPU buffers, a broken
//! driver), iced falls back to tiny-skia by itself.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

/// PCI vendor of AMD.
#[cfg(test)]
const AMD: u16 = 0x1002;
/// Kernel driver of the AMD chips that Mesa's Vulkan driver (RADV) runs on.
#[cfg(test)]
const AMDGPU: &str = "amdgpu";

/// The kernel drivers of the chips the shell renders on, by family, and the file name prefixes
/// of the manifests of their Vulkan drivers (`radeon_icd.x86_64.json`…): RADV for AMD, ANV and
/// HASVK (older generations) for Intel, NVIDIA's own driver (lot UI-09). nouveau's (NVK) is
/// left out: too young for every card it would be asked to run.
const FAMILIES: [(&[&str], &[&str]); 3] = [
    (&["amdgpu"], &["radeon_icd"]),
    (&["i915", "xe"], &["intel_icd", "intel_hasvk_icd"]),
    (&["nvidia"], &["nvidia_icd"]),
];
/// Mesa's Vulkan driver on the processor: rendering without a usable chip (lot UI-09).
const LAVAPIPE: &[&str] = &["lvp_icd"];
/// Manifests of 32-bit libraries (Arch names them `radeon_icd.i686.json`): never for this
/// process.
const OTHER_ARCHES: [&str; 2] = [".i686.", ".i386."];

/// Variables that would bring another GPU back in, unset by `apply` and given back to child
/// processes: a driver added to the loader's list, the PRIME offload that enables NVIDIA's
/// implicit Vulkan layer (which loads `libGLX_nvidia.so.0`), Mesa's choice of another GPU.
const NEUTRALISED: [&str; 3] = [
    "VK_ADD_DRIVER_FILES",
    "__NV_PRIME_RENDER_OFFLOAD",
    "DRI_PRIME",
];

/// A graphics chip, as `/sys/class/drm/card*/device` describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chip {
    pub vendor: u16,
    /// Name of the kernel driver bound to the chip (`amdgpu`, `nvidia`, `i915`…).
    pub driver: String,
    /// The firmware showed its boot screen on this chip: on a laptop, the integrated one.
    pub boot_vga: bool,
}

/// What the program renders with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    /// `ICED_BACKEND` set by the user without wgpu, or with wgpu on a machine where the GPU
    /// cannot be narrowed down: nothing is changed.
    Inherited,
    /// Software rendering, with tiny-skia.
    Software(Reason),
    /// Vulkan, with only these driver manifests visible to the Vulkan loader. `user_backend`:
    /// `ICED_BACKEND` was set by the user (with wgpu) and is kept as it is. `software`: why it
    /// runs on the processor (lavapipe), when it does.
    Vulkan {
        manifests: Vec<PathBuf>,
        user_backend: bool,
        software: Option<Reason>,
    },
}

/// Why the program renders in software.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// No chip that drives the screen: no GPU (CI, a virtual machine), or several that claim
    /// it.
    NoScreenChip,
    /// The chip that drives the screen has a driver the shell does not use (nouveau, a
    /// virtual GPU).
    UnsupportedChip,
    /// Several chips of the family that drives the screen (an AMD APU and a Radeon card):
    /// their Vulkan driver would open both, and wake the dedicated one.
    SeveralChips,
    /// The chip that drives the screen has no manifest of its Vulkan driver.
    NoVulkanDriver,
    /// The rescue lock screen, in software whatever the machine (lot D-25c).
    Rescue,
}

impl Choice {
    /// Decides from `ICED_BACKEND` as the user set it, the chips and the Vulkan driver
    /// manifests found. The GPU is used when one chip drives the screen (`boot_vga`, or the
    /// only chip), its driver is one the shell renders on (`FAMILIES`), no other chip of that
    /// family would be opened with it, and its Vulkan driver is installed. Otherwise lavapipe,
    /// when installed, and tiny-skia last.
    pub fn choose(iced_backend: Option<&str>, chips: &[Chip], manifests: &[PathBuf]) -> Self {
        // Read like iced reads it: empty candidates are dropped, and an empty list is no
        // choice at all (iced then tries wgpu first, on any adapter).
        let iced_backend = iced_backend.filter(|b| b.split(',').any(|c| !c.is_empty()));
        let wants_wgpu = iced_backend.is_none_or(|b| b.split(',').any(|c| c == "wgpu"));
        if !wants_wgpu {
            return Self::Inherited;
        }
        let user_backend = iced_backend.is_some();
        let vulkan = |prefixes: &[&str], software| {
            let found: Vec<PathBuf> = manifests
                .iter()
                .filter(|path| is_manifest(path, prefixes))
                .cloned()
                .collect();
            (!found.is_empty()).then_some(Self::Vulkan {
                manifests: found,
                user_backend,
                software,
            })
        };
        let reason = match screen_chip(chips) {
            None => Reason::NoScreenChip,
            Some(chip) => match family(&chip.driver) {
                None => Reason::UnsupportedChip,
                Some((drivers, prefixes)) => {
                    let same = chips
                        .iter()
                        .filter(|c| drivers.contains(&c.driver.as_str()));
                    if same.count() > 1 {
                        Reason::SeveralChips
                    } else if let Some(choice) = vulkan(prefixes, None) {
                        return choice;
                    } else {
                        Reason::NoVulkanDriver
                    }
                }
            },
        };
        // On the processor: Vulkan still, for the translucent glass and the animations.
        if let Some(choice) = vulkan(LAVAPIPE, Some(reason)) {
            return choice;
        }
        if user_backend {
            Self::Inherited
        } else {
            Self::Software(reason)
        }
    }

    /// Reads the machine: `ICED_BACKEND`, the chips in `/sys/class/drm`, the manifests in the
    /// Vulkan loader's folders.
    pub fn detect() -> Self {
        let backend = std::env::var("ICED_BACKEND").ok();
        Self::choose(
            backend.as_deref(),
            &chips(Path::new("/sys/class/drm")),
            &manifests(),
        )
    }

    /// The variables of this choice: a value to set, or `None` to unset it.
    pub fn variables(&self) -> Vec<(&'static str, Option<OsString>)> {
        let set = |name, value: OsString| (name, Some(value));
        match self {
            Self::Inherited => Vec::new(),
            Self::Software(_) => vec![set("ICED_BACKEND", "tiny-skia".into())],
            Self::Vulkan {
                manifests,
                user_backend,
                ..
            } => {
                let mut variables = Vec::new();
                if !user_backend {
                    // wgpu first, tiny-skia if it finds no adapter.
                    variables.push(set("ICED_BACKEND", "wgpu,tiny-skia".into()));
                }
                variables.extend([
                    // Vulkan only: wgpu's OpenGL backend would go through EGL vendor libraries,
                    // NVIDIA's first when its driver is installed. (Only Vulkan is compiled anyway.)
                    set("WGPU_BACKEND", "vulkan".into()),
                    set("WGPU_POWER_PREF", "low".into()),
                    // The loader sees Mesa's AMD driver and nothing else.
                    set("VK_DRIVER_FILES", join(manifests)),
                    // iced takes the first format the driver lists without sRGB. On Wayland,
                    // Mesa lists the 10-bit ones first, with 2 bits of alpha: the bar's glass
                    // at 0.78 would come out at 0.67. This Mesa option (driconf, read from the
                    // environment) lists 8-bit BGRA first.
                    set("vk_wsi_force_bgra8_unorm_first", "true".into()),
                ]);
                variables.extend(NEUTRALISED.map(|name| (name, None)));
                variables
            }
        }
    }

    /// The choice of the lock screen and the login screen: software for the rescue lock screen
    /// when `rescue` (lot D-25c), and tiny-skia rather than Vulkan on the processor. On
    /// lavapipe, wgpu's text left the login screen's time undrawn until its minute changed,
    /// and parts of the lock screen empty (lot D-24r): what asks a password must show it all,
    /// and these screens have no glass that needs Vulkan. `ICED_BACKEND` set by the user stays.
    pub fn for_login_screens(self, rescue: bool) -> Self {
        match self {
            _ if rescue => Self::Software(Reason::Rescue),
            Self::Vulkan {
                user_backend: false,
                software: Some(reason),
                ..
            } => Self::Software(reason),
            other => other,
        }
    }

    /// Sets the variables of this choice for the whole process, and remembers the previous
    /// values for the commands it will start (`for_child`).
    ///
    /// # Safety
    ///
    /// Changes the process environment (`std::env::set_var`, `remove_var`). It must be the
    /// first statement of `main`, called once, while the process has a single thread: no
    /// thread may have been started before, and `main` must not carry `#[tokio::main]` or any
    /// other attribute that starts a runtime or threads before its body runs.
    pub unsafe fn apply(&self) {
        let variables = self.variables();
        let previous = variables
            .iter()
            .map(|(name, _)| (*name, std::env::var_os(name)))
            .collect();
        for (name, value) in variables {
            match value {
                // SAFETY: the caller guarantees that the process has a single thread.
                Some(value) => unsafe { std::env::set_var(name, value) },
                // SAFETY: as above.
                None => unsafe { std::env::remove_var(name) },
            }
        }
        let _ = PREVIOUS.set(previous);
    }
}

/// Values of the variables before `apply`, given back to child processes.
static PREVIOUS: OnceLock<Vec<(&'static str, Option<OsString>)>> = OnceLock::new();

/// Gives `command` the environment the program was started with: a program launched from
/// the shell (an application, a game) must not inherit the shell's choice of renderer, and
/// gets back the variables `apply` unset (`DRI_PRIME`, `__NV_PRIME_RENDER_OFFLOAD`…).
pub fn for_child(command: &mut Command) -> &mut Command {
    restore(command, PREVIOUS.get().map_or(&[], Vec::as_slice))
}

fn restore<'c>(
    command: &'c mut Command,
    previous: &[(&'static str, Option<OsString>)],
) -> &'c mut Command {
    for (name, value) in previous {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
    command
}

/// The chip that drives the screen: the one the firmware showed its boot screen on, or the
/// only one. None when several claim it, or none.
fn screen_chip(chips: &[Chip]) -> Option<&Chip> {
    let shown: Vec<&Chip> = chips.iter().filter(|c| c.boot_vga).collect();
    match (shown.as_slice(), chips) {
        ([chip], _) => Some(chip),
        ([], [chip]) => Some(chip),
        _ => None,
    }
}

/// The family of the kernel driver `driver`: its drivers, and the prefixes of the manifests of
/// its Vulkan driver.
fn family(driver: &str) -> Option<(&'static [&'static str], &'static [&'static str])> {
    FAMILIES
        .iter()
        .find(|(drivers, _)| drivers.contains(&driver))
        .copied()
}

/// A manifest of one of the drivers named by `prefixes`, for this process's architecture.
fn is_manifest(path: &Path, prefixes: &[&str]) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| {
            let stem = name.strip_suffix(".json").unwrap_or("");
            prefixes
                .iter()
                .any(|p| stem == *p || stem.starts_with(&format!("{p}.")))
                && !OTHER_ARCHES.iter().any(|arch| name.contains(arch))
        })
}

fn join(paths: &[PathBuf]) -> OsString {
    let mut joined = OsString::new();
    for (i, path) in paths.iter().enumerate() {
        if i > 0 {
            joined.push(":");
        }
        joined.push(path);
    }
    joined
}

/// The chips under `drm` (`/sys/class/drm`): `card0`, `card1`… without their connectors.
/// Only attributes kept by the kernel are read, which never wakes a sleeping card (unlike
/// `lspci`, which reads the configuration space).
pub fn chips(drm: &Path) -> Vec<Chip> {
    let Ok(entries) = std::fs::read_dir(drm) else {
        return Vec::new();
    };
    let mut chips: Vec<Chip> = entries
        .flatten()
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            name.strip_prefix("card")
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        })
        .filter_map(|entry| chip(&entry.path().join("device")))
        .collect();
    chips.sort_by_key(|c| !c.boot_vga);
    chips
}

/// The chip of one card, from its `device` folder (`/sys/class/drm/card0/device`). Also read by
/// the compositor to choose the card it drives.
pub fn chip(device: &Path) -> Option<Chip> {
    let vendor = std::fs::read_to_string(device.join("vendor")).ok()?;
    let vendor = u16::from_str_radix(vendor.trim().trim_start_matches("0x"), 16).ok()?;
    let driver = std::fs::read_link(device.join("driver")).ok()?;
    let driver = driver.file_name()?.to_string_lossy().into_owned();
    let boot_vga = std::fs::read_to_string(device.join("boot_vga")).is_ok_and(|v| v.trim() == "1");
    Some(Chip {
        vendor,
        driver,
        boot_vga,
    })
}

/// The environment that runs a program on the machine's dedicated card (ADR 0062), from the
/// `chips`: a card bound to `nvidia` that does not drive the screen gives NVIDIA's PRIME render
/// offload, another card that does not drive the screen gives Mesa's `DRI_PRIME=1`, and a
/// machine with one card, or where no single card drives the screen, gives `None`.
pub fn dedicated_environment(chips: &[Chip]) -> Option<Vec<(&'static str, &'static str)>> {
    let screen = screen_chip(chips)?;
    let others = || {
        chips
            .iter()
            .filter(move |c| !std::ptr::eq(*c, screen) && !c.boot_vga)
    };
    if others().any(|c| c.driver == "nvidia") {
        return Some(vec![
            ("__NV_PRIME_RENDER_OFFLOAD", "1"),
            ("__VK_LAYER_NV_optimus", "NVIDIA_only"),
            ("__GLX_VENDOR_LIBRARY_NAME", "nvidia"),
        ]);
    }
    others().next().map(|_| vec![("DRI_PRIME", "1")])
}

/// `dedicated_environment` of the chips in `drm` (`/sys/class/drm`).
pub fn dedicated_from(drm: &Path) -> Option<Vec<(&'static str, &'static str)>> {
    dedicated_environment(&chips(drm))
}

/// The environment of this machine's dedicated card, read from `/sys/class/drm` (never
/// `lspci`, which would wake the card): `None` without one.
pub fn dedicated() -> Option<Vec<(&'static str, &'static str)>> {
    dedicated_from(Path::new("/sys/class/drm"))
}

/// The offload environment of this machine's dedicated card as owned pairs, in a stable order
/// (`dedicated`); empty without a dedicated card. What the Games application starts Steam's
/// client with (ADR 0062).
pub fn offload_env() -> Vec<(String, String)> {
    offload_env_from(Path::new("/sys/class/drm"))
}

/// `offload_env` for the chips under `drm`.
pub fn offload_env_from(drm: &Path) -> Vec<(String, String)> {
    dedicated_from(drm)
        .unwrap_or_default()
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect()
}

/// The card a game runs on, on a machine with a dedicated card (lot G-21, ADR 0068).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameCard {
    /// The chip that drives the screen.
    Integrated,
    /// The card that does not.
    Dedicated,
}

impl GameCard {
    /// Its word in the Games interface's files and on `sherlockos-gpu-run --game`'s line.
    pub fn key(self) -> &'static str {
        match self {
            Self::Integrated => "integrated",
            Self::Dedicated => "dedicated",
        }
    }
}

/// Where « Automatique » sends a game on this machine (ADR 0068). On a dedicated card bound to
/// `nvidia`, only Steam's games are seen presenting their frames from it (Detroit, on the
/// reference laptop, lot J-43): the games of Heroic's Flatpak never did (Petit Planet, GE-Proton
/// through umu: `Failed to query present modes: -13` from DXVK on the NVIDIA card, white
/// windows), so every other launcher's go to the chip that drives the screen until they are. A
/// dedicated card of another driver takes every game, as before.
pub fn automatic_game_card(chips: &[Chip], steam: bool) -> GameCard {
    let nvidia = dedicated_environment(chips)
        .is_some_and(|env| env.iter().any(|(k, _)| *k == "__NV_PRIME_RENDER_OFFLOAD"));
    match (nvidia, steam) {
        (true, false) => GameCard::Integrated,
        _ => GameCard::Dedicated,
    }
}

/// `automatic_game_card` for the chips under `drm`.
pub fn automatic_game_card_from(drm: &Path, steam: bool) -> GameCard {
    automatic_game_card(&chips(drm), steam)
}

/// The word of a chip's Vulkan device name that names it alone beside a card of another
/// vendor, for DXVK's and VKD3D-Proton's filters (substrings of `deviceName`): RADV's
/// « AMD Radeon Graphics (RADV RENOIR) », ANV's « Intel(R) UHD Graphics 620 (KBL GT2) »,
/// « NVIDIA GeForce RTX 3060 Laptop GPU ».
fn device_word(chip: &Chip) -> Option<&'static str> {
    match chip.driver.as_str() {
        "amdgpu" => Some("RADV"),
        "i915" | "xe" => Some("Intel"),
        "nvidia" => Some("NVIDIA"),
        _ => None,
    }
}

/// The variables that put a game on `card` and leave it alone visible to the game's Vulkan
/// (lot G-21, ADR 0068), from `chips` and their PCI device ids (`devices`, in the same order;
/// `None` where unknown). Empty on a machine without a dedicated card (`dedicated_environment`).
///
/// - Mesa's device selection layer: `MESA_VK_DEVICE_SELECT=<vendor>:<device>` makes the card
///   the default device, and on the integrated chip `MESA_VK_DEVICE_SELECT_FORCE_DEFAULT_DEVICE=1`
///   lists it alone (lot J-43).
/// - DXVK's and VKD3D-Proton's own filters, which hold where the layer is not installed (a
///   Flatpak's runtime, the Steam Linux Runtime): `DXVK_FILTER_DEVICE_NAME` and
///   `VKD3D_FILTER_DEVICE_NAME`, a word of the card's device name, only when the two cards are
///   of different vendors. With two devices, DXVK picks the dedicated one, and a Chromium
///   launcher (HoYoPlay, the Rockstar Games Launcher…) whose surface Wine refuses once tries
///   every adapter again, without end (1495 times for HoYoPlay on the reference laptop).
/// - On the dedicated card, its offload variables (`dedicated_environment`) first.
pub fn game_environment_of(
    chips: &[Chip],
    devices: &[Option<u16>],
    card: GameCard,
) -> Vec<(String, String)> {
    let Some(offload) = dedicated_environment(chips) else {
        return Vec::new();
    };
    let Some(screen) = screen_chip(chips) else {
        return Vec::new();
    };
    let index = |wanted: &Chip| chips.iter().position(|c| std::ptr::eq(c, wanted));
    let other = chips
        .iter()
        .find(|c| !std::ptr::eq(*c, screen) && !c.boot_vga);
    let (chosen, beside) = match card {
        GameCard::Integrated => (Some(screen), other),
        GameCard::Dedicated => (other, Some(screen)),
    };
    let pair = |k: &str, v: &str| (k.to_owned(), v.to_owned());
    let mut env: Vec<(String, String)> = match card {
        GameCard::Integrated => vec![pair("MESA_VK_DEVICE_SELECT_FORCE_DEFAULT_DEVICE", "1")],
        GameCard::Dedicated => offload.iter().map(|(k, v)| pair(k, v)).collect(),
    };
    let Some(chosen) = chosen else {
        return env;
    };
    if let Some(Some(device)) = index(chosen).and_then(|i| devices.get(i)) {
        env.push((
            "MESA_VK_DEVICE_SELECT".to_owned(),
            format!("{:04x}:{device:04x}", chosen.vendor),
        ));
    }
    let alone = beside.is_none_or(|b| b.vendor != chosen.vendor);
    if let (true, Some(word)) = (alone, device_word(chosen)) {
        env.push(pair("DXVK_FILTER_DEVICE_NAME", word));
        env.push(pair("VKD3D_FILTER_DEVICE_NAME", word));
    }
    env
}

/// The PCI device id of a card, from its `device` folder (`/sys/class/drm/card0/device/device`).
pub fn pci_device(device: &Path) -> Option<u16> {
    let id = std::fs::read_to_string(device.join("device")).ok()?;
    u16::from_str_radix(id.trim().trim_start_matches("0x"), 16).ok()
}

/// `game_environment_of` for the cards under `drm` (`/sys/class/drm`), read without waking
/// any.
pub fn game_environment(drm: &Path, card: GameCard) -> Vec<(String, String)> {
    let Ok(entries) = std::fs::read_dir(drm) else {
        return Vec::new();
    };
    let mut found: Vec<(Chip, Option<u16>)> = entries
        .flatten()
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            name.strip_prefix("card")
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        })
        .filter_map(|entry| {
            let device = entry.path().join("device");
            Some((chip(&device)?, pci_device(&device)))
        })
        .collect();
    found.sort_by_key(|(c, _)| !c.boot_vga);
    let (chips, devices): (Vec<Chip>, Vec<Option<u16>>) = found.into_iter().unzip();
    game_environment_of(&chips, &devices, card)
}

/// The Vulkan driver manifests in the loader's folders (`$XDG_DATA_DIRS`, `/etc`).
fn manifests() -> Vec<PathBuf> {
    let data = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|dirs| !dirs.is_empty())
        .unwrap_or_else(|| String::from("/usr/local/share:/usr/share"));
    let folders = data
        .split(':')
        .map(PathBuf::from)
        .chain([PathBuf::from("/etc")])
        .map(|dir| dir.join("vulkan/icd.d"));
    let mut found = Vec::new();
    for folder in folders {
        if let Ok(entries) = std::fs::read_dir(&folder) {
            let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
            files.sort();
            found.extend(files);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chip(vendor: u16, driver: &str, boot_vga: bool) -> Chip {
        Chip {
            vendor,
            driver: String::from(driver),
            boot_vga,
        }
    }

    /// Manifests named without the architecture, as NVIDIA's is, and with it, as Mesa's are on
    /// Arch (with lib32's).
    fn manifests() -> Vec<PathBuf> {
        [
            "/usr/share/vulkan/icd.d/intel_hasvk_icd.json",
            "/usr/share/vulkan/icd.d/intel_icd.json",
            "/usr/share/vulkan/icd.d/lvp_icd.json",
            "/usr/share/vulkan/icd.d/nouveau_icd.json",
            "/usr/share/vulkan/icd.d/nvidia_icd.json",
            "/usr/share/vulkan/icd.d/radeon_icd.json",
            "/usr/share/vulkan/icd.d/radeon_icd.i686.json",
            "/usr/share/vulkan/icd.d/radeon_icd.x86_64.json",
        ]
        .map(PathBuf::from)
        .to_vec()
    }

    fn get(variables: &[(&'static str, Option<OsString>)], name: &str) -> Option<Option<OsString>> {
        variables
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| v.clone())
    }

    fn set(value: &str) -> Option<Option<OsString>> {
        Some(Some(OsString::from(value)))
    }

    #[test]
    fn the_reference_laptop_renders_on_the_amd_chip_only() {
        let chips = [chip(0x10de, "nvidia", false), chip(AMD, AMDGPU, true)];
        let choice = Choice::choose(None, &chips, &manifests());
        let Choice::Vulkan { manifests, .. } = &choice else {
            panic!("expected Vulkan, got {choice:?}");
        };
        // Neither NVIDIA's driver nor nouveau's (NVK) nor the software one nor the 32-bit
        // one: only RADV for this process, on the chip, not the processor.
        assert!(matches!(choice, Choice::Vulkan { software: None, .. }));
        assert_eq!(
            manifests,
            &[
                PathBuf::from("/usr/share/vulkan/icd.d/radeon_icd.json"),
                PathBuf::from("/usr/share/vulkan/icd.d/radeon_icd.x86_64.json"),
            ]
        );
        let variables = choice.variables();
        assert_eq!(get(&variables, "WGPU_BACKEND"), set("vulkan"));
        assert_eq!(get(&variables, "ICED_BACKEND"), set("wgpu,tiny-skia"));
        assert_eq!(
            get(&variables, "vk_wsi_force_bgra8_unorm_first"),
            set("true")
        );
        assert_eq!(
            get(&variables, "VK_DRIVER_FILES"),
            set(concat!(
                "/usr/share/vulkan/icd.d/radeon_icd.json:",
                "/usr/share/vulkan/icd.d/radeon_icd.x86_64.json"
            ))
        );
        // What would bring another GPU back in is unset.
        for name in NEUTRALISED {
            assert_eq!(get(&variables, name), Some(None), "{name}");
        }
    }

    #[test]
    fn an_intel_chip_renders_with_anv_and_a_radeon_card_beside_it_sleeps() {
        // An Intel laptop with a Radeon card: the Intel chip drives the screen.
        let intel_and_radeon = [chip(0x8086, "i915", true), chip(AMD, AMDGPU, false)];
        let choice = Choice::choose(None, &intel_and_radeon, &manifests());
        assert_eq!(
            get(&choice.variables(), "VK_DRIVER_FILES"),
            set(concat!(
                "/usr/share/vulkan/icd.d/intel_hasvk_icd.json:",
                "/usr/share/vulkan/icd.d/intel_icd.json"
            ))
        );
        assert!(matches!(choice, Choice::Vulkan { software: None, .. }));
        // The newer kernel driver of Intel, `xe`, the same. NVIDIA's own driver, when its chip
        // drives the screen (a desktop): its Vulkan driver only.
        let xe = Choice::choose(None, &[chip(0x8086, "xe", true)], &manifests());
        assert!(matches!(xe, Choice::Vulkan { software: None, .. }));
        let nvidia = Choice::choose(None, &[chip(0x10de, "nvidia", true)], &manifests());
        assert_eq!(
            get(&nvidia.variables(), "VK_DRIVER_FILES"),
            set("/usr/share/vulkan/icd.d/nvidia_icd.json")
        );
        // A hybrid laptop: Intel on the screen, NVIDIA asleep and never asked.
        let hybrid = [chip(0x8086, "i915", true), chip(0x10de, "nvidia", false)];
        let choice = Choice::choose(None, &hybrid, &manifests());
        let files = get(&choice.variables(), "VK_DRIVER_FILES")
            .flatten()
            .unwrap();
        assert!(!files.to_string_lossy().contains("nvidia"));
    }

    #[test]
    fn without_a_usable_chip_rendering_goes_to_lavapipe_then_tiny_skia() {
        for (chips, reason) in [
            (vec![], Reason::NoScreenChip),
            (vec![chip(0x10de, "nouveau", true)], Reason::UnsupportedChip),
            (
                vec![chip(0x1af4, "virtio-pci", true)],
                Reason::UnsupportedChip,
            ),
            // An AMD APU with a Radeon card: RADV would open both.
            (
                vec![chip(AMD, AMDGPU, true), chip(AMD, AMDGPU, false)],
                Reason::SeveralChips,
            ),
        ] {
            let choice = Choice::choose(None, &chips, &manifests());
            assert_eq!(
                choice,
                Choice::Vulkan {
                    manifests: vec![PathBuf::from("/usr/share/vulkan/icd.d/lvp_icd.json")],
                    user_backend: false,
                    software: Some(reason),
                },
                "{chips:?}"
            );
            assert_eq!(
                get(&choice.variables(), "ICED_BACKEND"),
                set("wgpu,tiny-skia")
            );
            // Without lavapipe either: tiny-skia.
            let none: Vec<PathBuf> = Vec::new();
            let choice = Choice::choose(None, &chips, &none);
            assert_eq!(choice, Choice::Software(reason));
            assert_eq!(
                choice.variables(),
                vec![("ICED_BACKEND", Some(OsString::from("tiny-skia")))]
            );
        }
    }

    #[test]
    fn without_the_chips_vulkan_driver_rendering_goes_to_lavapipe() {
        let chips = [chip(AMD, AMDGPU, true)];
        let others: Vec<PathBuf> = manifests()
            .into_iter()
            .filter(|p| !is_manifest(p, &["radeon_icd"]))
            .collect();
        assert!(matches!(
            Choice::choose(None, &chips, &others),
            Choice::Vulkan {
                software: Some(Reason::NoVulkanDriver),
                ..
            }
        ));
    }

    #[test]
    fn a_renderer_set_by_the_user_wins() {
        let chips = [chip(AMD, AMDGPU, true)];
        let choice = Choice::choose(Some("tiny-skia"), &chips, &manifests());
        assert_eq!(choice, Choice::Inherited);
        assert!(choice.variables().is_empty());
    }

    #[test]
    fn an_empty_iced_backend_is_no_choice() {
        // iced drops empty candidates and falls back to wgpu first: so does the choice, which
        // then restricts it to the AMD chip.
        let chips = [chip(0x10de, "nvidia", false), chip(AMD, AMDGPU, true)];
        for empty in ["", ",", ",,"] {
            let choice = Choice::choose(Some(empty), &chips, &manifests());
            assert!(
                matches!(
                    choice,
                    Choice::Vulkan {
                        user_backend: false,
                        ..
                    }
                ),
                "{empty:?}: {choice:?}"
            );
            assert_eq!(
                get(&choice.variables(), "ICED_BACKEND"),
                set("wgpu,tiny-skia")
            );
        }
    }

    #[test]
    fn wgpu_asked_by_the_user_stays_on_the_chip_of_the_screen() {
        let chips = [chip(0x10de, "nvidia", false), chip(AMD, AMDGPU, true)];
        let choice = Choice::choose(Some("wgpu"), &chips, &manifests());
        let variables = choice.variables();
        // The user's ICED_BACKEND is kept, the Vulkan restriction still applies.
        assert_eq!(get(&variables, "ICED_BACKEND"), None);
        assert!(get(&variables, "VK_DRIVER_FILES").is_some());
        // Where nothing can be narrowed down, the user's choice stands as it is.
        let none: Vec<PathBuf> = Vec::new();
        assert_eq!(
            Choice::choose(Some("wgpu"), &[chip(0x10de, "nouveau", true)], &none),
            Choice::Inherited
        );
    }

    #[test]
    fn children_get_the_environment_back() {
        let mut command = Command::new("true");
        let previous = [
            ("ICED_BACKEND", None),
            ("VK_DRIVER_FILES", Some(OsString::from("/elsewhere.json"))),
        ];
        restore(&mut command, &previous);
        let envs: Vec<_> = command.get_envs().collect();
        assert!(envs.contains(&(std::ffi::OsStr::new("ICED_BACKEND"), None)));
        assert!(envs.contains(&(
            std::ffi::OsStr::new("VK_DRIVER_FILES"),
            Some(std::ffi::OsStr::new("/elsewhere.json"))
        )));
    }

    #[test]
    fn chips_are_read_from_sysfs_without_connectors() -> std::io::Result<()> {
        let root = std::env::temp_dir().join(format!("sherlock-ui-gpu-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (card, vendor, driver, boot) in [
            ("card0", "0x1002", "amdgpu", "1"),
            ("card1", "0x10de", "nvidia", "0"),
        ] {
            let device = root.join(card).join("device");
            std::fs::create_dir_all(&device)?;
            std::fs::write(device.join("vendor"), format!("{vendor}\n"))?;
            std::fs::write(device.join("boot_vga"), format!("{boot}\n"))?;
            let bound = root.join("drivers").join(driver);
            std::fs::create_dir_all(&bound)?;
            std::os::unix::fs::symlink(&bound, device.join("driver"))?;
        }
        // A connector has no `device/vendor` of its own here, and must be skipped by name.
        std::fs::create_dir_all(root.join("card0-eDP-1"))?;
        let found = chips(&root);
        std::fs::remove_dir_all(&root)?;
        assert_eq!(
            found,
            vec![chip(AMD, AMDGPU, true), chip(0x10de, "nvidia", false)]
        );
        Ok(())
    }

    fn fake_drm(name: &str, cards: &[(&str, &str, &str, &str)]) -> std::io::Result<PathBuf> {
        let root =
            std::env::temp_dir().join(format!("sherlock-ui-gpu-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (card, vendor, driver, boot) in cards {
            let device = root.join(card).join("device");
            std::fs::create_dir_all(&device)?;
            std::fs::write(device.join("vendor"), format!("{vendor}\n"))?;
            std::fs::write(device.join("boot_vga"), format!("{boot}\n"))?;
            let bound = root.join("drivers").join(driver);
            std::fs::create_dir_all(&bound)?;
            std::os::unix::fs::symlink(&bound, device.join("driver"))?;
        }
        Ok(root)
    }

    #[test]
    fn an_nvidia_card_beside_the_screen_chip_is_offloaded_to() -> std::io::Result<()> {
        let root = fake_drm(
            "nvidia",
            &[
                ("card0", "0x1002", "amdgpu", "1"),
                ("card1", "0x10de", "nvidia", "0"),
            ],
        )?;
        let found = dedicated_from(&root);
        std::fs::remove_dir_all(&root)?;
        assert_eq!(
            found,
            Some(vec![
                ("__NV_PRIME_RENDER_OFFLOAD", "1"),
                ("__VK_LAYER_NV_optimus", "NVIDIA_only"),
                ("__GLX_VENDOR_LIBRARY_NAME", "nvidia"),
            ])
        );
        Ok(())
    }

    /// Lot G-21: the laptop of the white Petit Planet (AMD Renoir, RTX 3060 Mobile). Each card
    /// a game is given leaves it alone visible to DXVK, VKD3D-Proton and Mesa's layer; the
    /// device ids come from sysfs.
    #[test]
    fn a_game_sees_one_card_on_a_hybrid_machine() -> std::io::Result<()> {
        let root = fake_drm(
            "game",
            &[
                ("card0", "0x10de", "nvidia", "0"),
                ("card1", "0x1002", "amdgpu", "1"),
            ],
        )?;
        std::fs::write(root.join("card0/device/device"), "0x2560\n")?;
        std::fs::write(root.join("card1/device/device"), "0x1636\n")?;
        let integrated = game_environment(&root, GameCard::Integrated);
        let dedicated = game_environment(&root, GameCard::Dedicated);
        let automatic = (
            automatic_game_card_from(&root, false),
            automatic_game_card_from(&root, true),
        );
        std::fs::remove_dir_all(&root)?;
        let pairs = |list: &[(&str, &str)]| -> Vec<(String, String)> {
            list.iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect()
        };
        assert_eq!(
            integrated,
            pairs(&[
                ("MESA_VK_DEVICE_SELECT_FORCE_DEFAULT_DEVICE", "1"),
                ("MESA_VK_DEVICE_SELECT", "1002:1636"),
                ("DXVK_FILTER_DEVICE_NAME", "RADV"),
                ("VKD3D_FILTER_DEVICE_NAME", "RADV"),
            ])
        );
        assert_eq!(
            dedicated,
            pairs(&[
                ("__NV_PRIME_RENDER_OFFLOAD", "1"),
                ("__VK_LAYER_NV_optimus", "NVIDIA_only"),
                ("__GLX_VENDOR_LIBRARY_NAME", "nvidia"),
                ("MESA_VK_DEVICE_SELECT", "10de:2560"),
                ("DXVK_FILTER_DEVICE_NAME", "NVIDIA"),
                ("VKD3D_FILTER_DEVICE_NAME", "NVIDIA"),
            ])
        );
        // « Automatique »: Steam's games on the NVIDIA card, the others on the AMD chip.
        assert_eq!(automatic, (GameCard::Integrated, GameCard::Dedicated));
        Ok(())
    }

    /// Two chips of one vendor share their driver's name: no name filter, Mesa's layer alone;
    /// a device id unknown is left out; another dedicated card than NVIDIA's takes every game;
    /// one card gives nothing.
    #[test]
    fn the_name_filter_needs_two_vendors() {
        let apu = [chip(AMD, AMDGPU, true), chip(AMD, AMDGPU, false)];
        assert_eq!(
            game_environment_of(&apu, &[Some(0x1636), None], GameCard::Dedicated),
            vec![("DRI_PRIME".to_owned(), "1".to_owned())]
        );
        assert_eq!(
            game_environment_of(&apu, &[Some(0x1636), None], GameCard::Integrated),
            vec![
                (
                    "MESA_VK_DEVICE_SELECT_FORCE_DEFAULT_DEVICE".to_owned(),
                    "1".to_owned()
                ),
                ("MESA_VK_DEVICE_SELECT".to_owned(), "1002:1636".to_owned()),
            ]
        );
        assert_eq!(automatic_game_card(&apu, false), GameCard::Dedicated);
        let intel = [chip(0x8086, "i915", true), chip(0x10de, "nvidia", false)];
        let env = game_environment_of(&intel, &[None, None], GameCard::Integrated);
        assert!(env.contains(&("DXVK_FILTER_DEVICE_NAME".to_owned(), "Intel".to_owned())));
        assert!(!env.iter().any(|(k, _)| k == "MESA_VK_DEVICE_SELECT"));
        let one = [chip(0x10de, "nvidia", true)];
        assert!(game_environment_of(&one, &[Some(0x2489)], GameCard::Integrated).is_empty());
        assert!(game_environment(Path::new("/nonexistent/drm"), GameCard::Dedicated).is_empty());
    }

    #[test]
    fn another_card_beside_the_screen_chip_gets_dri_prime() -> std::io::Result<()> {
        let root = fake_drm(
            "dri",
            &[
                ("card0", "0x8086", "i915", "1"),
                ("card1", "0x1002", "amdgpu", "0"),
            ],
        )?;
        let found = dedicated_from(&root);
        std::fs::remove_dir_all(&root)?;
        assert_eq!(found, Some(vec![("DRI_PRIME", "1")]));
        // Nouveau is no different from the others.
        let nouveau = [chip(AMD, AMDGPU, true), chip(0x10de, "nouveau", false)];
        assert_eq!(
            dedicated_environment(&nouveau),
            Some(vec![("DRI_PRIME", "1")])
        );
        Ok(())
    }

    #[test]
    fn one_card_or_an_unclear_screen_chip_has_no_dedicated_card() -> std::io::Result<()> {
        let root = fake_drm("single", &[("card0", "0x10de", "nvidia", "1")])?;
        let found = dedicated_from(&root);
        std::fs::remove_dir_all(&root)?;
        assert_eq!(found, None);
        assert_eq!(dedicated_from(Path::new("/nonexistent/drm")), None);
        assert!(offload_env_from(Path::new("/nonexistent/drm")).is_empty());
        // Two cards, none that drives the screen: nothing is guessed.
        let unclear = [chip(AMD, AMDGPU, false), chip(0x10de, "nvidia", false)];
        assert_eq!(dedicated_environment(&unclear), None);
        Ok(())
    }

    /// The lock screen and the login screen (lot D-24r): tiny-skia rather than lavapipe, the
    /// GPU kept when there is one, the rescue in software, the user's `ICED_BACKEND` kept.
    #[test]
    fn the_login_screens_render_in_software_rather_than_on_lavapipe() {
        let cpu = Choice::choose(None, &[], &manifests());
        assert_eq!(
            cpu.clone().for_login_screens(false),
            Choice::Software(Reason::NoScreenChip)
        );
        let gpu = Choice::choose(None, &[chip(AMD, AMDGPU, true)], &manifests());
        assert!(matches!(gpu, Choice::Vulkan { software: None, .. }));
        assert_eq!(gpu.clone().for_login_screens(false), gpu);
        assert_eq!(
            gpu.for_login_screens(true),
            Choice::Software(Reason::Rescue)
        );
        let user = Choice::choose(Some("wgpu"), &[], &manifests());
        assert_eq!(user.clone().for_login_screens(false), user);
    }
}
