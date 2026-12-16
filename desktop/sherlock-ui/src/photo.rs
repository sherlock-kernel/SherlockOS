//! Photos the right way up (lot Q-304), behind the `photo` feature.
//!
//! A camera, and a phone above all, writes its pixels as its sensor read them and says how to
//! turn them in the EXIF tag `Orientation`, one value of eight: 1 as stored, 2 mirrored, 3 turned
//! half a turn, 4 flipped upside down, 5 mirrored along the diagonal, 6 a quarter turn clockwise,
//! 7 mirrored along the other diagonal, 8 a quarter turn counterclockwise. A photo taken upright
//! on an iPhone is stored on its side with the value 6. GNOME's Loupe and Files and macOS's Finder
//! and Quick Look always honour it; a program that decodes the pixels alone shows the photo on its
//! side. Every program of the desktop that draws a photo decodes it here, never with
//! `ImageReader::decode`: the tag is read from the JPEG (`APP1`), the PNG (`eXIf`) or the WebP
//! (`EXIF`) that holds it, and the picture is turned before anything else sees it.
//!
//! A tag that does not read leaves the picture as it is stored, as those programs do. A HEIC or
//! HEIF photo, an iPhone's own, is decoded by `heif` (lot Q-307), libheif applying its `irot` and
//! `imir` itself.

pub mod heif;

use std::io::{BufRead, Seek};

pub use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader, ImageResult, Limits};

/// The picture `reader` holds, decoded within `limits` and turned as its EXIF tag says.
pub fn decode<R: BufRead + Seek>(
    reader: ImageReader<R>,
    limits: Limits,
) -> ImageResult<DynamicImage> {
    decode_shrunk(reader, limits, |picture| picture)
}

/// `decode`, the picture given to `shrink` before it is turned: turning a thumbnail costs less
/// than turning the photo. `shrink` treats both sides alike (`thumbnail(side, side)`,
/// `resize_to_fill(side, side, …)`), so that turning before or after gives the same picture.
pub fn decode_shrunk<R: BufRead + Seek>(
    mut reader: ImageReader<R>,
    limits: Limits,
    shrink: impl FnOnce(DynamicImage) -> DynamicImage,
) -> ImageResult<DynamicImage> {
    reader.limits(limits.clone());
    let mut decoder = reader.into_decoder()?;
    // What `ImageReader::decode` checks: the picture's own buffer within the bound.
    let mut limits = limits;
    limits.reserve(decoder.total_bytes())?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut picture = shrink(DynamicImage::from_decoder(decoder)?);
    picture.apply_orientation(orientation);
    Ok(picture)
}

/// The orientation the EXIF tag of `bytes` asks for, from its header alone: nothing is decoded.
/// `NoTransforms` without a tag, or for what does not read.
pub fn orientation(bytes: &[u8]) -> Orientation {
    ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()
        .and_then(|reader| reader.into_decoder().ok())
        .and_then(|mut decoder| decoder.orientation().ok())
        .unwrap_or(Orientation::NoTransforms)
}

/// Whether the picture turned is as wide as it was high: a quarter turn swaps its sides.
pub fn swaps_sides(orientation: Orientation) -> bool {
    matches!(
        orientation,
        Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH
    )
}

/// The SVG `transform` that turns a picture drawn in the box from 0 to 1 on both axes as
/// `orientation` says; `None` for `NoTransforms`. For a program that draws a picture through an
/// SVG document rather than from its pixels (the notifications).
pub fn unit_box_transform(orientation: Orientation) -> Option<String> {
    let [a, b, c, d, e, f] = unit_box_matrix(orientation)?;
    Some(format!("matrix({a} {b} {c} {d} {e} {f})"))
}

/// The matrix of `unit_box_transform`, as SVG writes it: a point (x, y) goes to
/// (a x + c y + e, b x + d y + f).
fn unit_box_matrix(orientation: Orientation) -> Option<[i8; 6]> {
    Some(match orientation {
        Orientation::NoTransforms => return None,
        // (1 - x, y)
        Orientation::FlipHorizontal => [-1, 0, 0, 1, 1, 0],
        // (1 - x, 1 - y)
        Orientation::Rotate180 => [-1, 0, 0, -1, 1, 1],
        // (x, 1 - y)
        Orientation::FlipVertical => [1, 0, 0, -1, 0, 1],
        // (y, x)
        Orientation::Rotate90FlipH => [0, 1, 1, 0, 0, 0],
        // (1 - y, x)
        Orientation::Rotate90 => [0, 1, -1, 0, 1, 0],
        // (1 - y, 1 - x)
        Orientation::Rotate270FlipH => [0, -1, -1, 0, 1, 1],
        // (y, 1 - x)
        Orientation::Rotate270 => [0, -1, 1, 0, 0, 1],
    })
}

