//! The graphics card of the games (ADR 0062, lot J-43). The variables that send a game to the
//! dedicated card, read from `/sys/class/drm` as ADR 0018 does (reading it never wakes a card):
//! NVIDIA's PRIME render offload when the card that does not drive the screen is bound to
//! `nvidia`, Mesa's `DRI_PRIME` for another one, nothing on a machine with one card. They go to
//! each game in its launch options, never to Steam's client (issue #874), with the card chosen
//! for the game or in « Menu ». After a launch, the card the game uses is read back from its
//! processes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use games::source::Id;
use sherlock_ui::gpu::{Chip, GameCard};

/// The variable that closes the card's words in a game's launch options.
pub use games::source::steam::CARD_MARK;

/// The memory a game must use on a card for that card to be the one it renders on: the other
/// one may hold a few buffers (the frames shown, the devices listed).
const RENDERING: u64 = 64 << 20;
/// Choices read at most.
const MAX_CHOICES: usize = 1000;

/// The variables of the dedicated card for the cards under `drm` (lot G-21): its offload, and
/// it alone visible to the game's Vulkan (`sherlock_ui::gpu::game_environment`).
pub fn variables(drm: &Path) -> Vec<(String, String)> {
    sherlock_ui::gpu::game_environment(drm, GameCard::Dedicated)
}

/// The variables that keep a game on the chip that drives the screen when there is a dedicated
/// card: Mesa's device selection layer lists that chip alone to Vulkan, whatever the vendor of
/// the other (DXVK and VKD3D would pick the dedicated card first), and DXVK's and VKD3D's own
/// filters name it where the layer is missing (lot G-21). OpenGL stays on it unless told
/// otherwise.
pub fn integrated_variables(drm: &Path) -> Vec<(String, String)> {
    sherlock_ui::gpu::game_environment(drm, GameCard::Integrated)
}

/// The vendors of the card that drives the screen and of the dedicated one, if any.
pub fn vendors(drm: &Path) -> (Option<&'static str>, Option<&'static str>) {
    let chips = sherlock_ui::gpu::chips(drm);
    let name = |chip: &Chip| match chip.vendor {
        0x10de => Some("NVIDIA"),
        0x1002 => Some("AMD"),
        0x8086 => Some("Intel"),
        _ => None,
    };
    let integrated = chips.iter().find(|c| c.boot_vga).and_then(name);
    let dedicated = (chips.len() > 1)
        .then(|| chips.iter().find(|c| !c.boot_vga))
        .flatten()
        .and_then(name);
    (integrated, dedicated)
}

/// The card games run on by default, chosen in « Menu » (lot J-36), or for one game in its
/// « Options » (lot J-43). Kept between two starts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Card {
    /// The dedicated card, as today.
    #[default]
    Automatic,
    Dedicated,
    Integrated,
}

impl Card {
    pub const ALL: [Self; 3] = [Self::Automatic, Self::Dedicated, Self::Integrated];

    /// Its word in the saved state.
    pub fn key(self) -> &'static str {
        match self {
            Self::Automatic => "auto",
            Self::Dedicated => "dedicated",
            Self::Integrated => "integrated",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.key() == key)
    }

    /// The card this choice means, `default` being the one of « Menu »: « Automatique » follows
    /// it, and is `automatic` there (the dedicated card, or the integrated chip for a game that
    /// is not Steam's beside an NVIDIA card, ADR 0068).
    pub fn resolve(self, default: Self, automatic: Self) -> Self {
        match (self, default) {
            (Self::Automatic, Self::Automatic) => automatic,
            (Self::Automatic, other) => other,
            (chosen, _) => chosen,
        }
    }
}

/// The cards of the games: the variables of each card on this machine, the card chosen per
/// game (`$XDG_CONFIG_HOME/sherlockos/games-cards`, `<id> <card>` a line, « Automatique » not
/// written), and the card each game was seen on since the interface started.
#[derive(Debug, Clone, Default)]
pub struct Cards {
    pub dedicated: Vec<(String, String)>,
    pub integrated: Vec<(String, String)>,
    pub chosen: HashMap<Id, Card>,
    pub file: Option<PathBuf>,
    /// Read back after a launch, forgotten when the game's choice changes.
    pub seen: HashMap<Id, Card>,
    /// « Automatique » sends only Steam's games to the dedicated card, the others' to the
    /// integrated chip: a dedicated card bound to `nvidia` (lot G-21, ADR 0068).
    pub steam_only: bool,
}

