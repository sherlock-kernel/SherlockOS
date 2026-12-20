//! The installer's window, laid out as the first start of Windows 11 in SherlockOS's identity:
//! one large card of glass over the blurred wallpaper, Sherlock animated on its left, reacting to
//! each step, the question on its right with its large choices and the buttons at the bottom
//! right. A question slides in on a spring.

use std::time::{Duration, Instant};

use iced::widget::image;
use iced::widget::{Space, button, column, container, row, stack, text};
use iced::{
    Alignment, Background, Border, Element, Length, Padding, Point, Subscription, Task, window,
};
use install_engine::Step;
use install_engine::disks::{Disk, Kind};
use install_engine::plan::{KEYBOARDS, Language};
use install_engine::probe::Probe;
use lock::app::Mascot;
use lock::background::{Picture, Pictures};
use sherlock_3d::{Cut, Mood, Sherlock3d};
use sherlock_ui::focus::Focusable;
use sherlock_ui::i18n::{self, Tr};
use sherlock_ui::icon::Icon;
use sherlock_ui::installer as ui;
use sherlock_ui::motion::Animation;
use sherlock_ui::{color, component, t, texts, typography};
use std::path::PathBuf;

use crate::beside;
use crate::failure::{Failure, Said};
use crate::keys::{self, Press};
use crate::model::{self, Choices, DiskMode, Link, Page, Problem};
use crate::network::{Net, NetPage};
use crate::system::{self, Event};

#[derive(Debug, Clone)]
pub enum Message {
    Frame(Instant),
    Mascot(Option<Mascot>),
    /// Sherlock's sharp stills, for a window drawn in software.
    Stills(Vec<(Mood, image::Handle)>),
    /// The blurred wallpaper behind the card, dark and light, as the lock screen's.
    Background(Pictures),
    /// The disks, and whether one of Intel's controllers is in RAID mode or VMD.
    Disks(Vec<Disk>, bool),
    /// The network page and NetworkManager's answers.
    Net(Net),
    Language(Language),
    Keyboard(&'static str),
    Disk(usize),
    FullName(String),
    User(String),
    Password(String),
    Confirm(String),
    /// The computer's name, typed.
    Hostname(String),
    /// The machine's model, read from the firmware.
    Model(String),
    Typed(String),
    /// How SherlockOS goes on the disk.
    Mode(DiskMode),
    /// The disk's systems and free space read by `sherlockos-install probe`, for that disk.
    Probed(PathBuf, Result<Probe, Failure>),
    /// Encrypt SherlockOS's partition, or not.
    Encrypt(bool),
    /// The slider of the other system's size, from its least to its most, 0 to 100.
    Share(u8),
    /// A key no control took (`keys::press`).
    Key(Press),
    Next,
    Back,
    Install,
    /// The password hashed for the account and for GRUB, off the interface's thread.
    Hashed(Result<(String, Option<String>), Failure>),
    Engine(Event),
    /// « Détails » under a failure: the line of the program that failed, shown or hidden.
    Details,
    Restart,
}

/// Where the installation stands.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Progress {
    pub step: Option<Step>,
    pub index: usize,
    pub count: usize,
    /// Of the step under way, when it says so (the copy of the system).
    pub fraction: f64,
    /// Why it stopped, as the window says it (lot UX-08).
    pub failed: Option<Failure>,
    /// The index of the system's step, once it started.
    pub system_at: Option<usize>,
}

impl Progress {
    /// Of the whole installation, from 0 to 1: the system's step (the copy of the image, or the
    /// download and installation of its packages) weighs as much as all the others together.
    pub fn overall(&self) -> f32 {
        if self.count == 0 {
            return 0.0;
        }
        let weight = self.count as f64;
        let total = (self.count - 1) as f64 + weight;
        let past = matches!(self.system_at, Some(at) if self.index > at);
        let before = self.index as f64 + if past { weight - 1.0 } else { 0.0 };
        let current = if self.step == Some(Step::WriteSystem) {
            self.fraction * weight
        } else {
            0.0
        };
        ((before + current) / total).clamp(0.0, 1.0) as f32
    }
}

/// The moods the stage shows.
pub const MOODS: [Mood; 5] = [
    Mood::Idle,
    Mood::Wave,
    Mood::Think,
    Mood::Success,
    Mood::Sorry,
];

/// Whether the window draws on the processor (tiny-skia, or Vulkan on lavapipe), set once by
/// `main` from the renderer's choice: the stage then shows sharp stills instead of the
/// animation, which would redraw the whole window 30 times a second on the processor.
static SOFTWARE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_software(software: bool) {
    SOFTWARE.store(software, std::sync::atomic::Ordering::Relaxed);
}

fn software() -> bool {
    SOFTWARE.load(std::sync::atomic::Ordering::Relaxed)
}

/// The stills' size in physical pixels: the stage's, twice, for screens at scale 2.
pub fn still_pixels() -> (u32, u32) {
    (
        (ui::SHERLOCK_WIDTH * 2.0) as u32,
        (ui::SHERLOCK_HEIGHT * 2.0) as u32,
    )
}

pub struct Installer {
    page: Page,
    pub choices: Choices,
    disks: Vec<Disk>,
    /// One of Intel's controllers is in RAID mode or VMD (lot S-34).
    intel_raid: bool,
    /// The smallest disk the system fits on.
    minimum: u64,
    /// The link and the Wi-Fi, on the network page.
    net: NetPage,
    /// The installation needs the network (`model::NETWORK_REQUIRED`).
    network_required: bool,
    progress: Progress,
    /// The problem shown under the page, once « Continuer » was pressed.
    problem: Option<Problem>,
    typed: String,
    /// The encrypted disk's recovery key, shown on the last page only.
    recovery: Option<String>,
    /// The chosen disk's systems and free space as the engine read them (lot S-41c).
    probe: Option<Result<Probe, Failure>>,
    /// The way onto the disk was chosen by a click, not by the probe's default.
    mode_chosen: bool,
    /// « À côté de Pop!_OS », the label of the choice beside the other system.
    beside_label: String,
    /// « Détails » is unfolded under the failure shown.
    details: bool,
    mascot: Option<Mascot>,
    stills: Vec<(Mood, image::Handle)>,
    background: Option<(image::Handle, image::Handle)>,
    start: Instant,
    now: Duration,
    /// From 1 to 0 as a page arrives; its sign tells from which side.
    slide: Animation,
    direction: f32,
}

impl Installer {
    pub fn new(disks: Vec<Disk>, minimum: u64, link: Link) -> Self {
        let language = match i18n::language() {
            i18n::Language::French => Language::Fr,
            i18n::Language::English => Language::En,
        };
        let choices = Choices {
            language,
            keyboard: model::keyboard_for(language).to_owned(),
            ..Choices::default()
        };
        Self {
            page: Page::Welcome,
            choices,
            disks,
            intel_raid: false,
            minimum,
            net: NetPage {
                link,
                ..NetPage::default()
            },
            network_required: model::NETWORK_REQUIRED,
            progress: Progress::default(),
            problem: None,
            typed: String::new(),
            recovery: None,
            probe: None,
            mode_chosen: false,
            beside_label: t!("installer-disk-mode-other"),
            details: false,
            mascot: None,
            stills: Vec::new(),
            background: None,
            start: Instant::now(),
            now: Duration::ZERO,
            slide: Animation::new(ui::PAGE_SPRING, 1.0, 0.0, Duration::ZERO),
            direction: 1.0,
        }
    }

