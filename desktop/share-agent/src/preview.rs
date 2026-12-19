//! The preview of a request (ADR 0072): the picture the sending device gives with its request,
//! a JPEG 2000 from an iPhone, or a JPEG, a PNG or a HEIC (through libheif's `heif-dec`, lot
//! Q-307). It comes from the network, from anyone
//! nearby: it is decoded in a process of its own (`sherlockos-share --preview`), with its memory
//! and its time bounded, so that a picture made to crash a decoder or to make it run forever
//! takes nothing with it. What does not decode in time shows as « Aperçu indisponible ».

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use owly_session::event::ICON_MAX;

/// The argument that makes the program a decoder.
pub const ARGUMENT: &str = "--preview";

/// The largest picture decoded, on each side.
pub const PIXELS_MAX: u32 = 4096;
/// The side of the preview shown, at most.
pub const SIDE: u32 = 256;
/// How long the decoder is given.
pub const LIMIT: Duration = Duration::from_secs(2);
/// The memory the decoder may use, address space included.
const MEMORY: u64 = 512 * 1024 * 1024;
/// What the decoder may allocate for the picture itself.
const ALLOCATION: u64 = 4096 * 4096 * 4;

/// A decoded preview, RGBA.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Decodes `bytes` in this process and makes them `SIDE` at most: the decoder's own work.
pub fn picture(bytes: &[u8]) -> Option<Picture> {
    if bytes.len() > ICON_MAX {
        return None;
    }
    hayro_jpeg2000::integration::register_decoding_hook();
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(PIXELS_MAX);
    limits.max_image_height = Some(PIXELS_MAX);
    limits.max_alloc = Some(ALLOCATION);
    // Made smaller, never larger.
    let shrink = |decoded: image::DynamicImage| {
        if decoded.width() > SIDE || decoded.height() > SIDE {
            decoded.thumbnail(SIDE, SIDE)
        } else {
            decoded
        }
    };
    let small = if sherlock_ui::photo::heif::is_heif(bytes) {
        // A HEIC, an iPhone's own (lot Q-307): libheif's `heif-dec`, a process of this one's,
        // with its bounds, turns it itself.
        shrink(sherlock_ui::photo::heif::decode_bytes(
            bytes, LIMIT, limits,
        )?)
    } else {
        let reader = image::ImageReader::new(std::io::Cursor::new(bytes))
            .with_guessed_format()
            .ok()?;
        // The right way up, as the EXIF tag of a JPEG taken on its side asks (lot Q-304).
        sherlock_ui::photo::decode_shrunk(reader, limits, shrink).ok()?
    }
    .into_rgba8();
    let (width, height) = small.dimensions();
    (width > 0 && height > 0).then(|| Picture {
        width,
        height,
        rgba: small.into_raw(),
    })
}

/// The decoder's process: reads the picture on its input, writes the width, the height (little
/// endian) and the pixels on its output. Bounds its own memory and time first.
pub fn serve() -> bool {
    bound_self();
    let mut bytes = Vec::new();
    let read = std::io::stdin()
        .lock()
        .take(ICON_MAX as u64 + 1)
        .read_to_end(&mut bytes);
    if read.is_err() {
        return false;
    }
    let Some(picture) = picture(&bytes) else {
        return false;
    };
    let mut out = std::io::stdout().lock();
    out.write_all(&picture.width.to_le_bytes())
        .and_then(|()| out.write_all(&picture.height.to_le_bytes()))
        .and_then(|()| out.write_all(&picture.rgba))
        .and_then(|()| out.flush())
        .is_ok()
}

fn bound_self() {
    let limit = |resource, value: u64| {
        let bound = libc::rlimit {
            rlim_cur: value,
            rlim_max: value,
        };
        // SAFETY: a plain structure passed by pointer, valid for the call.
        unsafe { libc::setrlimit(resource, &bound) };
    };
    limit(libc::RLIMIT_AS, MEMORY);
    limit(libc::RLIMIT_CPU, LIMIT.as_secs() + 1);
    limit(libc::RLIMIT_CORE, 0);
    // The decoder ends with the agent.
    // SAFETY: prctl with a signal number, no pointer.
    unsafe { libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) };
}

/// Decodes `bytes` with `program --preview`, within `LIMIT`: `None` when it fails, is late, or
/// says something that is not a picture of at most `SIDE` pixels a side.
pub fn decode_with(program: &Path, bytes: &[u8]) -> Option<Picture> {
    if bytes.is_empty() || bytes.len() > ICON_MAX {
        return None;
    }
    let mut child = Command::new(program)
        .arg(ARGUMENT)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .env("RUST_LOG", "off")
        .spawn()
        .ok()?;
    let started = Instant::now();
    let mut input = child.stdin.take()?;
    let bytes = bytes.to_vec();
    // Written from a thread: a decoder that does not read must not hold the agent.
    let _ = std::thread::Builder::new()
        .name(String::from("share-preview-in"))
        .spawn(move || {
            let _ = input.write_all(&bytes);
        });
    let mut output = child.stdout.take()?;
    let (sender, received) = std::sync::mpsc::channel();
    let _ = std::thread::Builder::new()
        .name(String::from("share-preview-out"))
        .spawn(move || {
            let most = 8 + (SIDE as u64) * (SIDE as u64) * 4;
            let mut said = Vec::new();
            let _ = (&mut output).take(most + 1).read_to_end(&mut said);
            let _ = sender.send(said);
        });
    let said = received.recv_timeout(LIMIT.saturating_sub(started.elapsed()));
    let _ = child.kill();
    let _ = child.wait();
    let said = said.ok()?;
    parse(&said)
}

