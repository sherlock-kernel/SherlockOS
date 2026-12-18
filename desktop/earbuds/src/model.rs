//! The shared model of a pair of earbuds (ADR 0073): every family turns what its device says into
//! this, and the bar and Control Room show only this. A part the device did not report is `None`,
//! never a made-up value.

/// The charge of one part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    /// 0 to 100.
    pub level: u8,
    pub charging: bool,
}

impl Battery {
    /// A battery from a level that may come from far away: above 100 is no level at all.
    pub fn new(level: u8, charging: bool) -> Option<Self> {
        (level <= 100).then_some(Self { level, charging })
    }
}

/// The batteries of a pair: the left and right earbuds and the case, or the single one of a
/// headset. A part out of reach (an earbud in the closed case, a case not reported) is `None`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Batteries {
    pub left: Option<Battery>,
    pub right: Option<Battery>,
    pub case: Option<Battery>,
    /// A headset's own battery (one part only).
    pub single: Option<Battery>,
}

impl Batteries {
    pub fn is_empty(&self) -> bool {
        self.left.is_none() && self.right.is_none() && self.case.is_none() && self.single.is_none()
    }

    /// The parts whose battery is known, by name (`left`, `right`, `case`, `single`), in the
    /// order they show.
    pub fn known(&self) -> impl Iterator<Item = (&'static str, Battery)> {
        [
            ("left", self.left),
            ("right", self.right),
            ("case", self.case),
            ("single", self.single),
        ]
        .into_iter()
        .filter_map(|(part, battery)| battery.map(|b| (part, b)))
    }

    /// The lowest level among the parts worn (left, right or the headset): what one number says
    /// of the pair, as BlueZ's `Battery1` would.
    pub fn lowest(&self) -> Option<u8> {
        [self.left, self.right, self.single]
            .into_iter()
            .flatten()
            .map(|b| b.level)
            .min()
    }
}

/// A listening mode, in the order the interface shows them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Mode {
    /// « Désactivé ».
    Off,
    /// « Réduction de bruit ».
    NoiseCancellation,
    /// « Transparence ».
    Transparency,
    /// « Adaptatif ».
    Adaptive,
}

impl Mode {
    pub const ALL: [Mode; 4] = [
        Mode::Off,
        Mode::NoiseCancellation,
        Mode::Transparency,
        Mode::Adaptive,
    ];

    /// The word that names it on the session bus and in tests.
    pub fn id(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::NoiseCancellation => "noise-cancellation",
            Self::Transparency => "transparency",
            Self::Adaptive => "adaptive",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.id() == id)
    }
}

/// Where an earbud is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    InEar,
    OutOfEar,
    InCase,
}

/// Where both earbuds are. AirPods say it of the primary earbud (the one whose microphone is
/// used) and the secondary; which one is left comes from the order of their battery report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wear {
    pub primary: Placement,
    pub secondary: Placement,
}

impl Wear {
    /// How many earbuds are in an ear.
    pub fn in_ears(&self) -> u8 {
        u8::from(self.primary == Placement::InEar) + u8::from(self.secondary == Placement::InEar)
    }
}

/// A step of the presses' timing (lot PH-04d), AirPods' own scale of three: for the press speed
/// « Par défaut », « Lente », « La plus lente »; for the hold duration « Par défaut », « Plus
/// courte », « La plus courte ».
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Step {
    Default,
    /// Slower presses, or a shorter hold.
    More,
    /// The slowest presses, or the shortest hold.
    Most,
}

impl Step {
    pub const ALL: [Step; 3] = [Step::Default, Step::More, Step::Most];

    /// `0`, `1`, `2`: its value in AAP's frame and on the session bus.
    pub fn value(self) -> u8 {
        match self {
            Self::Default => 0,
            Self::More => 1,
            Self::Most => 2,
        }
    }

    pub fn of(value: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.value() == value)
    }
}