    /// The window at its start: the disks, the network and Sherlock's model read off the
    /// interface's thread.
    pub fn boot() -> (Self, Task<Message>) {
        let minimum = install_engine::steps::minimum_disk(system::image_bytes());
        let mut installer = Self::new(Vec::new(), minimum, Link::Offline);
        installer.choices.encrypt = system::is_laptop();
        installer.network_required = system::network_required();
        let disks = lock::in_background(
            "disks",
            || Some((system::disks(), system::intel_raid())),
            |d| d.map(|(disks, raid)| Message::Disks(disks, raid)),
        );
        let online = NetPage::first_read();
        let mascot = lock::in_background(
            "mascot",
            || {
                let path = sherlock_3d::locate::find()?;
                sherlock_3d::Model::open(&path).ok()
            },
            |model| {
                Some(Message::Mascot(
                    model.map(|m| Mascot(std::sync::Arc::new(m))),
                ))
            },
        );
        let model = lock::in_background(
            "model",
            || Some(system::machine_model()),
            |m| m.map(Message::Model),
        );
        let background = lock::in_background("background", system::backdrop, |pictures| {
            pictures.map(Message::Background)
        });
        let fullscreen =
            window::latest().and_then(|id| window::set_mode(id, window::Mode::Fullscreen));
        (
            installer,
            Task::batch([disks, online, mascot, model, background, fullscreen]),
        )
    }

    pub fn page(&self) -> Page {
        self.page
    }

    /// The recovery key the engine gave, for the tests.
    pub fn recovery(&self) -> Option<&str> {
        self.recovery.as_deref()
    }

    /// Shows a page at once, its arrival done: the screenshots of the tests.
    pub fn show(&mut self, page: Page) {
        self.page = page;
        self.slide = Animation::new(ui::PAGE_SPRING, 0.0, 0.0, self.now);
    }

    /// The network page's state, for the tests.
    pub fn net(&self) -> &NetPage {
        &self.net
    }

    /// The installation needs the network (a key without the system's image): for the tests.
    pub fn require_network(&mut self, required: bool) {
        self.network_required = required;
    }

    pub fn progress(&self) -> &Progress {
        &self.progress
    }

    /// Moves the clock of the animations, for the tests.
    pub fn set_elapsed(&mut self, elapsed: Duration) {
        self.now = elapsed;
    }

    fn animating(&self) -> bool {
        !self.slide.is_done(self.now, 0.002)
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let keys = iced::keyboard::listen()
            .filter_map(keys::press)
            .map(Message::Key);
        let frames = match self.animating() {
            true => window::frames().map(Message::Frame),
            false => Subscription::none(),
        };
        // NetworkManager read again while its page is shown only.
        let network = match self.page {
            Page::Network => {
                Subscription::run_with((), system::ticks).map(|()| Message::Net(Net::Tick))
            }
            _ => Subscription::none(),
        };
        Subscription::batch([keys, frames, network])
    }

    /// A key no control took: Tab moves the focus; Enter answers the page as its main button
    /// does, but never « Installer », which only a click or the button's own focus presses;
    /// Escape goes back wherever « Retour » is.
    fn key(&mut self, press: Press) -> Task<Message> {
        match press {
            Press::Focus(direction) => keys::advance(direction),
            Press::Enter => match self.page {
                Page::Summary | Page::Installing => Task::none(),
                Page::Done => self.update(Message::Restart),
                _ if self.can_go_forward() => self.update(Message::Next),
                _ => Task::none(),
            },
            Press::Escape if self.page.back(self.net.link).is_some() => self.update(Message::Back),
            Press::Escape => Task::none(),
        }
    }

    fn go(&mut self, page: Page) {
        self.direction = if page > self.page { 1.0 } else { -1.0 };
        self.page = page;
        self.problem = None;
        self.slide = Animation::new(ui::PAGE_SPRING, 1.0, 0.0, self.now);
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        let task = self.answer(message);
        // « À côté de Pop!_OS », in the language and for the disk of the moment, kept here for
        // the view to borrow.
        self.beside_label = match self.other_name() {
            Some(name) => t!("installer-disk-mode-beside", name = name),
            None => t!("installer-disk-mode-other"),
        };
        task
    }

    /// The name of the system kept beside SherlockOS: its real name once read, Windows or
    /// Linux before; `None` when the disk holds neither.
    fn other_name(&self) -> Option<String> {
        if let Some(system) = self.beside_target() {
            return Some(system.name);
        }
        let disk = self.choices.disk.as_ref()?;
        if disk.has_windows() {
            Some("Windows".to_owned())
        } else {
            disk.has_linux().then(|| "Linux".to_owned())
        }
    }