/// `jpeg` with an EXIF segment that holds the tag `Orientation` = `value`, right after its
/// start: what a phone writes. The programs' tests make their turned photos with it, a few
/// hundred bytes, rather than keep pictures in the repository.
pub fn with_exif_orientation(jpeg: &[u8], value: u16) -> Vec<u8> {
    // A TIFF header, little-endian, then its first directory: one entry, Orientation (0x0112),
    // SHORT (3), one value, then the offset of the next directory, none.
    let mut tiff = b"II*\0".to_vec();
    tiff.extend_from_slice(&8u32.to_le_bytes());
    tiff.extend_from_slice(&1u16.to_le_bytes());
    tiff.extend_from_slice(&0x0112u16.to_le_bytes());
    tiff.extend_from_slice(&3u16.to_le_bytes());
    tiff.extend_from_slice(&1u32.to_le_bytes());
    tiff.extend_from_slice(&value.to_le_bytes());
    tiff.extend_from_slice(&[0, 0]);
    tiff.extend_from_slice(&0u32.to_le_bytes());
    let mut segment = vec![0xFF, 0xE1];
    let length = u16::try_from(2 + 6 + tiff.len()).unwrap_or(u16::MAX);
    segment.extend_from_slice(&length.to_be_bytes());
    segment.extend_from_slice(b"Exif\0\0");
    segment.extend_from_slice(&tiff);
    let start = jpeg.get(..2).unwrap_or_default();
    let mut out = start.to_vec();
    out.extend_from_slice(&segment);
    out.extend_from_slice(jpeg.get(2..).unwrap_or_default());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};

    /// The four quarters of the photo as stored: red, green on top; blue, white below.
    const RED: Rgb<u8> = Rgb([230, 20, 20]);
    const GREEN: Rgb<u8> = Rgb([20, 200, 20]);
    const BLUE: Rgb<u8> = Rgb([20, 20, 230]);
    const WHITE: Rgb<u8> = Rgb([240, 240, 240]);

    /// A JPEG of 64 × 32 pixels in four quarters, `Orientation` = `value` when given.
    fn photo(value: Option<u16>) -> Vec<u8> {
        let picture = RgbImage::from_fn(64, 32, |x, y| match (x < 32, y < 16) {
            (true, true) => RED,
            (false, true) => GREEN,
            (true, false) => BLUE,
            (false, false) => WHITE,
        });
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 95)
            .encode_image(&picture)
            .expect("encode");
        match value {
            Some(value) => with_exif_orientation(&jpeg, value),
            None => jpeg,
        }
    }

    /// The colour nearest the pixel at the middle of each quarter of `picture`, row by row.
    fn quarters(picture: &DynamicImage) -> Quarters {
        let picture = picture.to_rgb8();
        let (w, h) = picture.dimensions();
        let near = |x: u32, y: u32| {
            let pixel = picture.get_pixel(x, y);
            *[RED, GREEN, BLUE, WHITE]
                .iter()
                .min_by_key(|c| {
                    (0..3)
                        .map(|i| (i32::from(c[i]) - i32::from(pixel[i])).pow(2))
                        .sum::<i32>()
                })
                .expect("a colour")
        };
        [
            [near(w / 4, h / 4), near(3 * w / 4, h / 4)],
            [near(w / 4, 3 * h / 4), near(3 * w / 4, 3 * h / 4)],
        ]
    }

    fn decoded(bytes: &[u8]) -> DynamicImage {
        let reader = ImageReader::new(std::io::Cursor::new(bytes))
            .with_guessed_format()
            .expect("format");
        decode(reader, Limits::default()).expect("decode")
    }

    /// The colours of the four quarters, row by row.
    type Quarters = [[Rgb<u8>; 2]; 2];

    /// Where each value of the tag shows the quarters, as the EXIF specification describes
    /// it, and the size shown.
    fn seen() -> [(u16, (u32, u32), Quarters); 8] {
        let (r, g, b, w) = (RED, GREEN, BLUE, WHITE);
        [
            (1, (64, 32), [[r, g], [b, w]]),
            (2, (64, 32), [[g, r], [w, b]]),
            (3, (64, 32), [[w, b], [g, r]]),
            (4, (64, 32), [[b, w], [r, g]]),
            (5, (32, 64), [[r, b], [g, w]]),
            (6, (32, 64), [[b, r], [w, g]]),
            (7, (32, 64), [[w, g], [b, r]]),
            (8, (32, 64), [[g, w], [r, b]]),
        ]
    }

    /// Each of the eight values puts the quarters where the EXIF specification says they are
    /// seen, and a quarter turn swaps the sides.
    #[test]
    fn the_eight_orientations_are_shown_as_the_camera_saw() {
        for (value, size, seen) in seen() {
            let bytes = photo(Some(value));
            assert_eq!(
                orientation(&bytes),
                Orientation::from_exif(value as u8).expect("a value")
            );
            let picture = decoded(&bytes);
            assert_eq!(picture.width(), size.0, "width, orientation {value}");
            assert_eq!(picture.height(), size.1, "height, orientation {value}");
            assert_eq!(quarters(&picture), seen, "orientation {value}");
            assert_eq!(
                swaps_sides(orientation(&bytes)),
                size.0 < size.1,
                "orientation {value}"
            );
        }
    }

    /// Without a tag, or with a value outside 1 to 8, the picture stays as stored.
    #[test]
    fn without_a_valid_tag_the_picture_stays_as_stored() {
        for bytes in [photo(None), photo(Some(0)), photo(Some(9))] {
            assert_eq!(orientation(&bytes), Orientation::NoTransforms);
            let picture = decoded(&bytes);
            assert_eq!((picture.width(), picture.height()), (64, 32));
            assert_eq!(quarters(&picture), [[RED, GREEN], [BLUE, WHITE]]);
        }
        assert_eq!(orientation(b"not a picture"), Orientation::NoTransforms);
    }

    /// A thumbnail is made before it is turned, and comes out as the whole photo turned would.
    #[test]
    fn a_thumbnail_is_turned_as_the_photo() {
        let bytes = photo(Some(6));
        let reader = ImageReader::new(std::io::Cursor::new(&bytes[..]))
            .with_guessed_format()
            .expect("format");
        let small =
            decode_shrunk(reader, Limits::default(), |p| p.thumbnail(16, 16)).expect("decode");
        assert_eq!((small.width(), small.height()), (8, 16));
        assert_eq!(quarters(&small), [[BLUE, RED], [WHITE, GREEN]]);
    }

    /// The bounds hold: a picture larger than the allocation allowed is refused.
    #[test]
    fn the_bounds_of_the_decoding_hold() {
        let bytes = photo(Some(6));
        let reader = ImageReader::new(std::io::Cursor::new(&bytes[..]))
            .with_guessed_format()
            .expect("format");
        let mut limits = Limits::default();
        limits.max_alloc = Some(64 * 32);
        assert!(decode(reader, limits).is_err());
    }

    /// The SVG transforms move the middle of each quarter where the pixels go.
    #[test]
    fn the_svg_transforms_move_the_quarters_as_the_pixels() {
        assert_eq!(unit_box_transform(Orientation::NoTransforms), None);
        let stored = [[RED, GREEN], [BLUE, WHITE]];
        for (value, _, seen) in seen().into_iter().skip(1) {
            let orientation = Orientation::from_exif(value as u8).expect("a value");
            let [a, b, c, d, e, f] = unit_box_matrix(orientation).expect("a matrix");
            assert!(unit_box_transform(orientation).is_some_and(|t| t.starts_with("matrix(")));
            for (row, colours) in stored.iter().enumerate() {
                for (column, colour) in colours.iter().enumerate() {
                    // The middle of the quarter, in quarters of the box: 1 or 3.
                    let (x, y) = (2 * column as i32 + 1, 2 * row as i32 + 1);
                    let to_x = i32::from(a) * x + i32::from(c) * y + 4 * i32::from(e);
                    let to_y = i32::from(b) * x + i32::from(d) * y + 4 * i32::from(f);
                    let (to_row, to_column) = ((to_y / 2) as usize, (to_x / 2) as usize);
                    assert_eq!(seen[to_row][to_column], *colour, "orientation {value}");
                }
            }
        }
    }
}
