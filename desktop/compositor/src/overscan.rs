//! Pictures that run off a television or a projector (lot Q-323). A television, and many
//! projectors, crop the borders of what HDMI brings them (overscan): the bar and the dock run off
//! the wall. Nothing to set by the user, as on Windows with an AMD card:
//!
//! - the card is told the picture is a computer's (`content type` = `Graphics`, the HDMI
//!   « IT content » flag), wherever the connector offers it: most televisions and projectors stop
//!   cropping for it;
//! - a television or a projector (`Sink::crops`, from its EDID) is underscanned by the card where
//!   the connector offers it (`underscan`, amdgpu and nouveau): the picture is shrunk by
//!   `AUTO_EDGES` on each side and the borders left black;
//! - only when the connector offers neither, the compositor draws the screen inset by as much;
//! - « Ajuster les bords » on Control Room's « Écrans » page chooses the edges by hand
//!   (`desktop_config::screen_edges`), the card's underscan where it can, the inset elsewhere.

use std::{
    path::PathBuf,
    time::{Duration, SystemTime},
};

use desktop_config::screen_edges;
use smithay::{
    output::Output,
    reexports::calloop::{
        LoopHandle,
        timer::{TimeoutAction, Timer},
    },
};

/// Edges given by the compositor to a television or a projector, in percent of the width and of
/// the height on each side: the cropping of most televisions (« action safe »).
pub const AUTO_EDGES: f64 = 2.5;
/// A television: an EDID with the CEA extension, 32 inches or more.
const TELEVISION_INCHES: f64 = 32.0;

/// What a screen's EDID says of its edges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Sink {
    /// It speaks the CEA-861 extension (HDMI, the televisions' and projectors' formats).
    pub cea: bool,
    /// It probably crops the borders of a computer's picture: a television or a projector that
    /// does not say otherwise.
    pub crops: bool,
}

/// What the connector lets the card change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Offers {
    /// `content type` (HDMI): `Graphics` says the picture is a computer's.
    pub content_type: bool,
    /// `underscan`, `underscan hborder`, `underscan vborder` (amdgpu, nouveau): the card shrinks
    /// the picture inside black borders.
    pub underscan: bool,
}

/// How a screen's edges are made.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Edges {
    /// The whole picture.
    #[default]
    None,
    /// The card shrinks it, `percent` of the width and height on each side.
    Underscan { percent: f64 },
    /// The compositor draws it inset by `percent` on each side.
    Inset { percent: f64 },
}

impl Edges {
    /// Percent on each side.
    pub fn percent(self) -> f64 {
        match self {
            Self::None => 0.0,
            Self::Underscan { percent } | Self::Inset { percent } => percent,
        }
    }
}

/// Length of the base block of an EDID, and of each extension.
const BLOCK: usize = 128;

/// What the EDID `edid` says of the screen's edges. A block whose checksum is wrong is skipped.
pub fn sink(edid: &[u8]) -> Sink {
    let valid = |block: &[u8]| block.iter().fold(0u8, |s, b| s.wrapping_add(*b)) == 0;
    let Some(base) = edid.get(..BLOCK).filter(|b| valid(b)) else {
        return Sink::default();
    };
    // Its size in centimetres; both 0: a projector, or a size it does not know.
    let (width, height) = (f64::from(base[21]), f64::from(base[22]));
    let no_size = base[21] == 0 && base[22] == 0;
    let inches = (width * width + height * height).sqrt() / 2.54;
    let extensions = usize::from(base[126]).min(7);
    let mut cea = None;
    for k in 1..=extensions {
        let Some(block) = edid.get(k * BLOCK..(k + 1) * BLOCK) else {
            break;
        };
        if block[0] == 0x02 && valid(block) {
            cea = Some(block);
            break;
        }
    }
    let Some(cea) = cea else {
        return Sink::default();
    };
    // Byte 3, bit 7: it shows a computer's formats whole by default.
    let underscans = cea[3] & 0x80 != 0;
    let it = video_capability(cea).map(|byte| (byte >> 2) & 0b11);
    let crops = match it {
        // Its video capability block: always cropped; always whole, or as the card says.
        Some(1) => true,
        Some(2 | 3) => false,
        _ => !underscans && (no_size || inches >= TELEVISION_INCHES),
    };
    Sink { cea: true, crops }
}

