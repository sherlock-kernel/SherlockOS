//! Steam's buttons, found in what its windows draw and pressed with the X server's own pointer
//! (issue #913). Measured on Steam's real client (Chromium 126, its web interface in English):
//!
//! - Its install dialog takes no Return: no button of it has the focus, so the key goes nowhere.
//! - While its library window exists (hidden or not), `steam://install/<appid>` draws the dialog
//!   inside that window, as a modal: no window titled `Install` maps then.
//! - A window kept out of the space is still mapped for the X server and drawn: `GetImage` reads
//!   it, and an XTEST motion then a click at a button's place presses that button.
//!
//! Steam's primary button (« Install », « Resume ») is drawn with a gradient from left to right,
//! from about (57, 153, 236) to (35, 94, 207), lighter under the pointer (70, 189, 254) to
//! (49, 130, 225); its secondary button (« Cancel ») is a flat grey, about (61, 68, 80). A plain
//! blue area, such as the library chosen in the dialog, has no gradient: it is no button. The
//! button is found by its colours and its shape, whatever its text and its place: another
//! language, another size of window or another scale of Steam find it the same.

/// An image of a window as `GetImage` gives it at depth 24 or 32: four bytes a pixel, blue,
/// green, red, then one ignored.
#[derive(Debug, Clone, Copy)]
pub struct Image<'a> {
    pub data: &'a [u8],
    pub width: usize,
    pub height: usize,
    /// Bytes from one row to the next.
    pub stride: usize,
}

impl Image<'_> {
    fn rgb(&self, x: usize, y: usize) -> (u8, u8, u8) {
        let i = y * self.stride + x * 4;
        match self.data.get(i..i + 3) {
            Some(&[b, g, r]) => (r, g, b),
            _ => (0, 0, 0),
        }
    }
}

/// A primary button of Steam, in the window's coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Button {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    /// A secondary button stands right of it, on the same rows: a dialog's « Install » and
    /// « Cancel ».
    pub beside: bool,
}