    fn answer(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Frame(at) => self.now = at.saturating_duration_since(self.start),
            Message::Mascot(mascot) => {
                self.mascot = mascot;
                // In software the widget would show the boards' small picture: sharp stills of
                // each mood are rendered once instead, on lavapipe when it is there.
                if let (true, Some(Mascot(model))) = (software(), &self.mascot) {
                    let model = model.clone();
                    let size = still_pixels();
                    return lock::in_background(
                        "stills",
                        move || system::stills(&model, &MOODS, size),
                        |stills| stills.map(Message::Stills),
                    );
                }
            }
            Message::Stills(stills) => self.stills = stills,
            Message::Background(Pictures { dark, light }) => {
                let handle =
                    |Picture {
                         width,
                         height,
                         rgba,
                     }| { image::Handle::from_rgba(width, height, rgba) };
                self.background = Some((handle(dark), handle(light)));
            }
            Message::Disks(disks, raid) => {
                self.intel_raid = raid;
                // One disk only: it is chosen for you, as macOS does.
                let only = disks.len() == 1 && self.choices.disk.is_none();
                self.disks = disks;
                if only {
                    return self.answer(Message::Disk(0));
                }
            }
            Message::Net(change) => return self.net.update(change),
            Message::Language(language) => {
                self.choices.language = language;
                if !self.choices.keyboard_edited {
                    self.choices.keyboard = model::keyboard_for(language).to_owned();
                }
                i18n::set_language(match language {
                    Language::Fr => i18n::Language::French,
                    Language::En => i18n::Language::English,
                });
            }
            Message::Keyboard(id) => {
                self.choices.keyboard = id.to_owned();
                self.choices.keyboard_edited = true;
            }
            Message::Disk(index) => {
                self.choices.disk = self.disks.get(index).cloned();
                self.choices.mode = DiskMode::Erase;
                self.choices.shrink = None;
                self.probe = None;
                self.mode_chosen = false;
                // What the disk holds is read at once: the page offers to keep it.
                return self.probe_disk();
            }
            Message::FullName(name) => self.choices.set_full_name(name),
            Message::User(user) => self.choices.set_user(user),
            Message::Password(password) => self.choices.password = password,
            Message::Confirm(confirm) => self.choices.confirm = confirm,
            Message::Hostname(name) => self.choices.set_hostname(name),
            Message::Model(model) => self.choices.set_model(model),
            Message::Typed(typed) => self.typed = typed,
            Message::Mode(mode) => {
                self.choices.mode = mode;
                self.mode_chosen = true;
                self.choices.shrink = None;
                match self.probe {
                    // Read again after a failure (the question of the password closed).
                    Some(Err(_)) if mode != DiskMode::Erase => {
                        self.probe = None;
                        return self.probe_disk();
                    }
                    Some(Ok(_)) if mode == DiskMode::Beside => self.advise(),
                    _ => {}
                }
            }
            Message::Encrypt(encrypt) => self.choices.encrypt = encrypt,
            Message::Probed(device, probe) => {
                // A disk chosen since: its own answer comes.
                if self.choices.disk.as_ref().map(|d| &d.path) != Some(&device) {
                    return Task::none();
                }
                self.probe = Some(probe);
                self.choices.shrink = None;
                // Kept by default, as Ubuntu's « À côté de » is: the other system when it has
                // room, else the free space, else the disk erased, which says what it erases.
                if !self.mode_chosen {
                    self.choices.mode = if self.beside_range().is_some() {
                        DiskMode::Beside
                    } else if self.free_possible() {
                        DiskMode::Free
                    } else {
                        DiskMode::Erase
                    };
                }
                if self.choices.mode == DiskMode::Beside {
                    self.advise();
                }
            }
            Message::Share(share) => {
                if let Some((system, least, most, _)) = self.beside_range() {
                    let bytes = least + (most - least) / 100 * u64::from(share.min(100));
                    self.choices.shrink = Some((system.partition, bytes));
                }
            }
            Message::Next => match self.leave() {
                Err(problem) => self.problem = Some(problem),
                Ok(()) => {
                    if let Some(next) = self.page.next(self.net.link) {
                        self.go(next);
                        if next == Page::Network {
                            return self.net.open();
                        }
                    }
                }
            },
            Message::Back => {
                if let Some(back) = self.page.back(self.net.link) {
                    self.go(back);
                    if back == Page::Network {
                        return self.net.open();
                    }
                }
            }
            Message::Key(press) => return self.key(press),
            Message::Install => return self.install(),
            Message::Hashed(hashed) => return self.hashed(hashed),
            Message::Engine(event) => self.follow(event),
            Message::Details => self.details = !self.details,
            Message::Restart => system::restart(),
        }
        Task::none()
    }

    /// Whether the page may be left forward.
    fn leave(&self) -> Result<(), Problem> {
        match self.page {
            Page::Network => model::leave_network(self.net.link, self.network_required),
            page => self.choices.check(page, self.minimum),
        }
    }

    /// Nothing is written before this: the summary's button. The installation's page comes at
    /// once; the password is hashed on a thread of its own (`grub-mkpasswd-pbkdf2` derives its
    /// key on purpose slowly), then the engine starts.
    fn install(&mut self) -> Task<Message> {
        if self.choices.disk.is_none() {
            return Task::none();
        }
        // Asked again after a failure before anything started (the question closed): from
        // a clean page.
        self.progress = Progress::default();
        self.details = false;
        self.go(Page::Installing);
        let password = self.choices.password.clone();
        lock::in_background(
            "hash",
            move || {
                let hashed =
                    system::hash(&password).map(|hash| (hash, system::grub_hash(&password)));
                Some(hashed)
            },
            |hashed| hashed.map(Message::Hashed),
        )
    }

    /// The password hashed: the plan made, the engine started.
    fn hashed(&mut self, hashed: Result<(String, Option<String>), Failure>) -> Task<Message> {
        let plan = match hashed {
            Ok((hash, grub)) => self.choices.plan(hash, grub),
            Err(err) => {
                self.progress.failed = Some(err);
                return Task::none();
            }
        };
        match plan {
            Some(plan) => Task::run(system::install(&plan), Message::Engine),
            None => Task::none(),
        }
    }

    fn follow(&mut self, event: Event) {
        match event {
            Event::Step { step, index, count } => {
                self.progress.step = Some(step);
                self.progress.index = index;
                self.progress.count = count;
                self.progress.fraction = 0.0;
                if step == Step::WriteSystem {
                    self.progress.system_at = Some(index);
                }
            }
            Event::Progress { fraction, .. } => self.progress.fraction = fraction,
            Event::Done => self.go(Page::Done),
            Event::RecoveryKey { key } => self.recovery = Some(key),
            Event::Failed {
                step,
                message,
                cause,
            } => {
                // The step is named on the page, above the sentence.
                self.progress.step = Some(step);
                let said = cause.map_or(Said::Step, Said::Cause);
                self.progress.failed = Some(Failure::new(said, message));
            }
            Event::Stopped(failure) => self.progress.failed = Some(failure),
        }
    }

    /// The chosen disk's systems and free space, once read.
    fn probed(&self) -> Option<&Probe> {
        self.probe.as_ref()?.as_ref().ok()
    }

    /// `sherlockos-install probe` on the chosen disk, off the interface's thread. A blank disk
    /// has nothing to keep.
    fn probe_disk(&mut self) -> Task<Message> {
        self.details = false;
        let Some(disk) = self.choices.disk.as_ref().filter(|d| !d.is_blank()) else {
            return Task::none();
        };
        let device = disk.path.clone();
        lock::in_background(
            "probe",
            move || {
                let probe = system::probe(&device);
                Some((device, probe))
            },
            |probe| probe.map(|(device, probe)| Message::Probed(device, probe)),
        )
    }

    /// The advised size first: SherlockOS 64 GiB when the disk allows it.
    fn advise(&mut self) {
        self.choices.shrink = self
            .beside_range()
            .map(|(system, _, _, advised)| (system.partition, advised));
    }

    /// The system « À côté de » shrinks, or why none can be (`beside::target`).
    fn beside_target(&self) -> Option<beside::System> {
        let probe = self.probed()?;
        beside::target(probe, self.minimum, self.free_room())
    }

    /// Beside another system: the one shrunk, and the least, most and advised sizes it may keep.
    fn beside_range(&self) -> Option<(beside::System, u64, u64, u64)> {
        let probe = self.probed()?;
        let disk = self.choices.disk.as_ref()?;
        if beside::disk_refusal(probe, disk).is_some() {
            return None;
        }
        let system = self.beside_target()?;
        let (least, most, advised) = beside::range(&system, self.minimum, self.free_room())?;
        Some((system, least, most, advised))
    }

    /// The name of a system kept beside SherlockOS that starts with Secure Boot on, for the
    /// summary's warning; `Some("")` when only the firmware says it is on.
    fn secure_boot_kept(&self) -> Option<String> {
        if self.choices.mode == DiskMode::Erase {
            return None;
        }
        beside::secure_boot_system(self.probed()?)
    }

    /// Whether « Dans l'espace libre » can hold SherlockOS.
    fn free_possible(&self) -> bool {
        match (self.probed(), &self.choices.disk) {
            (Some(probe), Some(disk)) => beside::free_possible(probe, disk, self.minimum),
            _ => false,
        }
    }

    /// The chosen disk's room that no partition holds.
    fn free_room(&self) -> u64 {
        self.choices.disk.as_ref().map_or(0, |disk| {
            let used: u64 = disk.partitions.iter().map(|p| p.bytes).sum();
            disk.bytes.saturating_sub(used)
        })
    }

    /// SherlockOS's room beside a system kept at `kept` bytes: what the shrink makes, and the
    /// disk's free room, as the bar after shows.
    fn sherlockos_room(&self, system: &beside::System, kept: u64) -> u64 {
        system.bytes.saturating_sub(kept) + self.free_room()
    }

    /// Whether the forward button acts: not beside another system while it is refused or the
    /// disk has no room, nor in a free space too small, there being nothing to choose then (the
    /// other pages say what is missing when it is pressed).
    pub fn can_go_forward(&self) -> bool {
        let beside_unread = self.page == Page::Disk
            && match self.choices.mode {
                DiskMode::Beside => self.choices.shrink.is_none(),
                DiskMode::Free => !self.free_possible(),
                DiskMode::Erase => false,
            };
        let offline = self.page == Page::Network && self.leave().is_err();
        !(beside_unread || offline)
    }

    /// The installation stopped before anything started.
    fn nothing_started(&self) -> bool {
        self.progress
            .failed
            .as_ref()
            .is_some_and(Failure::nothing_started)
    }

    fn mood(&self) -> Mood {
        match self.page {
            Page::Welcome => Mood::Wave,
            Page::Installing if self.progress.failed.is_some() => Mood::Sorry,
            Page::Installing => Mood::Think,
            Page::Done => Mood::Success,
            _ => Mood::Idle,
        }
    }

    fn saying(&self) -> &'static str {
        Tr(match self.page {
            Page::Welcome => "installer-sherlock-welcome",
            Page::Keyboard => "installer-sherlock-keyboard",
            Page::Network if self.network_required => "installer-sherlock-network-required",
            Page::Network => "installer-sherlock-network",
            Page::Disk => "installer-sherlock-disk",
            Page::Account => "installer-sherlock-account",
            Page::Summary => "installer-sherlock-summary",
            Page::Installing if self.nothing_started() => "installer-sherlock-retry",
            Page::Installing if self.progress.failed.is_some() => "installer-sherlock-failed",
            Page::Installing => "installer-sherlock-installing",
            Page::Done => "installer-sherlock-done",
        })
        .get()
    }

    pub fn view(&self) -> Element<'_, Message> {
        let card = row![
            container(self.stage()).width(Length::FillPortion(ui::STAGE_PORTION)),
            container(self.question()).width(Length::FillPortion(ui::QUESTION_PORTION)),
        ]
        .height(Length::Fill);
        let card = container(card)
            .max_width(ui::CARD_MAX_WIDTH)
            .max_height(ui::CARD_MAX_HEIGHT)
            .width(Length::Fill)
            .height(Length::Fill)
            .clip(true)
            .style(|_| {
                let palette = color::palette();
                container::Style {
                    background: Some(Background::Color(palette.glass.into())),
                    border: Border::default()
                        .rounded(ui::CARD_RADIUS)
                        .width(1.0)
                        .color(palette.border),
                    ..container::Style::default()
                }
            });
        let plain = container(Space::new().width(Length::Fill).height(Length::Fill)).style(|_| {
            container::Style {
                background: Some(Background::Color(color::palette().system_screen.into())),
                ..container::Style::default()
            }
        });
        stack![
            plain,
            lock::view::backdrop(self.background.as_ref(), 1.0),
            container(card)
                .padding(ui::CARD_MARGIN)
                .center(Length::Fill),
        ]
        .into()
    }

    /// The stage: Sherlock, whole, animated, his sentence under him.
    fn stage(&self) -> Element<'_, Message> {
        let palette = color::palette();
        let mood = self.mood();
        let still = self.stills.iter().find(|(m, _)| *m == mood);
        let sherlock: Element<'_, Message> = match still {
            Some((_, handle)) => image(handle.clone())
                .width(Length::Fixed(ui::SHERLOCK_WIDTH))
                .height(Length::Fixed(ui::SHERLOCK_HEIGHT))
                .content_fit(iced::ContentFit::Contain)
                .into(),
            None => self.sherlock_3d(mood),
        };
        let saying = container(
            text(self.saying())
                .size(ui::saying_size())
                .color(palette.text_on_cream),
        )
        .padding(ui::SAYING_PADDING)
        .max_width(ui::SAYING_MAX_WIDTH)
        .style(|_| container::Style {
            background: Some(Background::Color(color::palette().cream.into())),
            border: Border::default().rounded(ui::SAYING_RADIUS),
            ..container::Style::default()
        });
        let stage = column![sherlock, saying]
            .spacing(ui::ROW_GAP * 2.0)
            .align_x(Alignment::Center);
        container(stage)
            .padding(ui::STAGE_PADDING)
            .center(Length::Fill)
            .style(|_| container::Style {
                background: Some(Background::Color(color::palette().inset.into())),
                ..container::Style::default()
            })
            .into()
    }

    /// Sherlock animated by his model; the widget shows its own still without one.
    fn sherlock_3d(&self, mood: Mood) -> Element<'_, Message> {
        // On the pages of lists he looks at them, on the right.
        let gaze = matches!(self.page, Page::Keyboard | Page::Disk | Page::Summary)
            .then(|| Point::new(ui::SHERLOCK_WIDTH * 3.0, ui::SHERLOCK_HEIGHT / 2.0));
        Sherlock3d::new(self.mascot.as_ref().map(|m| m.0.clone()))
            .camera(system::STAGE_CAMERA)
            .cut(Cut::None)
            .mood(mood)
            .look_at(gaze)
            // Elsewhere his eyes and head follow the pointer, then glance around (lot M-01).
            .follow_pointer(true)
            .head_follows(!sherlock_ui::motion::still())
            .width(Length::Fixed(ui::SHERLOCK_WIDTH))
            .height(Length::Fixed(ui::SHERLOCK_HEIGHT))
            .into()
    }

    /// The question: title, text, choices, problem, then the buttons at the bottom right.
    fn question(&self) -> Element<'_, Message> {
        let offset = self.slide.value(self.now) as f32 * ui::PAGE_SLIDE * self.direction;
        // On a small screen the question scrolls above its buttons, which stay in place.
        // Room for the focus ring inside the scroller, which clips: taken from the question's
        // padding, the page stays in place.
        let ring = ring_room();
        let page = container(self.page_view()).padding(
            Padding::new(ring)
                .left(ring + offset.max(0.0))
                .right(ring + (-offset).max(0.0)),
        );
        // The scroller of the desktop (UI-11): it floats over the page only while it moves, and
        // hides nothing at rest.
        let page = sherlock_ui::scroll::scroll(page)
            .id(keys::PAGE)
            .height(Length::Fill);
        let [vertical, horizontal] = ui::QUESTION_PADDING;
        let buttons = container(self.buttons()).padding([0.0, ring]);
        column![page, buttons]
            .spacing(ui::CONTENT_GAP - ring)
            .padding([vertical - ring, horizontal - ring])
            .into()
    }

    fn page_view(&self) -> Element<'_, Message> {
        let (title, intro) = match self.page {
            Page::Welcome => ("installer-welcome-title", "installer-welcome-text"),
            Page::Keyboard => ("installer-keyboard-title", "installer-keyboard-text"),
            Page::Network => ("installer-network-title", ""),
            Page::Disk => ("installer-disk-title", "installer-disk-text"),
            Page::Account => ("installer-account-title", "installer-account-text"),
            Page::Summary => ("installer-summary-title", "installer-summary-text"),
            Page::Installing => ("installer-installing-title", "installer-installing-text"),
            Page::Done => ("installer-done-title", "installer-done-text"),
        };
        let head = column![
            text(Tr(title).get())
                .font(typography::title())
                .size(ui::title_size()),
            text(match self.page {
                Page::Network => self.net.intro(self.network_required),
                _ => Tr(intro).get(),
            })
            .size(ui::intro_size())
            .color(color::palette().text_secondary),
        ]
        .spacing(ui::TEXT_GAP);
        let body: Element<'_, Message> = match self.page {
            Page::Welcome => self.languages(),
            Page::Keyboard => self.keyboards(),
            Page::Network => self.net.view(),
            Page::Disk => self.disks(),
            Page::Account => self.account(),
            Page::Summary => self.summary(),
            Page::Installing => self.installing(),
            Page::Done => self.done(),
        };
        let mut page = column![head, body].spacing(ui::CONTENT_GAP);
        if let Some(problem) = self.problem {
            page = page.push(text(self.problem_text(problem)).color(color::palette().salmon_text));
        }
        page.into()
    }

    fn problem_text(&self, problem: Problem) -> String {
        match problem {
            Problem::NoNetwork => t!("installer-network-required"),
            Problem::NoDisk => t!("installer-disk-choose"),
            Problem::DiskTooSmall => {
                t!("installer-disk-too-small", size = texts::size(self.minimum))
            }
            Problem::NoFullName => t!("installer-account-no-name"),
            Problem::BadUser => t!("installer-account-bad-user"),
            Problem::ShortPassword => t!("installer-account-short"),
            Problem::PasswordsDiffer => t!("installer-account-differ"),
            Problem::BadHostname => t!("installer-account-bad-hostname"),
            Problem::NoSize => t!("installer-beside-no-size"),
        }
    }

    fn languages(&self) -> Element<'_, Message> {
        let choice = |language: Language, label: &'static str, detail: &'static str| {
            choice(
                None,
                label,
                Some(Tr(detail).get().to_owned()),
                self.choices.language == language,
                Message::Language(language),
            )
        };
        column![
            choice(
                Language::Fr,
                Tr("installer-language-fr").get(),
                "installer-language-fr-detail"
            ),
            choice(
                Language::En,
                Tr("installer-language-en").get(),
                "installer-language-en-detail"
            ),
        ]
        .spacing(ui::ROW_GAP)
        .into()
    }

    fn keyboards(&self) -> Element<'_, Message> {
        let mut list = column![].spacing(ui::ROW_GAP / 2.0);
        for keyboard in KEYBOARDS {
            let label = Tr(keyboard_key(keyboard.id)).get();
            let chosen = self.choices.keyboard == keyboard.id;
            list = list.push(choice(
                Some(Icon::Keyboard),
                label,
                None,
                chosen,
                Message::Keyboard(keyboard.id),
            ));
        }
        let field = component::text_field(
            Tr("installer-keyboard-try").get(),
            &self.typed,
            Some(Message::Typed),
        )
        .width(Length::Fixed(ui::FIELD_WIDTH));
        column![
            container(
                sherlock_ui::scroll::scroll(container(list).padding(ring_room())).id(keys::LIST)
            )
            .max_height(ui::LIST_MAX_HEIGHT),
            field
        ]
        .spacing(ui::ROW_GAP)
        .into()
    }

    /// Why the NVMe disk may not show, and how to show it, when Intel's RAID mode or VMD hides it
    /// (lot S-34). Text alone until the warning icon is in `sherlock-ui`.
    fn raid_mode(&self) -> Option<Element<'_, Message>> {
        if !install_engine::controllers::hides_disks(self.intel_raid, &self.disks) {
            return None;
        }
        let palette = color::palette();
        Some(
            column![
                text(t!("installer-disk-raid")).color(palette.amber_text),
                component::body(t!("installer-disk-raid-fix")),
                component::body(t!("installer-disk-raid-windows")),
            ]
            .spacing(ui::ROW_GAP / 2.0)
            .into(),
        )
    }

    fn disks(&self) -> Element<'_, Message> {
        if self.disks.is_empty() {
            return match self.raid_mode() {
                Some(raid) => raid,
                None => component::body(Tr("installer-disk-none").get()).into(),
            };
        }
        let mut list = column![].spacing(ui::ROW_GAP);
        for (index, disk) in self.disks.iter().enumerate() {
            let chosen = self
                .choices
                .disk
                .as_ref()
                .is_some_and(|d| d.path == disk.path);
            let detail = disk_detail(disk);
            let icon = if disk.removable {
                Icon::ExternalDrive
            } else {
                Icon::Drive
            };
            list = list.push(choice(
                Some(icon),
                disk_name(disk),
                Some(detail),
                chosen,
                Message::Disk(index),
            ));
        }
        let mode = self.choices.mode;
        let kept = self.choices.disk.as_ref().is_some_and(|d| !d.is_blank());
        let modes = component::segmented(vec![
            (
                Tr("installer-disk-mode-erase").get(),
                mode == DiskMode::Erase,
                Some(Message::Mode(DiskMode::Erase)),
            ),
            (
                self.beside_label.as_str(),
                mode == DiskMode::Beside,
                self.other_name()
                    .is_some()
                    .then_some(Message::Mode(DiskMode::Beside)),
            ),
            (
                Tr("installer-disk-mode-free").get(),
                mode == DiskMode::Free,
                kept.then_some(Message::Mode(DiskMode::Free)),
            ),
        ]);
        let mut page = column![].spacing(ui::ROW_GAP * 2.0);
        // A second disk shows, not the NVMe one: said above the list.
        if let Some(raid) = self.raid_mode() {
            page = page.push(raid);
        }
        page = page.push(list).push(modes);
        let palette = color::palette();
        let salmon = |line: String| -> Element<'_, Message> {
            row![
                component::icon(Icon::Trash, ui::CHOICE_ICON, palette.salmon),
                text(line).color(palette.salmon_text),
            ]
            .spacing(ui::ROW_GAP)
            .align_y(Alignment::Center)
            .into()
        };
        if let Some(disk) = &self.choices.disk {
            match mode {
                DiskMode::Erase if disk.has_windows() => {
                    page = page.push(salmon(t!("installer-disk-erase-windows")));
                }
                DiskMode::Erase if !disk.is_blank() => {
                    page = page.push(salmon(t!("installer-disk-erase-data")));
                }
                DiskMode::Erase => {}
                DiskMode::Beside => page = page.push(self.beside()),
                DiskMode::Free => page = page.push(self.free()),
            }
            let names = self.probed().map(beside::names).unwrap_or_default();
            let after = match (mode, &self.choices.shrink) {
                (DiskMode::Erase, _) => Some(After::Erase),
                (DiskMode::Beside, Some(shrink)) => Some(After::Shrink(shrink)),
                (DiskMode::Free, _) if self.free_possible() => Some(After::Free),
                _ => None,
            };
            if let Some(after) = after {
                page = page.push(before_after(disk, after, &names));
            }
        }
        // Encryption, ticked by default on a laptop (ADR 0050).
        let palette = color::palette();
        page = page.push(
            column![
                component::checkbox(
                    Tr("installer-encrypt").get(),
                    self.choices.encrypt,
                    Some(Message::Encrypt),
                ),
                text(
                    Tr(if self.choices.encrypt {
                        "installer-encrypt-on"
                    } else {
                        "installer-encrypt-why"
                    })
                    .get()
                )
                .size(ui::legend_size())
                .color(palette.text_secondary),
            ]
            .spacing(ui::TEXT_GAP / 2.0),
        );
        page.into()
    }

    /// The disk being read: a spinner; or its reading failed, the failure and its details.
    fn probing(&self) -> Option<Element<'_, Message>> {
        let palette = color::palette();
        match &self.probe {
            None => Some(
                row![
                    component::spinner(ui::CHOICE_ICON),
                    text(Tr("installer-beside-probing").get()).color(palette.text_secondary),
                ]
                .spacing(ui::ROW_GAP)
                .align_y(Alignment::Center)
                .into(),
            ),
            Some(Err(failure)) => Some(component::failure(
                failure.sentence(),
                failure.raw.as_deref(),
                self.details,
                Message::Details,
            )),
            Some(Ok(_)) => None,
        }
    }

    /// Why SherlockOS cannot go beside anything on the disk (MBR, no EFI partition), in plain
    /// words.
    fn disk_refused(&self) -> Option<Element<'_, Message>> {
        let refusal = beside::disk_refusal(self.probed()?, self.choices.disk.as_ref()?)?;
        let key = match refusal {
            beside::DiskRefusal::NotGpt => "installer-beside-not-gpt",
            beside::DiskRefusal::NoEfi => "installer-beside-no-efi",
        };
        Some(
            text(Tr(key).get())
                .color(color::palette().salmon_text)
                .into(),
        )
    }

    /// Beside another system: what the engine read, the refusals in plain words, or the slider.
    fn beside(&self) -> Element<'_, Message> {
        let palette = color::palette();
        if let Some(waiting) = self.probing() {
            return waiting;
        }
        if let Some(refused) = self.disk_refused() {
            return refused;
        }
        let Some(system) = self.beside_target() else {
            return text(Tr("installer-beside-none").get())
                .color(palette.salmon_text)
                .into();
        };
        let name = system.name.clone();
        if let Some(refusal) = system.refusal {
            let line = match refusal {
                beside::Refusal::BitLocker => t!("installer-beside-bitlocker"),
                beside::Refusal::WindowsHibernated => t!("installer-beside-hibernated"),
                beside::Refusal::WindowsUnclean => t!("installer-beside-unclean"),
                beside::Refusal::Hibernated => t!("installer-beside-linux-hibernated", name = name),
                beside::Refusal::Unclean => t!("installer-beside-linux-unclean", name = name),
                beside::Refusal::Encrypted => t!("installer-beside-encrypted", name = name),
                beside::Refusal::Lvm => t!("installer-beside-lvm", name = name),
                beside::Refusal::Xfs => t!("installer-beside-xfs", name = name),
                beside::Refusal::Unknown => t!("installer-beside-unknown", name = name),
                beside::Refusal::NoRoom => t!("installer-beside-no-room", name = name),
            };
            return text(line).color(palette.salmon_text).into();
        }
        let (Some((_, least, most, advised)), Some((_, kept))) =
            (self.beside_range(), self.choices.shrink.as_ref())
        else {
            return text(t!("installer-beside-no-room", name = name))
                .color(palette.salmon_text)
                .into();
        };
        let share = ((kept - least) * 100 / (most - least).max(1)).min(100) as u8;
        let sherlockos = self.sherlockos_room(&system, *kept);
        let advised = self.sherlockos_room(&system, advised);
        // Windows checks its disk at its next start; a Linux system starts as before, from
        // SherlockOS's menu.
        let warning = if system.windows {
            t!("installer-beside-shrink", size = texts::size(*kept))
        } else {
            t!(
                "installer-beside-shrink-linux",
                name = name.clone(),
                size = texts::size(*kept)
            )
        };
        column![
            component::slider(share, Some(Message::Share)),
            // The sizes and the advice on one line, the page holding at 1080 lines.
            row![
                text(t!(
                    "installer-beside-sizes",
                    name = name,
                    kept = texts::size(*kept),
                    sherlockos = texts::size(sherlockos)
                ))
                .color(palette.text_secondary),
                text(t!("installer-beside-advised", size = texts::size(advised)))
                    .size(ui::legend_size())
                    .color(palette.text_tertiary),
            ]
            .spacing(ui::LEGEND_GAP)
            .align_y(Alignment::Center),
            // No icon: sherlock-ui has no warning one yet, and a bin would say « deleted ».
            text(warning).color(palette.salmon_text),
        ]
        .spacing(ui::TEXT_GAP)
        .into()
    }

    /// In the free space: what it holds, or why it cannot hold SherlockOS.
    fn free(&self) -> Element<'_, Message> {
        let palette = color::palette();
        if let Some(waiting) = self.probing() {
            return waiting;
        }
        if let Some(refused) = self.disk_refused() {
            return refused;
        }
        let free = self.probed().map_or(0, |p| p.free);
        if free < self.minimum {
            return text(t!(
                "installer-free-small",
                free = texts::size(free),
                size = texts::size(self.minimum)
            ))
            .color(palette.salmon_text)
            .into();
        }
        text(t!("installer-free-kept", size = texts::size(free)))
            .color(palette.text_secondary)
            .into()
    }

    fn account(&self) -> Element<'_, Message> {
        // A label over each field: a field filled for you no longer shows its placeholder.
        let field = |label: &'static str, value: &str, on: fn(String) -> Message, secure: bool| {
            column![
                text(Tr(label).get())
                    .size(ui::legend_size())
                    .color(color::palette().text_secondary),
                component::text_field("", value, Some(on))
                    .secure(secure)
                    .width(Length::Fixed(ui::FIELD_WIDTH)),
            ]
            .spacing(ui::TEXT_GAP / 2.0)
        };
        let host = column![
            field(
                "installer-account-hostname",
                &self.choices.hostname,
                Message::Hostname,
                false
            ),
            text(Tr("installer-account-hostname-help").get())
                .size(ui::legend_size())
                .color(color::palette().text_tertiary),
        ]
        .spacing(ui::TEXT_GAP / 2.0);
        column![
            field(
                "installer-account-full-name",
                &self.choices.full_name,
                Message::FullName,
                false
            ),
            field(
                "installer-account-user",
                &self.choices.user,
                Message::User,
                false
            ),
            field(
                "installer-account-password",
                &self.choices.password,
                Message::Password,
                true
            ),
            field(
                "installer-account-confirm",
                &self.choices.confirm,
                Message::Confirm,
                true
            ),
            host
        ]
        .spacing(ui::ROW_GAP)
        .into()
    }

    fn summary(&self) -> Element<'_, Message> {
        let palette = color::palette();
        let disk = self.choices.disk.as_ref();
        let disk_line = disk.map(disk_name).unwrap_or_default();
        let erase = match (&self.choices.mode, &self.choices.shrink) {
            (DiskMode::Beside, Some((_, kept))) => t!(
                "installer-summary-shrink",
                name = self.beside_target().map(|s| s.name).unwrap_or_default(),
                size = texts::size(*kept)
            ),
            (DiskMode::Free, _) => t!(
                "installer-summary-free",
                size = texts::size(self.probed().map_or(0, |p| p.free))
            ),
            _ => t!("installer-summary-erase", disk = disk_line.clone()),
        };
        let mut destructive = column![
            component::section_label(Tr("installer-summary-destructive").get()),
            row![
                component::icon(Icon::Trash, ui::CHOICE_ICON, palette.salmon_text),
                text(erase).color(palette.salmon_text),
            ]
            .spacing(ui::ROW_GAP)
            .align_y(Alignment::Center),
        ]
        .spacing(ui::TEXT_GAP);
        // A system kept that starts with Secure Boot on: SherlockOS needs it off (ADR 0059).
        if let Some(name) = self.secure_boot_kept() {
            let line = if name.is_empty() {
                t!("installer-summary-secure-boot-on")
            } else {
                t!("installer-summary-secure-boot", name = name)
            };
            destructive = destructive.push(text(line).color(palette.text_secondary));
        }
        let language = Tr(match self.choices.language {
            Language::Fr => "installer-language-fr",
            Language::En => "installer-language-en",
        })
        .get();
        let keyboard = Tr(keyboard_key(&self.choices.keyboard)).get();
        let account = format!("{} ({})", self.choices.full_name.trim(), self.choices.user);
        let line = |label: &'static str, value: String| {
            row![
                text(Tr(label).get())
                    .color(palette.text_tertiary)
                    .width(Length::Fixed(ui::SUMMARY_LABEL_WIDTH)),
                text(value),
            ]
        };
        column![
            destructive,
            column![
                component::section_label(Tr("installer-summary-settings").get()),
                line("installer-summary-disk", disk_line),
                line("installer-summary-language", language.to_owned()),
                line("installer-summary-keyboard", keyboard.to_owned()),
                line("installer-summary-account", account),
                line("installer-summary-hostname", self.choices.hostname.clone()),
                line(
                    "installer-summary-encryption",
                    Tr(if self.choices.encrypt {
                        "installer-summary-encrypted"
                    } else {
                        "installer-summary-not-encrypted"
                    })
                    .get()
                    .to_owned(),
                ),
            ]
            .spacing(ui::TEXT_GAP),
        ]
        .spacing(ui::CONTENT_GAP)
        .into()
    }

    fn installing(&self) -> Element<'_, Message> {
        let palette = color::palette();
        let step = self
            .progress
            .step
            .map(step_key)
            .map(|k| Tr(k).get())
            .unwrap_or_default();
        let mut page = column![
            component::progress_bar(self.progress.overall()),
            text(step).color(palette.text_secondary),
        ]
        .spacing(ui::ROW_GAP);
        if let Some(failure) = &self.progress.failed {
            page = page.push(component::failure(
                failure.sentence(),
                failure.raw.as_deref(),
                self.details,
                Message::Details,
            ));
        }
        page.into()
    }

    /// At the bottom right, as on Windows' first start: « Retour », « Passer » when the step
    /// may be skipped, then the step's own answer.
    /// The last page: the recovery key of an encrypted disk, once, to write down.
    fn done(&self) -> Element<'_, Message> {
        let Some(key) = &self.recovery else {
            return Space::new().into();
        };
        let palette = color::palette();
        let mut lines = column![].spacing(ui::ROW_GAP / 2.0);
        for line in ui::recovery_key_lines(key) {
            lines = lines.push(
                text(line)
                    .font(typography::code())
                    .size(ui::recovery_key_size())
                    .color(palette.text_on_cream),
            );
        }
        container(
            column![
                text(Tr("installer-recovery-title").get()).color(palette.text_on_cream),
                lines,
                text(Tr("installer-recovery-text").get())
                    .size(ui::legend_size())
                    .color(palette.text_on_cream),
            ]
            .spacing(ui::TEXT_GAP),
        )
        .padding(ui::SAYING_PADDING)
        .style(|_| container::Style {
            background: Some(Background::Color(color::palette().cream.into())),
            border: Border::default().rounded(ui::CHOICE_RADIUS),
            ..container::Style::default()
        })
        .into()
    }

    fn buttons(&self) -> Element<'_, Message> {
        let mut buttons = row![Space::new().width(Length::Fill)]
            .spacing(ui::BUTTON_GAP)
            .align_y(Alignment::Center);
        if self.page.back(self.net.link).is_some() {
            buttons = buttons.push(
                component::secondary_button(Tr("installer-back").get(), Some(Message::Back))
                    .width(Length::Fixed(ui::BUTTON_WIDTH)),
            );
        }
        // Offline, while the key carries the system: the network is not needed (ADR 0055 will
        // remove this button).
        if self.page == Page::Network && !self.net.link.online() && !self.network_required {
            buttons = buttons.push(
                component::secondary_button(Tr("installer-skip").get(), Some(Message::Next))
                    .width(Length::Fixed(ui::BUTTON_WIDTH * 1.4)),
            );
            return buttons.into();
        }
        let forward = match self.page {
            // Says what it does: erasing the disk, or the install beside Windows.
            Page::Summary => {
                let label = match self.choices.mode {
                    DiskMode::Erase => "installer-install-erase",
                    DiskMode::Beside | DiskMode::Free => "installer-install",
                };
                let install = component::danger_button(Tr(label).get(), Some(Message::Install));
                return buttons
                    .push(install.width(Length::Fixed(ui::BUTTON_WIDTH * 1.4)))
                    .into();
            }
            Page::Installing if self.progress.failed.is_none() => {
                return buttons.into();
            }
            // Nothing started (the question of the password closed): asked again from here,
            // restarting the machine would be the long way round.
            Page::Installing if self.nothing_started() => {
                component::primary_button(Tr("installer-retry").get(), Some(Message::Install))
            }
            Page::Installing | Page::Done => {
                component::primary_button(Tr("installer-restart").get(), Some(Message::Restart))
            }
            Page::Keyboard => {
                component::primary_button(Tr("installer-yes").get(), Some(Message::Next))
            }
            _ => component::primary_button(
                Tr("installer-next").get(),
                self.can_go_forward().then_some(Message::Next),
            ),
        };
        buttons
            .push(forward.width(Length::Fixed(ui::BUTTON_WIDTH)))
            .into()
    }
}