/// The payload byte of the video capability data block of the CEA extension `cea`, if it has
/// one: its data blocks run from byte 4 to the offset in byte 2.
fn video_capability(cea: &[u8]) -> Option<u8> {
    let end = usize::from(cea[2]).clamp(4, BLOCK - 1);
    let mut at = 4;
    while at < end {
        let header = cea[at];
        let (tag, length) = (header >> 5, usize::from(header & 0x1f));
        // An extended block (tag 7) whose extended tag is 0: the video capability block.
        if tag == 7 && length >= 2 && at + 2 < end && cea[at + 1] == 0 {
            return Some(cea[at + 2]);
        }
        at += 1 + length;
    }
    None
}

/// How the edges of a screen are made: as chosen by hand (`chosen`, percent per side), else
/// `AUTO_EDGES` for a television or a projector when the card can underscan it, or when it cannot
/// even say the picture is a computer's; the card's underscan where it can, the compositor's
/// inset elsewhere.
pub fn plan(sink: Sink, offers: Offers, chosen: Option<f64>) -> Edges {
    let percent = match chosen {
        Some(percent) => percent,
        None if sink.crops && (offers.underscan || !offers.content_type) => AUTO_EDGES,
        None => 0.0,
    };
    match (percent > 0.0, offers.underscan) {
        (false, _) => Edges::None,
        (true, true) => Edges::Underscan { percent },
        (true, false) => Edges::Inset { percent },
    }
}

/// The card's underscan borders for `percent` on each side of a picture of `pixels`: both sides'
/// together, in pixels, as amdgpu takes them, within `max`.
pub fn borders(pixels: (i32, i32), percent: f64, max: u64) -> (u64, u64) {
    let side = |length: i32| {
        let total = (f64::from(length.max(0)) * percent * 2.0 / 100.0).round() as u64;
        total.min(max)
    };
    (side(pixels.0), side(pixels.1))
}

/// Changes the card's underscan of a screen of the real session, `percent` on each side, 0 for
/// none.
pub type Driver = Box<dyn FnMut(&Output, f64) -> Result<(), String>>;

/// How often `screen-edges.conf` is looked at: Control Room's slider shows at once.
const RELOAD_EVERY: Duration = Duration::from_millis(500);

/// The edges chosen by hand, and those made for each screen.
#[derive(Default)]
pub struct ScreenEdges {
    file: Option<PathBuf>,
    stamp: Option<(SystemTime, u64)>,
    chosen: screen_edges::Config,
    driver: Option<Driver>,
    /// The edges made for each screen, as last applied.
    made: Vec<(Output, Edges)>,
}

impl ScreenEdges {
    /// Reads the file again if it changed since; whether it did.
    fn check(&mut self) -> bool {
        let stamp = self.file.as_deref().and_then(|file| {
            let meta = std::fs::metadata(file).ok()?;
            Some((meta.modified().ok()?, meta.len()))
        });
        if stamp == self.stamp {
            return false;
        }
        self.stamp = stamp;
        self.chosen = match self.file.as_deref() {
            Some(file) => match screen_edges::Config::read(file) {
                Ok((chosen, problems)) => {
                    for problem in problems {
                        tracing::warn!("{}: {problem}", file.display());
                    }
                    chosen
                }
                Err(err) => {
                    tracing::warn!("screen edges: {err}");
                    screen_edges::Config::default()
                }
            },
            None => screen_edges::Config::default(),
        };
        true
    }
}

impl crate::State {
    /// The real session underscans through `driver`.
    pub fn set_edges_driver(&mut self, driver: Driver) {
        self.screen_edges.driver = Some(driver);
    }

    /// Reads the edges chosen in `file` (`screen-edges.conf`), then looks at it again every
    /// `RELOAD_EVERY`, applying a change to every screen at once.
    pub fn watch_screen_edges(
        &mut self,
        handle: &LoopHandle<'static, crate::State>,
        file: Option<PathBuf>,
    ) {
        self.screen_edges.file = file;
        self.reload_screen_edges();
        let inserted = handle.insert_source(Timer::from_duration(RELOAD_EVERY), |_, _, state| {
            state.reload_screen_edges();
            TimeoutAction::ToDuration(RELOAD_EVERY)
        });
        if let Err(err) = inserted {
            tracing::warn!("screen edges: {}", err.error);
        }
    }