impl Cards {
    /// The variables of this machine's cards, read from `drm`, and the choices kept in `file`.
    pub fn read(drm: &Path, file: PathBuf) -> Self {
        let chosen = std::fs::read_to_string(&file)
            .unwrap_or_default()
            .lines()
            .filter_map(|line| {
                let (id, card) = line.trim().split_once(' ')?;
                Some((Id::parse(id)?, Card::from_key(card.trim())?))
            })
            .take(MAX_CHOICES)
            .collect();
        Self {
            dedicated: variables(drm),
            integrated: integrated_variables(drm),
            chosen,
            file: Some(file),
            seen: HashMap::new(),
            steam_only: sherlock_ui::gpu::automatic_game_card_from(drm, false)
                == GameCard::Integrated,
        }
    }

    /// Whether the card can be chosen: a dedicated card with its driver.
    pub fn choice(&self) -> bool {
        !self.dedicated.is_empty()
    }

    /// The choice made for `id`, « Automatique » when none.
    pub fn of(&self, id: &Id) -> Card {
        self.chosen.get(id).copied().unwrap_or_default()
    }

    /// Chooses `card` for `id`, kept in the file; what was seen of it is forgotten.
    pub fn choose(&mut self, id: &Id, card: Card) {
        if card == Card::Automatic {
            self.chosen.remove(id);
        } else {
            self.chosen.insert(id.clone(), card);
        }
        self.seen.remove(id);
        let Some(file) = &self.file else {
            return;
        };
        let mut lines: Vec<String> = self
            .chosen
            .iter()
            .map(|(id, card)| format!("{id} {}\n", card.key()))
            .collect();
        lines.sort();
        let written = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| {
                let tmp = file.with_extension("tmp");
                std::fs::write(&tmp, lines.concat())?;
                std::fs::rename(&tmp, file)
            });
        if let Err(error) = written {
            tracing::warn!(%error, "the cards chosen are not written");
        }
    }

    /// What « Automatique » of « Menu » means for `id` (`steam_only`).
    pub fn automatic(&self, id: &Id) -> Card {
        if self.steam_only && id.source() != games::source::steam::KEY {
            Card::Integrated
        } else {
            Card::Dedicated
        }
    }

    /// The card `id` starts on, `default` being the choice of « Menu ».
    pub fn planned(&self, id: &Id, default: Card) -> Card {
        self.of(id).resolve(default, self.automatic(id))
    }

    /// The variables `id` gets in its launch options, `CARD_MARK` last: none without a choice
    /// to make.
    pub fn given(&self, id: &Id, default: Card) -> Vec<(String, String)> {
        if !self.choice() {
            return Vec::new();
        }
        let card = self.planned(id, default);
        let mut variables = match card {
            Card::Integrated => self.integrated.clone(),
            _ => self.dedicated.clone(),
        };
        variables.push((CARD_MARK.to_owned(), card.key().to_owned()));
        variables
    }
}

/// The variables of a game: `mangohud`'s first, then the `card`'s with `CARD_MARK` last, which
/// closes our words in Steam's launch options (`source::steam::with_card`). MangoHud's without a
/// card to choose get `CARD_MARK=none`. A value a shell would split or read (a home with a
/// space in its path) cannot go into launch options: MangoHud is left out then (lot Q-321).
pub fn with_mangohud(
    mangohud: Vec<(String, String)>,
    card: Vec<(String, String)>,
) -> Vec<(String, String)> {
    let plain = |value: &str| {
        value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/._-+,:@%".contains(&b))
    };
    if mangohud.is_empty() || !mangohud.iter().all(|(_, value)| plain(value)) {
        if !mangohud.is_empty() {
            tracing::warn!("MangoHud's file has a path launch options cannot hold: not given");
        }
        return card;
    }
    let mut variables = mangohud;
    if card.is_empty() {
        variables.push((CARD_MARK.to_owned(), "none".to_owned()));
    } else {
        variables.extend(card);
    }
    variables
}

/// The desktop entries of Steam's client: Valve's package's, then Flathub's.
pub const STEAM_ENTRIES: [&str; 2] = ["steam.desktop", "com.valvesoftware.Steam.desktop"];