/// A card of a list of choices: green border and check once chosen.
fn choice<'a>(
    icon: Option<Icon>,
    label: impl text::IntoFragment<'a>,
    detail: Option<String>,
    chosen: bool,
    message: Message,
) -> Element<'a, Message> {
    let palette = color::palette();
    let mut texts = column![text(label).size(ui::choice_title_size())];
    if let Some(detail) = detail {
        texts = texts.push(
            text(detail)
                .size(typography::description_size())
                .color(palette.text_secondary),
        );
    }
    let mark: Element<'a, Message> = if chosen {
        component::icon(Icon::Check, ui::CHOICE_ICON, palette.accent).into()
    } else {
        Space::new().width(ui::CHOICE_ICON).into()
    };
    let mut content = row![].spacing(ui::ROW_GAP).align_y(Alignment::Center);
    if let Some(icon) = icon {
        content = content.push(component::icon(icon, ui::CHOICE_ICON, palette.blue_light));
    }
    let content = content
        .push(container(texts).width(Length::Fill))
        .push(mark);
    let card = button(container(content).center_y(Length::Fill))
        .padding(ui::CHOICE_PADDING)
        .width(Length::Fill)
        .height(Length::Fixed(ui::CHOICE_HEIGHT))
        .on_press(message.clone())
        .style(move |_, status| choice_style(chosen, status));
    // Tab reaches it, Enter or Space chooses it, its ring shows where the focus is; it sinks
    // under a press, as the kit's controls do (lot UX-32c).
    component::pressable(Focusable::new(card, Some(message), ui::CHOICE_RADIUS), true)
}