/// What a long press of a stem does on one side (lot PH-04d).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HoldAction {
    /// Goes through the listening modes of `Settings::long_press`.
    NoiseControl,
    Siri,
}

/// A set of listening modes: those a long press goes through (lot PH-04d). Its bits are AAP's:
/// `0x01` off, `0x02` noise cancellation, `0x04` transparency, `0x08` adaptive.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct ModeSet(u8);

impl ModeSet {
    /// Every bit a set may hold.
    pub const BITS: u8 = 0x0F;

    fn bit(mode: Mode) -> u8 {
        match mode {
            Mode::Off => 0x01,
            Mode::NoiseCancellation => 0x02,
            Mode::Transparency => 0x04,
            Mode::Adaptive => 0x08,
        }
    }

    pub fn of(modes: &[Mode]) -> Self {
        Self(modes.iter().fold(0, |bits, m| bits | Self::bit(*m)))
    }

    /// A set from its bits; `None` with a bit outside `BITS`.
    pub fn from_bits(bits: u8) -> Option<Self> {
        (bits & !Self::BITS == 0).then_some(Self(bits))
    }

    pub fn bits(self) -> u8 {
        self.0
    }

    pub fn contains(self, mode: Mode) -> bool {
        self.0 & Self::bit(mode) != 0
    }

    /// The same set with `mode` in it (`on`) or out of it.
    #[must_use]
    pub fn with(self, mode: Mode, on: bool) -> Self {
        match on {
            true => Self(self.0 | Self::bit(mode)),
            false => Self(self.0 & !Self::bit(mode)),
        }
    }

    pub fn len(self) -> usize {
        self.0.count_ones() as usize
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Its modes, in `Mode::ALL`'s order.
    pub fn modes(self) -> Vec<Mode> {
        Mode::ALL
            .into_iter()
            .filter(|m| self.contains(*m))
            .collect()
    }
}

/// AirPods' own settings (lot PH-04d), each `None` until the earbuds reported it or the
/// computer set it: never a made-up value.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Settings {
    /// Automatic ear detection: the sound goes to the earbuds only while they are worn.
    pub ear_detection: Option<bool>,
    /// Conversation awareness (AirPods Pro 2, AirPods 4 with noise cancellation): the sound
    /// lowers while the wearer speaks.
    pub conversation_awareness: Option<bool>,
    /// How slow a double or triple press may be.
    pub press_speed: Option<Step>,
    /// How long a press must be held to count as a long one.
    pub hold_duration: Option<Step>,
    /// The listening modes a long press goes through.
    pub long_press: Option<ModeSet>,
    /// What a long press does on the left and on the right earbud.
    pub hold_actions: Option<(HoldAction, HoldAction)>,
}

/// One setting, as it is asked or reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Setting {
    EarDetection(bool),
    ConversationAwareness(bool),
    PressSpeed(Step),
    HoldDuration(Step),
    LongPress(ModeSet),
    HoldActions { left: HoldAction, right: HoldAction },
}

impl Settings {
    /// Takes `setting` as the current value; says whether it changed anything.
    pub fn apply(&mut self, setting: Setting) -> bool {
        let before = *self;
        match setting {
            Setting::EarDetection(on) => self.ear_detection = Some(on),
            Setting::ConversationAwareness(on) => self.conversation_awareness = Some(on),
            Setting::PressSpeed(step) => self.press_speed = Some(step),
            Setting::HoldDuration(step) => self.hold_duration = Some(step),
            Setting::LongPress(modes) => self.long_press = Some(modes),
            Setting::HoldActions { left, right } => self.hold_actions = Some((left, right)),
        }
        before != *self
    }

    /// Whether nothing is known.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// Everything known of one device.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    pub batteries: Batteries,
    /// The modes the device offers, in `Mode::ALL`'s order; empty when it has none, or has not
    /// reported one yet (ADR 0073: a mode is shown only once the device reported one).
    pub modes: Vec<Mode>,
    /// The mode the device last confirmed.
    pub mode: Option<Mode>,
    pub wear: Option<Wear>,
    /// AirPods' own settings (lot PH-04d); published apart from the entry (`bus::Settings`).
    pub settings: Settings,
}

