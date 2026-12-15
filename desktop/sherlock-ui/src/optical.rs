//! Optical sizes of application icons (lot D-77).
//!
//! Icons come from every kind of source: SherlockOS's tiles, which fill their canvas; hicolor
//! PNGs and SVGs with a margin of their own, often with a soft shadow; Flatpak exports; Electron
//! applications that ship a round logo or a bare glyph. Drawn in boxes of one size they looked
//! of different sizes in the dock. macOS draws every icon on one grid (the body of a square
//! icon 824 of 1024 pixels) and, since Tahoe, sets an icon that does not follow it on a
//! standard plate.
//!
//! Here each icon is measured once, at `MEASURE_SIDE`, whatever size it is drawn at, so that it
//! keeps one shape and one size while the dock magnifies:
//!
//! 1. its bounds: the pixels of alpha `ALPHA_THRESHOLD` or more (a faint shadow or glow is left
//!    out), the transparent margin cropped;
//! 2. its shape, by its coverage, the share of those bounds that is opaque (alpha-weighted): a
//!    square or a squircle covers `SQUARE_COVERAGE` or more (a rounded square with corners of 22 %
//!    covers 96 %), a disc about 78 % (π/4), down to `ROUND_COVERAGE`; anything less is a glyph;
//! 3. its frame: scaled so that its longest side takes the size of its shape (`SQUARE_SIZE`,
//!    `ROUND_SIZE`, `GLYPH_SIZE` of the box) and centred. A square looks larger than a disc of
//!    the same side, a disc larger than a glyph of the same bounds: each target is a little
//!    larger than the one before, so that they look equal.
//!
//! The icon is then drawn again from its document with that frame: an SVG stays sharp at every
//! size and scale, a PNG is sampled once from its own pixels.

/// Alpha (of 255) from which a pixel counts in an icon's bounds: shadows and glows, fainter,
/// are left out of them (they are still drawn).
pub const ALPHA_THRESHOLD: u8 = 48;
/// Side in pixels at which every icon is measured, whatever size it is drawn at: an icon has
/// one shape and one frame at every size of the magnification.
pub const MEASURE_SIDE: u32 = 128;
/// Coverage from which an icon is a square (a full square, a rounded square, a squircle).
pub const SQUARE_COVERAGE: f32 = 0.85;
/// Coverage from which an icon is round (a disc, an octagon); less is a glyph.
pub const ROUND_COVERAGE: f32 = 0.70;
/// Longest side of a square icon, as a share of its box.
pub const SQUARE_SIZE: f32 = 0.90;
/// Longest side of a round icon, as a share of its box.
pub const ROUND_SIZE: f32 = 0.93;
/// Longest side of a glyph, as a share of its box.
pub const GLYPH_SIZE: f32 = 0.96;
/// The most an icon is enlarged: an icon drawn tiny in a large canvas is not blown up.
pub const MAX_SCALE: f32 = 2.5;

/// The shape of an icon, by its coverage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// A square, rounded or not, a squircle.
    Square,
    /// A disc, or a shape as round.
    Round,
    /// Anything less covered: a glyph, a logo without a background.
    Glyph,
}

impl Shape {
    /// The longest side of an icon of this shape, as a share of its box.
    pub const fn size(self) -> f32 {
        match self {
            Self::Square => SQUARE_SIZE,
            Self::Round => ROUND_SIZE,
            Self::Glyph => GLYPH_SIZE,
        }
    }
}

/// What an icon's pixels show of it: its bounds, as shares of the side of the raster
/// measured, and its coverage.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Optics {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    /// Share of the bounds that is opaque, alpha-weighted: 1 for a full square.
    pub coverage: f32,
}

/// How to draw an icon in its box: `scale` the drawing, then move it by `dx`, `dy` (shares of
/// the box's side).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub scale: f32,
    pub dx: f32,
    pub dy: f32,
}

impl Frame {
    /// The drawing as it is.
    pub const SAME: Self = Self {
        scale: 1.0,
        dx: 0.0,
        dy: 0.0,
    };
}

impl Optics {
    /// Width of the bounds, as a share of the side.
    pub fn width(&self) -> f32 {
        self.right - self.left
    }

    /// Height of the bounds, as a share of the side.
    pub fn height(&self) -> f32 {
        self.bottom - self.top
    }

    /// Its shape, by its coverage.
    pub fn shape(&self) -> Shape {
        if self.coverage >= SQUARE_COVERAGE {
            Shape::Square
        } else if self.coverage >= ROUND_COVERAGE {
            Shape::Round
        } else {
            Shape::Glyph
        }
    }

    /// The frame that gives its longest side the size of its shape, centred in the box.
    pub fn frame(&self) -> Frame {
        let longest = self.width().max(self.height());
        if longest <= 0.0 {
            return Frame::SAME;
        }
        let scale = (self.shape().size() / longest).min(MAX_SCALE);
        let middle = |low: f32, high: f32| 0.5 - scale * (low + high) / 2.0;
        Frame {
            scale,
            dx: middle(self.left, self.right),
            dy: middle(self.top, self.bottom),
        }
    }

    /// Longest side once framed, as a share of the box.
    pub fn framed_size(&self) -> f32 {
        self.width().max(self.height()) * self.frame().scale
    }
}

