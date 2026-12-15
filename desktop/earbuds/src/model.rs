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
    fn earbuds_in_the_ears_are_counted() {
        let wear = Wear {
            primary: Placement::InEar,
            secondary: Placement::InCase,
        };
        assert_eq!(wear.in_ears(), 1);
    }
}