    /// Reads `screen-edges.conf` again if it changed, and applies it to every screen.
    pub fn reload_screen_edges(&mut self) {
        if !self.screen_edges.check() {
            return;
        }
        let outputs: Vec<Output> = self.heads().iter().map(|(s, _)| s.output.clone()).collect();
        for output in outputs {
            self.apply_screen_edges(&output);
        }
    }

    /// What `output`'s EDID and connector say of its edges (lot Q-323); the tests' virtual
    /// screens are given them here.
    pub fn set_screen_sink(&mut self, output: &Output, sink: Sink, offers: Offers) {
        if let Some(screen) = self.screens.iter_mut().find(|s| s.output == *output) {
            screen.details.sink = sink;
            screen.details.offers = offers;
        }
        self.apply_screen_edges(output);
    }

    /// Makes `output`'s edges (`plan`): the card's underscan, later, out of the backend's way;
    /// the compositor's inset at once.
    pub fn apply_screen_edges(&mut self, output: &Output) {
        let Some((screen, _)) = self.heads().into_iter().find(|(s, _)| s.output == *output) else {
            return;
        };
        let details = &screen.details;
        let chosen = self.screen_edges.chosen.get(&details.identity);
        let edges = plan(details.sink, details.offers, chosen);
        let before = self
            .screen_edges
            .made
            .iter()
            .find(|(o, _)| o == output)
            .map(|(_, e)| *e);
        if before == Some(edges) {
            return;
        }
        tracing::info!(screen = output.name(), ?edges, ?chosen, "screen edges");
        self.screen_edges.made.retain(|(o, _)| o != output);
        self.screen_edges.made.push((output.clone(), edges));
        let was_underscan = matches!(before, Some(Edges::Underscan { .. }));
        let underscan = match edges {
            Edges::Underscan { percent } => Some(percent),
            _ if was_underscan => Some(0.0),
            _ => None,
        };
        if let Some(percent) = underscan
            && self.screen_edges.driver.is_some()
        {
            let output = output.clone();
            self.loop_handle.insert_idle(move |state| {
                if let Some(driver) = state.screen_edges.driver.as_mut()
                    && let Err(err) = driver(&output, percent)
                {
                    tracing::warn!(screen = output.name(), "underscan: {err}");
                }
            });
        }
        self.queue_redraw();
    }

    /// `output` changed its mode: the card's underscan, counted in pixels, is made again.
    pub(crate) fn screen_mode_changed(&mut self, output: &Output) {
        if matches!(self.screen_edges_of(output), Edges::Underscan { .. }) {
            self.screen_edges.made.retain(|(o, _)| o != output);
            self.apply_screen_edges(output);
        }
    }

    /// The compositor's inset of `output`, percent on each side.
    pub fn screen_inset(&self, output: &Output) -> f64 {
        self.screen_edges
            .made
            .iter()
            .find(|(o, _)| o == output)
            .map_or(0.0, |(_, edges)| match edges {
                Edges::Inset { percent } => *percent,
                _ => 0.0,
            })
    }