/// What starts Steam's client on the dedicated card, the way the desktop's launcher and dock
/// start it from its entry (`PrefersNonDefaultGPU=true` in Valve's, `dock::launch::runner_for`):
/// `sherlockos-gpu-run` and the variables it gives. `None` on a machine with one card, or when
/// Steam's entry does not prefer the dedicated card. An entry missing counts as Valve's (lot
/// Q-321).
pub fn steam_runner(home: &Path) -> Option<games::client::Runner> {
    let dirs = mime_apps::Dirs::from_env(home);
    let entry = steam_entry(dirs.data());
    let program = dock::launch::dedicated_runner()?;
    runner_from(entry.as_ref(), program, sherlock_ui::gpu::offload_env())
}

/// The first of `STEAM_ENTRIES` in the `applications` folder of `data`, the user's first.
pub fn steam_entry<'a>(
    data: impl Iterator<Item = &'a PathBuf>,
) -> Option<mime_apps::entry::DesktopEntry> {
    let folders: Vec<PathBuf> = data.map(|d| d.join("applications")).collect();
    STEAM_ENTRIES.iter().find_map(|id| {
        folders.iter().find_map(|folder| {
            let path = folder.join(id);
            let text = mime_apps::entry::read_entry(&path)?;
            mime_apps::entry::parse(id, &path, &text, &[])
        })
    })
}

/// `steam_runner` for `entry` (`None`: not found), the runner `program` and its variables.
pub fn runner_from(
    entry: Option<&mime_apps::entry::DesktopEntry>,
    program: PathBuf,
    env: Vec<(String, String)>,
) -> Option<games::client::Runner> {
    if let Some(entry) = entry {
        dock::launch::runner_for(
            entry.prefers_dedicated_gpu,
            dock::launch::What::App,
            Some(&program),
        )?;
    }
    Some(games::client::Runner { program, env })
}

/// A card under `/sys/class/drm`, with its PCI address and whether it sleeps.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Device {
    address: String,
    chip: Chip,
    asleep: bool,
}

fn devices(drm: &Path) -> Vec<Device> {
    let Ok(entries) = std::fs::read_dir(drm) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            name.strip_prefix("card")
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        })
        .filter_map(|e| {
            let device = e.path().join("device");
            let chip = sherlock_ui::gpu::chip(&device)?;
            let address = std::fs::canonicalize(&device)
                .ok()?
                .file_name()?
                .to_string_lossy()
                .into_owned();
            let asleep = std::fs::read_to_string(device.join("power/runtime_status"))
                .is_ok_and(|s| s.trim() == "suspended");
            Some(Device {
                address,
                chip,
                asleep,
            })
        })
        .collect()
}

/// A size of `fdinfo`: `12 KiB`, `2 MiB`, `0`.
fn bytes(value: &str) -> u64 {
    let mut words = value.split_whitespace();
    let number: u64 = words.next().and_then(|n| n.parse().ok()).unwrap_or(0);
    let unit = match words.next() {
        Some("KiB") => 1 << 10,
        Some("MiB") => 1 << 20,
        Some("GiB") => 1 << 30,
        _ => 1,
    };
    number.saturating_mul(unit)
}

/// The memory the `pids` hold on each DRM card, by its PCI address, from the `fdinfo` of their
/// files open under `/dev/dri` (`drm-pdev`, `drm-total-vram` and `drm-total-gtt`, or the older
/// `drm-memory-*`). A file shared by two processes counts once.
fn drm_memory(proc: &Path, pids: &[u32]) -> HashMap<String, u64> {
    let mut clients: HashMap<(String, String), u64> = HashMap::new();
    for pid in pids {
        let dir = proc.join(pid.to_string());
        let Ok(fds) = std::fs::read_dir(dir.join("fd")) else {
            continue;
        };
        for fd in fds.flatten() {
            let is_drm =
                std::fs::read_link(fd.path()).is_ok_and(|target| target.starts_with("/dev/dri"));
            if !is_drm {
                continue;
            }
            let Ok(info) = std::fs::read_to_string(dir.join("fdinfo").join(fd.file_name())) else {
                continue;
            };
            let field = |name: &str| {
                info.lines()
                    .find_map(|l| l.strip_prefix(name)?.strip_prefix(':'))
                    .map(str::trim)
            };
            let Some(address) = field("drm-pdev") else {
                continue;
            };
            let total = ["vram", "gtt"]
                .iter()
                .map(|kind| {
                    field(&format!("drm-total-{kind}"))
                        .or_else(|| field(&format!("drm-memory-{kind}")))
                        .map_or(0, bytes)
                })
                .sum();
            let client = field("drm-client-id").unwrap_or_default().to_owned();
            clients.insert((address.to_owned(), client), total);
        }
    }
    let mut memory = HashMap::new();
    for ((address, _), total) in clients {
        *memory.entry(address).or_insert(0) += total;
    }
    memory
}