/// The optics of `pixels`, straight-alpha RGBA `side` by `side`. `None` when no pixel reaches
/// `ALPHA_THRESHOLD`: such an icon is drawn as it is.
pub fn measure(pixels: &[u8], side: u32) -> Option<Optics> {
    let side = side as usize;
    if side == 0 || pixels.len() < side * side * 4 {
        return None;
    }
    let alpha = |x: usize, y: usize| pixels[(y * side + x) * 4 + 3];
    let (mut left, mut top, mut right, mut bottom) = (side, side, 0, 0);
    for y in 0..side {
        for x in 0..side {
            if alpha(x, y) >= ALPHA_THRESHOLD {
                left = left.min(x);
                right = right.max(x + 1);
                top = top.min(y);
                bottom = bottom.max(y + 1);
            }
        }
    }
    if right <= left || bottom <= top {
        return None;
    }
    let mut opaque = 0u64;
    for y in top..bottom {
        for x in left..right {
            opaque += u64::from(alpha(x, y));
        }
    }
    let area = ((right - left) * (bottom - top)) as f32 * 255.0;
    let share = |n: usize| n as f32 / side as f32;
    Some(Optics {
        left: share(left),
        top: share(top),
        right: share(right),
        bottom: share(bottom),
        coverage: opaque as f32 / area,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIDE: u32 = MEASURE_SIDE;

    /// A white icon `SIDE` wide whose alpha at the centre of each pixel is `inside` (0 to 1).
    fn drawn(inside: impl Fn(f32, f32) -> f32) -> Vec<u8> {
        let mut pixels = Vec::with_capacity((SIDE * SIDE * 4) as usize);
        for y in 0..SIDE {
            for x in 0..SIDE {
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                let a = (inside(fx, fy).clamp(0.0, 1.0) * 255.0).round() as u8;
                pixels.extend_from_slice(&[255, 255, 255, a]);
            }
        }
        pixels
    }

    fn square(from: f32, to: f32) -> Vec<u8> {
        drawn(|x, y| f32::from((from..to).contains(&x) && (from..to).contains(&y)))
    }

    fn disc(radius: f32) -> Vec<u8> {
        let c = SIDE as f32 / 2.0;
        drawn(|x, y| f32::from(((x - c).powi(2) + (y - c).powi(2)).sqrt() < radius))
    }

    /// A plus sign: two bars across, a third of the side thick.
    fn glyph() -> Vec<u8> {
        let s = SIDE as f32;
        let bar = |v: f32| (s * 0.4..s * 0.6).contains(&v);
        let span = |v: f32| (s * 0.2..s * 0.8).contains(&v);
        drawn(|x, y| f32::from((bar(x) && span(y)) || (bar(y) && span(x))))
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.015
    }

    #[test]
    fn a_full_square_is_a_square_at_its_size() {
        let optics = measure(&square(0.0, SIDE as f32), SIDE).expect("measured");
        assert_eq!(optics.shape(), Shape::Square);
        assert!(close(optics.coverage, 1.0));
        assert!(close(optics.framed_size(), SQUARE_SIZE));
        let frame = optics.frame();
        assert!(close(frame.dx, (1.0 - SQUARE_SIZE) / 2.0), "{frame:?}");
    }

    #[test]
    fn a_padded_square_is_cropped_to_the_same_size() {
        // The square of a hicolor icon: a quarter of the canvas of margin all around.
        let full = measure(&square(0.0, SIDE as f32), SIDE).expect("measured");
        let padded = measure(&square(32.0, 96.0), SIDE).expect("measured");
        assert_eq!(padded.shape(), Shape::Square);
        assert!(close(padded.left, 0.25) && close(padded.right, 0.75));
        assert!(close(padded.framed_size(), full.framed_size()));
        assert!(close(padded.frame().scale, SQUARE_SIZE / 0.5));
        // Centred: the square's middle at the box's.
        let f = padded.frame();
        assert!(close(f.dx + f.scale * 0.5, 0.5));
    }

    #[test]
    fn a_faint_shadow_is_left_out_of_the_bounds() {
        let shadowed = drawn(|x, y| {
            if (32.0..96.0).contains(&x) && (32.0..96.0).contains(&y) {
                1.0
            } else if (28.0..100.0).contains(&x) && (28.0..108.0).contains(&y) {
                0.12
            } else {
                0.0
            }
        });
        let optics = measure(&shadowed, SIDE).expect("measured");
        assert!(
            close(optics.top, 0.25) && close(optics.bottom, 0.75),
            "{optics:?}"
        );
        assert_eq!(optics.shape(), Shape::Square);
    }

    #[test]
    fn a_circle_is_round_and_a_little_larger_than_a_square() {
        let optics = measure(&disc(40.0), SIDE).expect("measured");
        assert_eq!(optics.shape(), Shape::Round);
        assert!(
            close(optics.coverage, std::f32::consts::FRAC_PI_4),
            "{optics:?}"
        );
        assert!(close(optics.framed_size(), ROUND_SIZE));
        assert!(optics.framed_size() > SQUARE_SIZE);
    }

    #[test]
    fn a_glyph_is_the_largest() {
        let optics = measure(&glyph(), SIDE).expect("measured");
        assert_eq!(optics.shape(), Shape::Glyph);
        // 2 bars of 0.2 by 0.6, minus their crossing, in a 0.6 square: 5/9.
        assert!(close(optics.coverage, 5.0 / 9.0), "{optics:?}");
        assert!(close(optics.framed_size(), GLYPH_SIZE));
        const { assert!(GLYPH_SIZE > ROUND_SIZE && ROUND_SIZE > SQUARE_SIZE) };
    }

    #[test]
    fn a_tiny_drawing_is_not_blown_up() {
        let optics = measure(&square(60.0, 68.0), SIDE).expect("measured");
        assert!(close(optics.frame().scale, MAX_SCALE));
    }

    #[test]
    fn an_empty_icon_is_not_measured() {
        assert_eq!(measure(&drawn(|_, _| 0.05), SIDE), None);
        assert_eq!(measure(&[], SIDE), None);
    }
}