/// What the focus ring takes around a control.
fn ring_room() -> f32 {
    sherlock_ui::metrics::FOCUS_RING_GAP + sherlock_ui::metrics::FOCUS_RING_WIDTH
}

/// The style of a large choice: green once chosen, veiled on hover.
pub(crate) fn choice_style(chosen: bool, status: button::Status) -> button::Style {
    let palette = color::palette();
    let fill = match (chosen, status) {
        (_, button::Status::Pressed) => palette.pressed,
        (true, _) => palette.accent_soft,
        (false, button::Status::Hovered) => palette.hover,
        _ => palette.card,
    };
    let edge = if chosen {
        palette.accent_border
    } else {
        palette.card_border
    };
    button::Style {
        background: Some(Background::Color(fill.into())),
        text_color: palette.text_primary.into(),
        border: Border::default()
            .rounded(ui::CHOICE_RADIUS)
            .width(1.0)
            .color(edge),
        ..button::Style::default()
    }
}

/// The disk before and after: its partitions as they are, then EFI and SherlockOS alone.
/// A part of the disk's bars: its bytes, its color and its name in the legend.
type Part = (u64, color::Color, String);

/// SherlockOS's place on the disk after the installation, for the bar after.
#[derive(Debug, Clone, Copy)]
enum After<'a> {
    /// The disk erased: EFI and SherlockOS alone.
    Erase,
    /// A system's partition shrunk to the size kept, SherlockOS in what is left free.
    Shrink(&'a (PathBuf, u64)),
    /// The free space taken, nothing shrunk.
    Free,
}