/// The memory the `pids` hold on NVIDIA's card, from `nvidia-smi --query-compute-apps`
/// (`<pid>, <MiB>` a line), which lists the programs that draw too.
fn nvidia_memory(listed: &str, pids: &[u32]) -> u64 {
    listed
        .lines()
        .filter_map(|line| {
            let (pid, used) = line.split_once(',')?;
            let pid: u32 = pid.trim().parse().ok()?;
            let used: u64 = used.trim().parse().ok()?;
            pids.contains(&pid).then_some(used << 20)
        })
        .sum()
}

/// `nvidia-smi`'s list of the programs on NVIDIA's card, if it answers.
pub fn nvidia_smi() -> Option<String> {
    let output = std::process::Command::new("nvidia-smi")
        .args([
            "--query-compute-apps=pid,used_memory",
            "--format=csv,noheader,nounits",
        ])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The card the game of `pids` renders on: the one where its processes hold the most memory,
/// `RENDERING` at least. NVIDIA's card is asked through `nvidia` only when it is awake: asleep,
/// nothing runs on it, and asking would wake it.
pub fn used(
    proc: &Path,
    drm: &Path,
    pids: &[u32],
    nvidia: impl FnOnce() -> Option<String>,
) -> Option<Card> {
    let devices = devices(drm);
    if devices.len() < 2 || pids.is_empty() {
        return None;
    }
    let drm_memory = drm_memory(proc, pids);
    let mut nvidia = Some(nvidia);
    let mut best: Option<(u64, bool)> = None;
    for device in &devices {
        let memory = if device.chip.driver == "nvidia" {
            match (device.asleep, nvidia.take()) {
                (false, Some(ask)) => ask().map_or(0, |listed| nvidia_memory(&listed, pids)),
                _ => 0,
            }
        } else {
            drm_memory.get(&device.address).copied().unwrap_or(0)
        };
        if memory >= RENDERING && best.is_none_or(|(most, _)| memory > most) {
            best = Some((memory, device.chip.boot_vga));
        }
    }
    best.map(|(_, screen)| {
        if screen {
            Card::Integrated
        } else {
            Card::Dedicated
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// The laptop of issue #874, made up: an AMD chip that drives the screen, an NVIDIA card.
    fn machine(dir: &Path, nvidia_asleep: bool) -> PathBuf {
        let drm = dir.join("drm");
        for (card, address, vendor, driver, boot) in [
            ("card0", "0000:01:00.0", "0x10de", "nvidia", "0"),
            ("card1", "0000:05:00.0", "0x1002", "amdgpu", "1"),
        ] {
            let device = dir.join("pci").join(address);
            write(&device.join("vendor"), vendor);
            write(&device.join("boot_vga"), boot);
            let status = if nvidia_asleep && driver == "nvidia" {
                "suspended"
            } else {
                "active"
            };
            write(&device.join("power/runtime_status"), status);
            std::fs::create_dir_all(dir.join("drivers").join(driver)).unwrap();
            std::os::unix::fs::symlink(dir.join("drivers").join(driver), device.join("driver"))
                .unwrap();
            std::fs::create_dir_all(drm.join(card)).unwrap();
            std::os::unix::fs::symlink(&device, drm.join(card).join("device")).unwrap();
        }
        drm
    }

    /// A file of `pid` open on AMD's render node, holding `vram` and `gtt`.
    fn opened(proc: &Path, pid: u32, fd: u32, client: u32, vram: &str, gtt: &str) {
        let dir = proc.join(pid.to_string());
        std::fs::create_dir_all(dir.join("fd")).unwrap();
        std::os::unix::fs::symlink("/dev/dri/renderD128", dir.join("fd").join(fd.to_string()))
            .unwrap();
        write(
            &dir.join("fdinfo").join(fd.to_string()),
            &format!(
                "pos:\t0\ndrm-driver:\tamdgpu\ndrm-client-id:\t{client}\n\
                 drm-pdev:\t0000:05:00.0\ndrm-total-gtt:\t{gtt}\ndrm-total-vram:\t{vram}\n"
            ),
        );
    }

    /// Issue #874, as seen on the laptop: the game holds a few MiB on the chip that drives the
    /// screen (its frames shown there) and 1465 MiB on NVIDIA's card: it renders on the
    /// dedicated card. On the chip, it is the integrated one. NVIDIA's card asleep is never
    /// asked: nothing runs on it.
    #[test]
    fn the_card_a_game_renders_on_is_read_from_its_processes() {
        let dir = std::env::temp_dir().join(format!("games-card-used-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let drm = machine(&dir.join("awake"), false);
        let proc = dir.join("proc");
        opened(&proc, 26289, 529, 1156, "12 KiB", "2 MiB");
        std::fs::create_dir_all(proc.join("26300/fd")).unwrap();
        let listed = || Some("25857, 5\n26289, 1465\n".to_owned());
        let game = [26289, 26300];
        assert_eq!(used(&proc, &drm, &game, listed), Some(Card::Dedicated));
        assert_eq!(
            used(&proc, &drm, &[25857], listed),
            None,
            "Steam's web helper, 5 MiB: renders on none"
        );
        assert_eq!(used(&proc, &drm, &game, || None), None, "nvidia-smi silent");

        let asleep = machine(&dir.join("asleep"), true);
        opened(&proc, 4100, 40, 7, "512 MiB", "300 MiB");
        // The same file seen by a second process counts once.
        opened(&proc, 4101, 41, 7, "512 MiB", "300 MiB");
        let never = || -> Option<String> { panic!("NVIDIA's card asleep was asked") };
        assert_eq!(
            used(&proc, &asleep, &[4100, 4101], never),
            Some(Card::Integrated)
        );
        assert_eq!(drm_memory(&proc, &[4100, 4101])["0000:05:00.0"], 812 << 20);
        assert_eq!(used(&proc, &asleep, &[], never), None, "no process");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The card chosen per game is kept; « Automatique » follows « Menu »; a game gets its
    /// card's variables with the mark last, none on a machine without a choice.
    #[test]
    fn the_card_of_each_game_is_kept_and_given() {
        let dir = std::env::temp_dir().join(format!("games-cards-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let drm = machine(&dir, false);
        let file = dir.join("config/sherlockos/games-cards");
        let mut cards = Cards::read(&drm, file.clone());
        assert!(cards.choice());
        assert_eq!(
            cards.dedicated.len(),
            5,
            "NVIDIA's PRIME render offload, DXVK's and VKD3D's filters"
        );
        assert!(cards.steam_only, "an NVIDIA card");
        let (one, two) = (games::source::steam::id(620), games::source::steam::id(400));
        cards.seen.insert(one.clone(), Card::Dedicated);
        cards.choose(&one, Card::Integrated);
        assert!(
            cards.seen.is_empty(),
            "what was seen is no longer the choice"
        );
        let again = Cards::read(&drm, file.clone());
        assert_eq!(again.of(&one), Card::Integrated);
        assert_eq!(again.of(&two), Card::Automatic);
        let mark = (CARD_MARK.to_owned(), "integrated".to_owned());
        let pair = |k: &str, v: &str| (k.to_owned(), v.to_owned());
        assert_eq!(
            cards.given(&one, Card::Automatic),
            [
                pair("MESA_VK_DEVICE_SELECT_FORCE_DEFAULT_DEVICE", "1"),
                pair("DXVK_FILTER_DEVICE_NAME", "RADV"),
                pair("VKD3D_FILTER_DEVICE_NAME", "RADV"),
                mark
            ]
        );
        let given = cards.given(&two, Card::Automatic);
        assert_eq!(given[0].0, "__NV_PRIME_RENDER_OFFLOAD");
        assert_eq!(given.last().unwrap().1, "dedicated");
        assert_eq!(cards.planned(&two, Card::Integrated), Card::Integrated);
        assert_eq!(cards.planned(&one, Card::Dedicated), Card::Integrated);
        // Lot G-21: beside an NVIDIA card, « Automatique » keeps a game that is not Steam's on
        // the integrated chip; « Menu »'s own choice and the game's still win.
        let heroic = Id::new("heroic", "legendary:petitplanet");
        assert_eq!(cards.planned(&heroic, Card::Automatic), Card::Integrated);
        assert_eq!(
            cards.given(&heroic, Card::Automatic).last().unwrap().1,
            "integrated"
        );
        assert_eq!(cards.planned(&heroic, Card::Dedicated), Card::Dedicated);
        assert_eq!(cards.planned(&two, Card::Automatic), Card::Dedicated);
        let other = Cards {
            steam_only: false,
            ..cards.clone()
        };
        assert_eq!(other.planned(&heroic, Card::Automatic), Card::Dedicated);
        cards.choose(&one, Card::Automatic);
        assert!(Cards::read(&drm, file).chosen.is_empty());
        assert!(Cards::default().given(&two, Card::Automatic).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
    /// Lot Q-321: MangoHud's variables before the card's, the mark last; alone with
    /// `CARD_MARK=none`; left out when a shell would split their path.
    #[test]
    fn mangohud_goes_before_the_card_and_never_with_a_split_path() {
        let pair = |k: &str, v: &str| (k.to_owned(), v.to_owned());
        let mangohud = vec![
            pair("MANGOHUD", "1"),
            pair(
                "MANGOHUD_CONFIGFILE",
                "/home/u/.local/state/sherlockos/mangohud.conf",
            ),
        ];
        let card = vec![
            pair("__NV_PRIME_RENDER_OFFLOAD", "1"),
            pair(CARD_MARK, "dedicated"),
        ];
        let both = with_mangohud(mangohud.clone(), card.clone());
        assert_eq!(both[..2], mangohud[..]);
        assert_eq!(both[2..], card[..]);
        assert_eq!(
            with_mangohud(mangohud.clone(), Vec::new()).last(),
            Some(&pair(CARD_MARK, "none"))
        );
        assert_eq!(with_mangohud(Vec::new(), card.clone()), card);
        assert!(with_mangohud(Vec::new(), Vec::new()).is_empty());
        let spaced = vec![
            pair("MANGOHUD", "1"),
            pair(
                "MANGOHUD_CONFIGFILE",
                "/home/a b/.local/state/sherlockos/mangohud.conf",
            ),
        ];
        assert_eq!(with_mangohud(spaced, card.clone()), card);
    }
    /// Lot Q-321: Steam's client starts on the dedicated card as its entry asks, Valve's first
    /// then Flathub's, the user's folder before the system's; an entry that does not prefer the
    /// card keeps it off; no entry counts as Valve's.
    #[test]
    fn steam_starts_on_the_card_its_entry_prefers() {
        let dir = std::env::temp_dir().join(format!("games-steam-entry-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (user, system) = (dir.join("user"), dir.join("system"));
        let entry = |folder: &Path, id: &str, prefers: bool| {
            std::fs::create_dir_all(folder.join("applications")).unwrap();
            let text = format!(
                "[Desktop Entry]\nType=Application\nName=Steam\nExec=steam %U\n\
                 PrefersNonDefaultGPU={prefers}\n"
            );
            std::fs::write(folder.join("applications").join(id), text).unwrap();
        };
        let data = [user.clone(), system.clone()];
        assert!(steam_entry(data.iter()).is_none());
        entry(&system, "com.valvesoftware.Steam.desktop", true);
        assert_eq!(
            steam_entry(data.iter()).map(|e| e.id),
            Some("com.valvesoftware.Steam.desktop".to_owned())
        );
        entry(&system, "steam.desktop", true);
        entry(&user, "steam.desktop", false);
        let found = steam_entry(data.iter()).unwrap();
        assert_eq!(found.path, user.join("applications/steam.desktop"));
        let env = vec![("__NV_PRIME_RENDER_OFFLOAD".to_owned(), "1".to_owned())];
        let gpu_run = PathBuf::from("/usr/lib/sherlockos/sherlockos-gpu-run");
        assert_eq!(
            runner_from(Some(&found), gpu_run.clone(), env.clone()),
            None
        );
        let valve = steam_entry([system.clone()].iter()).unwrap();
        let runner = runner_from(Some(&valve), gpu_run.clone(), env.clone()).unwrap();
        assert_eq!((runner.program, runner.env), (gpu_run.clone(), env.clone()));
        assert!(runner_from(None, gpu_run, env).is_some());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