impl State {
    /// Takes a mode the device confirmed: it becomes the current one, and one of the modes
    /// offered from then on.
    pub fn confirm_mode(&mut self, mode: Mode, offered: &[Mode]) {
        self.mode = Some(mode);
        for m in offered.iter().copied().chain([mode]) {
            if !self.modes.contains(&m) {
                self.modes.push(m);
            }
        }
        self.modes.sort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_above_100_is_no_level() {
        assert_eq!(Battery::new(100, true).map(|b| b.level), Some(100));
        assert_eq!(Battery::new(101, false), None);
        assert_eq!(Battery::new(255, false), None);
    }

    #[test]
    fn the_lowest_worn_part_speaks_for_the_pair() {
        let batteries = Batteries {
            left: Battery::new(80, false),
            right: Battery::new(60, false),
            case: Battery::new(10, true),
            single: None,
        };
        assert_eq!(batteries.lowest(), Some(60));
        assert_eq!(Batteries::default().lowest(), None);
        assert!(Batteries::default().is_empty());
    }

    #[test]
    fn a_confirmed_mode_is_offered_from_then_on() {
        let mut state = State::default();
        let basic = [Mode::Off, Mode::NoiseCancellation, Mode::Transparency];
        state.confirm_mode(Mode::Transparency, &basic);
        assert_eq!(state.modes, basic.to_vec());
        state.confirm_mode(Mode::Adaptive, &basic);
        assert_eq!(state.modes, Mode::ALL.to_vec());
        assert_eq!(state.mode, Some(Mode::Adaptive));
    }

    #[test]
    fn modes_go_and_come_back_by_their_word() {
        for mode in Mode::ALL {
            assert_eq!(Mode::from_id(mode.id()), Some(mode));
        }
        assert_eq!(Mode::from_id("loud"), None);
    }

    #[test]
    fn a_set_of_modes_keeps_aaps_bits() {
        let set = ModeSet::of(&[Mode::Off, Mode::NoiseCancellation, Mode::Adaptive]);
        assert_eq!(set.bits(), 0x0B);
        assert_eq!(set.len(), 3);
        assert!(!set.contains(Mode::Transparency));
        assert_eq!(set.with(Mode::Off, false).bits(), 0x0A);
        assert_eq!(set.with(Mode::Transparency, true).bits(), 0x0F);
        assert_eq!(
            set.modes(),
            vec![Mode::Off, Mode::NoiseCancellation, Mode::Adaptive]
        );
        assert_eq!(ModeSet::from_bits(0x0F), Some(ModeSet(0x0F)));
        assert_eq!(ModeSet::from_bits(0x10), None);
        for step in Step::ALL {
            assert_eq!(Step::of(step.value()), Some(step));
        }
        assert_eq!(Step::of(3), None);
    }

    #[test]
    fn a_setting_applied_says_whether_it_changed() {
        let mut settings = Settings::default();
        assert!(settings.is_empty());
        assert!(settings.apply(Setting::EarDetection(false)));
        assert!(!settings.apply(Setting::EarDetection(false)));
        assert!(settings.apply(Setting::HoldActions {
            left: HoldAction::Siri,
            right: HoldAction::NoiseControl,
        }));
        assert_eq!(settings.ear_detection, Some(false));
        assert_eq!(
            settings.hold_actions,
            Some((HoldAction::Siri, HoldAction::NoiseControl))
        );
        assert_eq!(settings.press_speed, None);
    }

    #[test]
    fn earbuds_in_the_ears_are_counted() {
        let wear = Wear {
            primary: Placement::InEar,
            secondary: Placement::InCase,
        };
        assert_eq!(wear.in_ears(), 1);
    }
}