/// The parts of the disk before and after: the shrunk system's partition at the size kept,
/// under the same name as the slider and the warning give its size (`names`, the probe's:
/// « Pop!_OS »), Windows' small partitions under their own.
fn disk_parts(
    disk: &Disk,
    after: After<'_>,
    names: &[(PathBuf, String)],
) -> (Vec<Part>, Vec<Part>) {
    let palette = color::palette();
    let total = disk.bytes.max(1);
    // Each part: its share of the disk, its color, its name and size for the legend.
    let mut parts: Vec<Part> = Vec::new();
    for part in &disk.partitions {
        let named = names.iter().find(|(path, _)| *path == part.path);
        let (fill, name) = match part.kind {
            Kind::Windows => (palette.blue, "Windows".to_owned()),
            Kind::Efi => (palette.blue_dark, "EFI".to_owned()),
            Kind::WindowsSystem => (
                palette.blue_dark,
                Tr("installer-disk-windows-system").get().to_owned(),
            ),
            Kind::Linux => (
                palette.amber,
                part.label.clone().unwrap_or_else(|| "Linux".to_owned()),
            ),
            _ => (palette.divider, Tr("installer-disk-other").get().to_owned()),
        };
        let fill = match (named, part.kind) {
            (Some(_), Kind::Windows | Kind::Linux) => fill,
            (Some(_), _) => palette.amber,
            (None, _) => fill,
        };
        let name = named.map_or(name, |(_, n)| n.clone());
        parts.push((part.bytes, fill, name));
    }
    let used: u64 = parts.iter().map(|(bytes, _, _)| bytes).sum();
    if used < total {
        parts.push((
            total - used,
            palette.divider,
            Tr("installer-disk-free").get().to_owned(),
        ));
    }
    let efi = install_engine::steps::EFI_MIB * 1024 * 1024;
    let after = match after {
        // Beside a system: its partition shrunk, SherlockOS in what is left free.
        After::Shrink((partition, kept)) => {
            let mut after: Vec<Part> = Vec::new();
            for (part, (bytes, fill, name)) in disk.partitions.iter().zip(parts.iter().cloned()) {
                let bytes = if part.path == *partition {
                    *kept
                } else {
                    bytes
                };
                after.push((bytes, fill, name));
            }
            let used: u64 = after.iter().map(|(bytes, _, _)| bytes).sum();
            after.push((
                total.saturating_sub(used),
                palette.accent,
                "SherlockOS".to_owned(),
            ));
            after
        }
        // In the free space: the partitions as they are, the free space SherlockOS's.
        After::Free => {
            let mut after = parts.clone();
            if let Some(free) = after.get_mut(disk.partitions.len()) {
                free.1 = palette.accent;
                free.2 = "SherlockOS".to_owned();
            }
            after
        }
        After::Erase => vec![
            (efi, palette.blue_dark, "EFI".to_owned()),
            (
                total.saturating_sub(efi),
                palette.accent,
                "SherlockOS".to_owned(),
            ),
        ],
    };
    (parts, after)
}