impl Button {
    pub fn center(&self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
}

/// The narrowest and the lowest of a button, and the highest.
const MIN_WIDTH: usize = 60;
const MIN_HEIGHT: usize = 18;
const MAX_HEIGHT: usize = 90;

/// How much the green falls at least from the left to the right of a primary button.
const MIN_FALL: i32 = 12;

/// The farthest a secondary button stands from the primary one.
const MAX_GAP: usize = 48;

/// Rows and columns kept off the edges of a button: its rounded corners.
const INSET: usize = 3;

/// A pixel of Steam's primary button, normal or under the pointer.
fn primary(r: u8, g: u8, b: u8) -> bool {
    let (r, g, b) = (i32::from(r), i32::from(g), i32::from(b));
    b >= 190 && r <= 90 && (80..=205).contains(&g) && g >= r + 40 && b >= g + 25
}

/// A pixel of Steam's secondary button: a blue-tinted grey.
fn secondary(r: u8, g: u8, b: u8) -> bool {
    let (r, g, b) = (i32::from(r), i32::from(g), i32::from(b));
    (45..=130).contains(&r) && g >= r && g - r <= 20 && b >= g && b - g <= 25 && b - r >= 8
}

/// The primary buttons drawn in `image`, from the top.
pub fn buttons(image: &Image) -> Vec<Button> {
    let mut found: Vec<Button> = Vec::new();
    let inside = |found: &[Button], x: usize, y: usize| {
        found.iter().any(|b| {
            let (x, y) = (x as i32, y as i32);
            x >= b.x && x < b.x + b.w && y >= b.y && y < b.y + b.h
        })
    };
    for y in 0..image.height {
        let mut x = 0;
        while x < image.width {
            let (r, g, b) = image.rgb(x, y);
            if !primary(r, g, b) || inside(&found, x, y) {
                x += 1;
                continue;
            }
            let start = x;
            while x < image.width && {
                let (r, g, b) = image.rgb(x, y);
                primary(r, g, b)
            } {
                x += 1;
            }
            if let Some(button) = button_at(image, start, x, y) {
                found.push(button);
            }
        }
    }
    found
}

/// The button whose top row runs from `left` to `right` (excluded) on row `top`, if it is one.
fn button_at(image: &Image, left: usize, right: usize, top: usize) -> Option<Button> {
    let width = right - left;
    if width < MIN_WIDTH {
        return None;
    }
    // A gradient: the green falls from left to right.
    let green = |x| i32::from(image.rgb(x, top).1);
    if green(left + 1) - green(right - 2) < MIN_FALL {
        return None;
    }
    // As high as both its edges stay of its colour (its text never reaches them).
    let solid = |x: usize, y: usize| {
        let (r, g, b) = image.rgb(x, y);
        primary(r, g, b)
    };
    let (edge_left, edge_right) = (
        left + INSET.min(width / 4),
        right - 1 - INSET.min(width / 4),
    );
    let mut bottom = top;
    while bottom + 1 < image.height && solid(edge_left, bottom + 1) && solid(edge_right, bottom + 1)
    {
        bottom += 1;
    }
    let height = bottom - top + 1;
    if !(MIN_HEIGHT..=MAX_HEIGHT).contains(&height) || width < height * 2 {
        return None;
    }
    // A secondary button right of it, on a row near its top and one near its bottom.
    let beside = [top + INSET, bottom.saturating_sub(INSET)]
        .into_iter()
        .all(|y| secondary_run(image, right, y));
    Some(Button {
        x: left as i32,
        y: top as i32,
        w: width as i32,
        h: height as i32,
        beside,
    })
}

/// Whether a secondary button starts less than `MAX_GAP` right of `from` on row `y`.
fn secondary_run(image: &Image, from: usize, y: usize) -> bool {
    let is = |x: usize| {
        let (r, g, b) = image.rgb(x, y);
        secondary(r, g, b)
    };
    let end = (from + MAX_GAP).min(image.width);
    let Some(start) = (from..end).find(|&x| is(x)) else {
        return false;
    };
    let run = (start..image.width).take_while(|&x| is(x)).count();
    run >= MIN_WIDTH
}

/// What a request asks to press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wanted {
    /// The install dialog's primary button, which has a secondary one beside it.
    Dialog,
    /// The primary button of a game's page (« Resume »), or a dialog it opened.
    Page,
}