    /// The edges made for `output`.
    pub fn screen_edges_of(&self, output: &Output) -> Edges {
        self.screen_edges
            .made
            .iter()
            .find(|(o, _)| o == output)
            .map_or(Edges::None, |(_, e)| *e)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A made-up EDID of `size` centimetres, with a CEA extension when `cea` gives its byte 3
    /// and, maybe, the IT bits of a video capability block.
    pub(crate) fn edid(size: (u8, u8), cea: Option<(u8, Option<u8>)>) -> Vec<u8> {
        let mut base = vec![0u8; BLOCK];
        base[..8].copy_from_slice(&[0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0]);
        (base[21], base[22]) = size;
        base[126] = u8::from(cea.is_some());
        let sum = |b: &[u8]| 0u8.wrapping_sub(b[..127].iter().fold(0u8, |s, x| s.wrapping_add(*x)));
        base[127] = sum(&base);
        let Some((flags, it)) = cea else {
            return base;
        };
        let mut ext = vec![0u8; BLOCK];
        ext[0] = 0x02;
        ext[1] = 3;
        ext[3] = flags;
        let mut at = 4;
        // A video data block of one format first (1080p), as real screens have.
        ext[at..at + 2].copy_from_slice(&[(2 << 5) | 1, 16]);
        at += 2;
        if let Some(it) = it {
            ext[at..at + 3].copy_from_slice(&[(7 << 5) | 2, 0, (it & 0b11) << 2 | 0b01]);
            at += 3;
        }
        ext[2] = at as u8;
        ext[127] = sum(&ext);
        base.extend(ext);
        base
    }

    #[test]
    fn a_projector_or_a_television_crops_a_monitor_does_not() {
        // A projector: no size, HDMI, nothing said of the edges.
        assert!(sink(&edid((0, 0), Some((0x70, None)))).crops);
        // A television of 55 inches.
        assert!(sink(&edid((121, 68), Some((0x70, None)))).crops);
        // A monitor of 24 inches with HDMI: whole.
        assert!(!sink(&edid((53, 30), Some((0x70, None)))).crops);
        // A projector that shows computers' formats whole by default (byte 3, bit 7).
        assert!(!sink(&edid((0, 0), Some((0xf0, None)))).crops);
        // Its video capability block decides: always cropped, always whole, as the card says.
        assert!(sink(&edid((53, 30), Some((0x70, Some(1))))).crops);
        assert!(!sink(&edid((0, 0), Some((0x70, Some(2))))).crops);
        assert!(!sink(&edid((121, 68), Some((0x70, Some(3))))).crops);
        // No CEA extension (DVI, VGA through an adapter): never.
        assert_eq!(sink(&edid((0, 0), None)), Sink::default());
        // A damaged EDID: nothing.
        let mut bad = edid((0, 0), Some((0x70, None)));
        bad[30] ^= 1;
        assert_eq!(sink(&bad), Sink::default());
        assert_eq!(sink(&[]), Sink::default());
    }

    #[test]
    fn the_edges_go_to_the_card_else_to_the_compositor() {
        let projector = Sink {
            cea: true,
            crops: true,
        };
        let monitor = Sink {
            cea: true,
            crops: false,
        };
        let amdgpu = Offers {
            content_type: true,
            underscan: true,
        };
        let intel = Offers {
            content_type: true,
            underscan: false,
        };
        let nothing = Offers::default();
        // amdgpu: the card underscans a projector.
        assert_eq!(
            plan(projector, amdgpu, None),
            Edges::Underscan {
                percent: AUTO_EDGES
            }
        );
        // `content type` alone: the projector is told, nothing more.
        assert_eq!(plan(projector, intel, None), Edges::None);
        // Neither (NVIDIA's driver): the compositor's inset.
        assert_eq!(
            plan(projector, nothing, None),
            Edges::Inset {
                percent: AUTO_EDGES
            }
        );
        // A monitor: never by itself.
        assert_eq!(plan(monitor, amdgpu, None), Edges::None);
        assert_eq!(plan(monitor, nothing, None), Edges::None);
        // By hand: as chosen, 0 included.
        assert_eq!(plan(projector, amdgpu, Some(0.0)), Edges::None);
        assert_eq!(
            plan(monitor, intel, Some(4.0)),
            Edges::Inset { percent: 4.0 }
        );
        assert_eq!(
            plan(monitor, amdgpu, Some(4.0)),
            Edges::Underscan { percent: 4.0 }
        );
    }

    #[test]
    fn the_borders_are_both_sides_in_pixels_within_the_cards_range() {
        // The classroom's projector: 2.5 % on each side of 1024 × 768.
        assert_eq!(borders((1024, 768), 2.5, 128), (51, 38));
        assert_eq!(borders((1920, 1080), 2.5, 128), (96, 54));
        assert_eq!(borders((3840, 2160), 2.5, 128), (128, 108));
        assert_eq!(borders((1024, 768), 0.0, 128), (0, 0));
    }
}