fn before_after<'a>(
    disk: &Disk,
    after: After<'_>,
    names: &[(PathBuf, String)],
) -> Element<'a, Message> {
    let palette = color::palette();
    let total = disk.bytes.max(1);
    let (parts, after) = disk_parts(disk, after, names);
    let bar = |label: &'static str, parts: Vec<(u64, color::Color, String)>| {
        let mut segments = row![].spacing(ui::DISK_BAR_GAP);
        // The legend gathers the parts of one name: Windows' small partitions together.
        let mut legend: Vec<(color::Color, String, u64)> = Vec::new();
        for (bytes, fill, name) in parts {
            let portion = ((bytes as f64 / total as f64) * 1000.0).round().max(4.0) as u16;
            segments = segments.push(
                container(Space::new())
                    .width(Length::FillPortion(portion))
                    .height(Length::Fixed(ui::DISK_BAR_HEIGHT))
                    .style(move |_| container::Style {
                        background: Some(Background::Color(fill.into())),
                        ..container::Style::default()
                    }),
            );
            match legend.iter_mut().find(|(_, n, _)| *n == name) {
                Some(entry) => entry.2 += bytes,
                None => legend.push((fill, name, bytes)),
            }
        }
        let mut keys = row![].spacing(ui::LEGEND_GAP).align_y(Alignment::Center);
        for (fill, name, bytes) in legend {
            let dot = container(Space::new())
                .width(ui::LEGEND_DOT)
                .height(ui::LEGEND_DOT)
                .style(move |_| container::Style {
                    background: Some(Background::Color(fill.into())),
                    border: Border::default().rounded(ui::LEGEND_DOT / 2.0),
                    ..container::Style::default()
                });
            let shown = t!(
                "installer-disk-legend",
                name = name,
                size = texts::size(bytes)
            );
            keys = keys.push(
                row![
                    dot,
                    text(shown)
                        .size(ui::legend_size())
                        .color(palette.text_secondary)
                ]
                .spacing(ui::TEXT_GAP / 2.0)
                .align_y(Alignment::Center),
            );
        }
        column![
            component::section_label(Tr(label).get()),
            container(segments).clip(true).style(|_| container::Style {
                border: Border::default().rounded(ui::DISK_BAR_RADIUS),
                ..container::Style::default()
            }),
            keys,
        ]
        .spacing(ui::TEXT_GAP)
    };
    column![
        bar("installer-disk-before", parts),
        bar("installer-disk-after", after)
    ]
    .spacing(ui::ROW_GAP * 1.5)
    .into()
}