/// The button to press for `wanted` among `found`: the dialog's lowest pair, else for a page
/// its first primary button tall enough to be its main one.
pub fn pick(found: &[Button], wanted: Wanted) -> Option<Button> {
    let dialog = found
        .iter()
        .filter(|b| b.beside)
        .max_by_key(|b| b.y)
        .copied();
    match wanted {
        Wanted::Dialog => dialog,
        Wanted::Page => dialog.or_else(|| found.iter().find(|b| b.h >= 30).copied()),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A window of `size` filled with `background`, drawn with `paint` (BGRX bytes).
    pub(crate) struct Canvas {
        pub data: Vec<u8>,
        pub width: usize,
        pub height: usize,
    }

    impl Canvas {
        pub fn new(width: usize, height: usize, background: (u8, u8, u8)) -> Self {
            let mut canvas = Self {
                data: vec![0; width * height * 4],
                width,
                height,
            };
            canvas.fill(0, 0, width, height, |_| background);
            canvas
        }

        /// Fills a rectangle, the colour given by the column inside it.
        pub fn fill(
            &mut self,
            x: usize,
            y: usize,
            w: usize,
            h: usize,
            colour: impl Fn(usize) -> (u8, u8, u8),
        ) {
            for row in y..(y + h).min(self.height) {
                for column in x..(x + w).min(self.width) {
                    let (r, g, b) = colour(column - x);
                    let i = (row * self.width + column) * 4;
                    self.data[i..i + 4].copy_from_slice(&[b, g, r, 255]);
                }
            }
        }

        pub fn image(&self) -> Image<'_> {
            Image {
                data: &self.data,
                width: self.width,
                height: self.height,
                stride: self.width * 4,
            }
        }
    }

    /// Steam's primary gradient across `w` columns, normal or under the pointer.
    pub(crate) fn gradient(w: usize, hover: bool) -> impl Fn(usize) -> (u8, u8, u8) {
        let (from, to) = if hover {
            ((70.0, 189.0, 254.0), (49.0, 130.0, 225.0))
        } else {
            ((57.0, 153.0, 236.0), (35.0, 94.0, 207.0))
        };
        move |x| {
            let t = x as f32 / w.max(2) as f32;
            let mix = |a: f32, b: f32| (a + (b - a) * t).round() as u8;
            (mix(from.0, to.0), mix(from.1, to.1), mix(from.2, to.2))
        }
    }

    pub(crate) const DIALOG: (u8, u8, u8) = (37, 40, 46);
    pub(crate) const CANCEL: (u8, u8, u8) = (61, 68, 80);

    /// The dialog as measured on Steam's library window (1280 × 800): « Install » at
    /// 476..676 × 567..599, « Cancel » at 690..890, white text in both, a chosen library above
    /// in a flat blue.
    fn steam_dialog(hover: bool) -> Canvas {
        let mut canvas = Canvas::new(1280, 800, (7, 8, 9));
        canvas.fill(366, 177, 548, 448, |_| DIALOG);
        canvas.fill(390, 403, 500, 46, |_| (26, 159, 255));
        canvas.fill(476, 567, 200, 32, gradient(200, hover));
        canvas.fill(690, 567, 200, 32, |_| CANCEL);
        // The texts.
        canvas.fill(555, 577, 42, 12, |_| (255, 255, 255));
        canvas.fill(765, 577, 50, 12, |_| (220, 222, 225));
        canvas
    }

    #[test]
    fn the_install_button_is_found_by_its_colours_and_its_neighbour() {
        for hover in [false, true] {
            let canvas = steam_dialog(hover);
            let found = buttons(&canvas.image());
            let install = pick(&found, Wanted::Dialog).expect("the install button");
            assert_eq!(
                (install.x, install.y, install.w, install.h),
                (476, 567, 200, 32)
            );
            assert!(install.beside);
            assert_eq!(install.center(), (576, 583));
            // The library chosen, a flat blue, is no button.
            assert_eq!(found.len(), 1, "{found:?}");
        }
    }

    #[test]
    fn a_page_has_its_main_button_without_neighbour() {
        // A game's page: « Resume » 296..459 × 410..455, its icon and text inside.
        let mut canvas = Canvas::new(1280, 800, (27, 40, 56));
        canvas.fill(296, 410, 163, 45, gradient(163, false));
        canvas.fill(330, 425, 100, 14, |_| (255, 255, 255));
        // A progress bar in the same blue, too thin.
        canvas.fill(474, 450, 170, 4, gradient(170, false));
        let found = buttons(&canvas.image());
        assert_eq!(pick(&found, Wanted::Dialog), None, "no dialog on a page");
        let resume = pick(&found, Wanted::Page).expect("the page's button");
        assert_eq!(
            (resume.x, resume.y, resume.w, resume.h),
            (296, 410, 163, 45)
        );
        assert!(!resume.beside);
        // Over the page, a dialog wins.
        let canvas = steam_dialog(false);
        let found = buttons(&canvas.image());
        assert!(pick(&found, Wanted::Page).is_some_and(|b| b.beside));
    }

    #[test]
    fn nothing_else_is_taken_for_a_button() {
        // A flat blue, a grey alone, a gradient too small, a picture of noise.
        let mut canvas = Canvas::new(800, 600, (7, 8, 9));
        canvas.fill(10, 10, 300, 40, |_| (26, 159, 255));
        canvas.fill(10, 100, 200, 32, |_| CANCEL);
        canvas.fill(10, 200, 40, 32, gradient(40, false));
        canvas.fill(10, 300, 300, 200, |x| {
            (
                (x * 7 % 255) as u8,
                (x * 13 % 255) as u8,
                (x * 29 % 255) as u8,
            )
        });
        assert!(buttons(&canvas.image()).is_empty());
        // An image smaller than its stride says, or empty.
        let empty = Image {
            data: &[],
            width: 0,
            height: 0,
            stride: 0,
        };
        assert!(buttons(&empty).is_empty());
    }
}