/// Decodes with this very program.
pub fn decode(bytes: &[u8]) -> Option<Picture> {
    let program = sherlock_ui::program::own().ok()?;
    decode_with(&program, bytes)
}

/// What the decoder said, checked.
fn parse(said: &[u8]) -> Option<Picture> {
    let width = u32::from_le_bytes(said.get(0..4)?.try_into().ok()?);
    let height = u32::from_le_bytes(said.get(4..8)?.try_into().ok()?);
    if width == 0 || height == 0 || width > SIDE || height > SIDE {
        return None;
    }
    let rgba = said.get(8..)?;
    (rgba.len() == (width * height * 4) as usize).then(|| Picture {
        width,
        height,
        rgba: rgba.to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let picture = image::RgbaImage::from_pixel(width, height, image::Rgba([200, 40, 40, 255]));
        let mut bytes = std::io::Cursor::new(Vec::new());
        picture
            .write_to(&mut bytes, image::ImageFormat::Png)
            .expect("encoded");
        bytes.into_inner()
    }

    #[test]
    fn a_png_preview_is_made_small() {
        let shown = picture(&png(600, 300)).expect("decoded");
        assert_eq!((shown.width, shown.height), (256, 128));
        assert_eq!(shown.rgba.len(), 256 * 128 * 4);
    }

    #[test]
    fn an_iphones_jpeg_2000_preview_decodes() {
        let bytes = include_bytes!("../tests/fixtures/preview.jp2");
        let shown = picture(bytes).expect("decoded");
        assert_eq!((shown.width, shown.height), (64, 48));
        // Red on the left, blue on the right, as drawn.
        let left = &shown.rgba[..4];
        let right = &shown.rgba[(63 * 4)..(64 * 4)];
        assert!(left[0] > 150 && left[2] < 100, "{left:?}");
        assert!(right[2] > 150 && right[0] < 100, "{right:?}");
    }

    /// Lot Q-304: a JPEG preview of a photo taken upright, stored on its side with the EXIF
    /// tag 6, shows the right way up in the request's sheet.
    #[test]
    fn a_jpeg_preview_on_its_side_is_shown_upright() {
        let stored = image::RgbImage::from_fn(600, 300, |x, _| {
            if x < 300 {
                image::Rgb([220, 30, 30])
            } else {
                image::Rgb([30, 60, 220])
            }
        });
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 90)
            .encode_image(&stored)
            .expect("encoded");
        let bytes = sherlock_ui::photo::with_exif_orientation(&jpeg, 6);
        let shown = picture(&bytes).expect("decoded");
        assert_eq!((shown.width, shown.height), (128, 256));
        let at = |x: u32, y: u32| {
            let i = ((y * shown.width + x) * 4) as usize;
            &shown.rgba[i..i + 4]
        };
        // A quarter turn clockwise: the left of the stored picture is its top.
        assert!(at(64, 32)[0] > 150 && at(64, 32)[2] < 100, "red on top");
        assert!(at(64, 224)[2] > 150 && at(64, 224)[0] < 100, "blue below");
    }

    /// Lot Q-307: a HEIC preview, an iPhone's, shows upright: libheif's turn, its EXIF tag
    /// not applied again.
    #[test]
    fn a_heic_preview_is_shown_upright() {
        use sherlock_ui::photo::heif;
        if !heif::tests_can_decode() {
            return;
        }
        let shown = picture(heif::UPRIGHT_FIXTURE).expect("decoded");
        assert_eq!((shown.width, shown.height), (32, 64));
        let image =
            image::RgbaImage::from_raw(shown.width, shown.height, shown.rgba).expect("pixels");
        assert!(heif::is_upright_fixture(&image.into()));
    }

    #[test]
    fn what_is_not_a_picture_or_too_big_is_none() {
        assert_eq!(picture(b"not a picture"), None);
        assert_eq!(picture(&[]), None);
        assert_eq!(picture(&png(PIXELS_MAX + 1, 1)), None);
        assert_eq!(picture(&vec![0u8; ICON_MAX + 1]), None);
    }

    #[test]
    fn what_the_decoder_says_is_checked() {
        let mut said = Vec::new();
        said.extend(2u32.to_le_bytes());
        said.extend(1u32.to_le_bytes());
        said.extend([1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(
            parse(&said),
            Some(Picture {
                width: 2,
                height: 1,
                rgba: vec![1, 2, 3, 4, 5, 6, 7, 8]
            })
        );
        assert_eq!(parse(&said[..12]), None, "pixels missing");
        let mut big = Vec::new();
        big.extend((SIDE + 1).to_le_bytes());
        big.extend(1u32.to_le_bytes());
        assert_eq!(parse(&big), None);
        assert_eq!(parse(&[]), None);
    }
}