/// « SSD 1TB — 1 To », or the path for a disk without a model.
fn disk_name(disk: &Disk) -> String {
    let model = if disk.model.is_empty() {
        disk.path.display().to_string()
    } else {
        disk.model.clone()
    };
    format!("{model} · {}", texts::size(disk.bytes))
}

fn disk_detail(disk: &Disk) -> String {
    if disk.has_windows() {
        t!("installer-disk-windows")
    } else if disk.is_blank() {
        t!("installer-disk-blank")
    } else if disk.removable {
        t!("installer-disk-removable")
    } else {
        t!("installer-disk-partitions", count = disk.partitions.len())
    }
}

fn keyboard_key(id: &str) -> &'static str {
    match id {
        "us" => "installer-keyboard-us",
        "gb" => "installer-keyboard-gb",
        "de" => "installer-keyboard-de",
        "be" => "installer-keyboard-be",
        "ch-fr" => "installer-keyboard-ch-fr",
        "es" => "installer-keyboard-es",
        "it" => "installer-keyboard-it",
        _ => "installer-keyboard-fr",
    }
}

fn step_key(step: Step) -> &'static str {
    match step {
        Step::Check => "installer-step-check",
        Step::Index => "installer-step-index",
        Step::Shrink => "installer-step-shrink",
        Step::Partition => "installer-step-partition",
        Step::Encrypt => "installer-step-encrypt",
        Step::FormatEfi => "installer-step-format-efi",
        Step::WriteSystem => "installer-step-write-system",
        Step::Identity => "installer-step-identity",
        Step::Mount => "installer-step-mount",
        Step::Configure => "installer-step-configure",
        Step::Account => "installer-step-account",
        Step::Keyring => "installer-step-keyring",
        Step::Drivers => "installer-step-drivers",
        Step::Initramfs => "installer-step-initramfs",
        Step::Bootloader => "installer-step-bootloader",
        Step::Finish => "installer-step-finish",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bar after gives Windows the size the slider and the warning give it: the data
    /// partition's, its small partitions under their own name.
    #[test]
    fn windows_has_one_size_on_the_page() {
        const GIB: u64 = 1 << 30;
        let part = |path: &str, bytes: u64, kind: Kind| install_engine::disks::Partition {
            path: PathBuf::from(path),
            bytes,
            fstype: None,
            label: None,
            kind,
        };
        let disk = Disk {
            path: PathBuf::from("/dev/nvme0n1"),
            model: "SSD".into(),
            bytes: 1000 * GIB,
            removable: false,
            partitions: vec![
                part("/dev/nvme0n1p1", GIB / 10, Kind::Efi),
                part("/dev/nvme0n1p2", GIB / 64, Kind::WindowsSystem),
                part("/dev/nvme0n1p3", 600 * GIB, Kind::Windows),
                part("/dev/nvme0n1p4", GIB, Kind::WindowsSystem),
            ],
        };
        let kept = 500 * GIB;
        let (_, after) = disk_parts(
            &disk,
            After::Shrink(&(PathBuf::from("/dev/nvme0n1p3"), kept)),
            &[],
        );
        let windows: u64 = after
            .iter()
            .filter(|(_, _, name)| name == "Windows")
            .map(|(bytes, _, _)| bytes)
            .sum();
        assert_eq!(windows, kept);
    }

    /// Intel's RAID mode is explained when it hides the NVMe disk, never when that disk shows
    /// (lot S-34).
    #[test]
    fn the_raid_mode_is_explained_when_the_nvme_disk_is_hidden() {
        let disk = |path: &str, removable: bool| Disk {
            path: PathBuf::from(path),
            model: "Disk".into(),
            bytes: 512 << 30,
            removable,
            partitions: Vec::new(),
        };
        let mut installer = Installer::new(Vec::new(), 1 << 30, Link::default());
        let _ = installer.update(Message::Disks(vec![disk("/dev/sdb", true)], true));
        assert!(installer.raid_mode().is_some());
        let _ = installer.update(Message::Disks(vec![disk("/dev/nvme0n1", false)], true));
        assert!(installer.raid_mode().is_none());
        let _ = installer.update(Message::Disks(Vec::new(), false));
        assert!(installer.raid_mode().is_none());
    }

    #[test]
    fn the_progress_grows_with_the_copy() {
        let mut progress = Progress {
            step: Some(Step::Check),
            index: 0,
            count: 12,
            ..Progress::default()
        };
        let start = progress.overall();
        progress.step = Some(Step::WriteSystem);
        progress.index = 5;
        progress.system_at = Some(5);
        let before = progress.overall();
        progress.fraction = 0.5;
        let middle = progress.overall();
        progress.fraction = 1.0;
        let copied = progress.overall();
        progress.step = Some(Step::Configure);
        progress.index = 6;
        progress.fraction = 0.0;
        let after = progress.overall();
        progress.step = Some(Step::Finish);
        progress.index = 11;
        let end = progress.overall();
        assert!(
            start < before && before < middle && middle < copied && copied <= after,
            "{start} {before} {middle} {copied} {after}"
        );
        assert!(after < end && end <= 1.0, "{after} {end}");
        // The system's step is half of the bar.
        assert!((f64::from(copied - before) - 12.0 / 23.0).abs() < 1e-5);
    }

    /// The keyboard follows the language until one is picked (English, then US by default).
    #[test]
    fn the_keyboard_follows_the_language_until_picked() {
        let mut installer = Installer::new(Vec::new(), 0, Link::Offline);
        let _ = installer.update(Message::Language(Language::Fr));
        assert_eq!(installer.choices.keyboard, "fr");
        let _ = installer.update(Message::Language(Language::En));
        assert_eq!(installer.choices.keyboard, "us");
        let _ = installer.update(Message::Keyboard("de"));
        let _ = installer.update(Message::Language(Language::Fr));
        assert_eq!(installer.choices.keyboard, "de");
        // The process's language as it was, the tests' French.
        i18n::set_language(i18n::Language::French);
    }
}
