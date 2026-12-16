//! HEIC and HEIF photos (lot Q-307): what an iPhone takes by default and sends by AirDrop.
//!
//! They are decoded by libheif's own `heif-dec` (the `libheif` package), in a process of its own
//! as Evidence's PDF pages and video frames are: a picture from anyone nearby that makes the
//! decoder crash or run forever takes nothing with it, and is given up after the time given.
//! `heif-dec` writes the primary image as a PNG in a folder of its own, removed after; it is read
//! back with the bounds given, as its pixels.
//!
//! libheif applies the picture's own transformations as it decodes (`irot` a quarter turn,
//! `imir` a mirror, `clap` a crop): the PNG is already the right way up. A HEIC holds an EXIF
//! block as well, whose `Orientation` tag an iPhone keeps at the value of the photo; it describes
//! the same turn, already made. The PNG is therefore read as it is, never through
//! `super::decode`, which would turn the picture a second time (`heif-dec` also writes 1 in the
//! tag of the PNG, but nothing here relies on it).
//!
//! Without `heif-dec` (the package missing), nothing is decoded: the programs show what they
//! show for any file they cannot read, the icon, « Aperçu indisponible ».

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use image::{DynamicImage, ImageFormat, ImageReader, Limits};

/// The decoders tried in turn: libheif's since 1.17, then its name before.
const DECODERS: [&str; 2] = ["heif-dec", "heif-convert"];
/// The largest PNG read back, in bytes.
const MAX_PNG: u64 = 512 * 1024 * 1024;
/// The brands of a HEIF file (ISO/IEC 23008-12) that libheif decodes: HEVC still images and
/// sequences, and the generic image brands.
const BRANDS: [&[u8; 4]; 8] = [
    b"heic", b"heix", b"heim", b"heis", b"hevc", b"hevx", b"mif1", b"msf1",
];

/// Whether `path` is named as a HEIF photo: `.heic`, `.heif` or `.hif`, in any case.
pub fn is_heif_name(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_lowercase().as_str(), "heic" | "heif" | "hif"))
}

/// Whether `bytes` start as a HEIF file: an `ftyp` box whose major brand, or one of whose
/// compatible brands, is a HEIF brand.
pub fn is_heif(bytes: &[u8]) -> bool {
    if bytes.get(4..8) != Some(b"ftyp") {
        return false;
    }
    let size = bytes
        .get(..4)
        .and_then(|s| <[u8; 4]>::try_from(s).ok())
        .map_or(0, |s| u32::from_be_bytes(s) as usize);
    let end = size.min(bytes.len()).min(256);
    let brand = |b: &[u8; 4]| BRANDS.contains(&b);
    // Major brand at 8, minor version at 12, compatible brands from 16, four bytes each.
    bytes
        .get(8..12)
        .and_then(|b| <&[u8; 4]>::try_from(b).ok())
        .is_some_and(brand)
        || bytes
            .get(16..end)
            .is_some_and(|rest| rest.as_chunks::<4>().0.iter().any(brand))
}

/// Whether a decoder is installed, on the `PATH`.
pub fn available() -> bool {
    decoder().is_some()
}

fn decoder() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    DECODERS.iter().find_map(|name| {
        std::env::split_paths(&path)
            .map(|dir| dir.join(name))
            .find(|candidate| {
                use std::os::unix::fs::PermissionsExt;
                std::fs::metadata(candidate)
                    .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            })
    })
}

/// A folder of its own for one decoding, readable by its owner only, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Option<Self> {
        use std::os::unix::fs::DirBuilderExt;
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("sherlockos-heif-{}-{n}", std::process::id()));
        std::fs::DirBuilder::new().mode(0o700).create(&dir).ok()?;
        Some(Self(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The photo in the HEIF file at `path`, the right way up, decoded within `time`; its PNG read
/// back within `limits`. `None` without a decoder, when it fails or is late.
pub fn decode_file(path: &Path, time: Duration, limits: Limits) -> Option<DynamicImage> {
    let decoder = decoder()?;
    let scratch = Scratch::new()?;
    let out = scratch.0.join("photo.png");
    let child = Command::new(decoder)
        .arg("--quiet")
        .arg(path)
        .arg(&out)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    if !finished(child, time) {
        return None;
    }
    // One picture: `photo.png`. A file of several pictures gives them numbered, the primary
    // first; the auxiliary pictures (depth, alpha) only with `--with-aux`, never asked.
    let written = if out.is_file() {
        out
    } else {
        let mut numbered: Vec<PathBuf> = std::fs::read_dir(&scratch.0)
            .ok()?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|e| e == "png"))
            .collect();
        numbered.sort();
        numbered.into_iter().next()?
    };
    let mut bytes = Vec::new();
    std::fs::File::open(&written)
        .ok()?
        .take(MAX_PNG)
        .read_to_end(&mut bytes)
        .ok()?;
    // Read as it is: libheif has turned it already (see the module's documentation).
    let mut reader = ImageReader::with_format(std::io::Cursor::new(bytes), ImageFormat::Png);
    reader.limits(limits);
    reader.decode().ok()
}

/// `decode_file` for a HEIF file held in memory (the preview of an AirDrop request, a file
/// attached to Sherlock): written first into a folder of its own.
pub fn decode_bytes(bytes: &[u8], time: Duration, limits: Limits) -> Option<DynamicImage> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let scratch = Scratch::new()?;
    let input = scratch.0.join("photo.heic");
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&input)
        .ok()?;
    file.write_all(bytes).ok()?;
    drop(file);
    decode_file(&input, time, limits)
}

/// Waits `time` at most for `child`; whether it ended well. Late, it is killed.
fn finished(mut child: std::process::Child, time: Duration) -> bool {
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) if start.elapsed() > time => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            Err(_) => return false,
        }
    }
}

/// A photo taken upright, as the tests of the programs read it: 32 × 64 pixels shown, red above
/// and blue below. It is stored on its side (64 × 32, red on the left) with an `irot` of a
/// quarter turn, and an EXIF block that still says 6, as an iPhone writes it: a decoder that
/// turns it by its EXIF tag after libheif shows it on its side again. Made once with libheif
/// 1.23's `heif-enc -q 30` from a JPEG of those pixels tagged 6, which `heif-enc` turns into the
/// `irot` and keeps in the EXIF block (`docs/sherlock-ui.md`); 555 bytes.
pub const UPRIGHT_FIXTURE: &[u8] = include_bytes!("../../tests/fixtures/upright-irot-exif6.heic");

/// Whether `picture` is `UPRIGHT_FIXTURE` the right way up: higher than wide, red on top, blue
/// below. For the programs' tests.
pub fn is_upright_fixture(picture: &DynamicImage) -> bool {
    let picture = picture.to_rgb8();
    let (w, h) = picture.dimensions();
    let top = picture.get_pixel(w / 2, h / 4);
    let bottom = picture.get_pixel(w / 2, 3 * h / 4);
    h > w && top[0] > 150 && top[2] < 100 && bottom[2] > 150 && bottom[0] < 100
}

/// Whether the tests that need `heif-dec` run: always on the CI (`CI` set), where its absence
/// is a failure; elsewhere only when it is installed.
pub fn tests_can_decode() -> bool {
    if available() {
        return true;
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "heif-dec missing on the CI: libheif-examples and libheif-plugin-libde265 (docs/ci.md)"
    );
    tracing::warn!("heif-dec is not installed: the HEIF decoding is not tried");
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heif_files_are_known_by_their_brand_and_their_name() {
        assert!(is_heif(UPRIGHT_FIXTURE));
        let mut iphone = vec![0, 0, 0, 24];
        iphone.extend(b"ftypheic\0\0\0\0mif1heic");
        assert!(is_heif(&iphone));
        let mut generic = vec![0, 0, 0, 20];
        generic.extend(b"ftypmif1\0\0\0\0heic");
        assert!(is_heif(&generic));
        let mut mp4 = vec![0, 0, 0, 20];
        mp4.extend(b"ftypisom\0\0\0\0mp41");
        assert!(!is_heif(&mp4), "a video is no photo");
        assert!(!is_heif(b"\xff\xd8\xff\xe0 a JPEG"));
        assert!(!is_heif(b""));
        assert!(is_heif_name(Path::new("/photos/IMG_0001.HEIC")));
        assert!(is_heif_name(Path::new("a.heif")));
        assert!(is_heif_name(Path::new("a.hif")));
        assert!(!is_heif_name(Path::new("a.jpg")));
    }

    /// The fixture shows upright: libheif's `irot` applied, its EXIF tag 6 not applied again.
    #[test]
    fn a_heic_is_shown_upright_and_its_exif_tag_is_not_applied_again() {
        if !tests_can_decode() {
            return;
        }
        let picture = decode_bytes(UPRIGHT_FIXTURE, Duration::from_secs(30), Limits::default())
            .expect("decoded");
        assert_eq!((picture.width(), picture.height()), (32, 64));
        assert!(is_upright_fixture(&picture), "red above, blue below");
        // Its EXIF block does say 6: turning by it once more would lay the photo down again.
        let tiff = UPRIGHT_FIXTURE
            .windows(4)
            .position(|w| w == b"II*\0")
            .expect("an EXIF block");
        assert_eq!(
            super::super::Orientation::from_exif_chunk(&UPRIGHT_FIXTURE[tiff..]),
            Some(super::super::Orientation::Rotate90)
        );
    }

    #[test]
    fn what_is_not_a_heif_decodes_to_nothing() {
        if !tests_can_decode() {
            return;
        }
        assert!(
            decode_bytes(b"not a picture", Duration::from_secs(30), Limits::default()).is_none()
        );
        // Bounds that the photo does not fit in: nothing.
        let mut tight = Limits::default();
        tight.max_image_width = Some(8);
        assert!(decode_bytes(UPRIGHT_FIXTURE, Duration::from_secs(30), tight).is_none());
    }
}
