//! The picture of a track (lot D-79): what a player names in `mpris:artUrl`, loaded off the
//! interface thread, bounded in bytes and in time, decoded within bounds, and kept.
//!
//! - `file://`: a regular file of `MAX_BYTES` at most, opened without blocking (a pipe put in
//!   its place reads nothing).
//! - `https://`: what a browser gives for a video's page (YouTube's thumbnail). Fetched by `curl`
//!   without its configuration, cookies nor `Referer`, with a generic `User-Agent`, asking for
//!   a picture and keeping it only when the server says it is one, over HTTPS only (redirections
//!   too), within `MAX_BYTES` and `TIMEOUT`. Plain `http://` is never fetched.
//! - `data:`: a picture written in the address itself, base64 or not.
//!
//! The picture is decoded within `MAX_SIDE` pixels a side, its black bands of a letterboxed
//! video cut, cropped to a square at its centre and reduced to `SIDE`. Without one, the card
//! shows the application's icon.

use std::collections::VecDeque;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use iced::widget::image;

/// Most bytes of a picture, as read or downloaded.
pub const MAX_BYTES: usize = 4 * 1024 * 1024;
/// Most pixels a side of a picture decoded.
pub const MAX_SIDE: u32 = sherlock_ui::raster::MAX_PICTURE_SIDE;
/// How long a download may take, all included.
pub const TIMEOUT: Duration = Duration::from_secs(8);
/// The side the picture is drawn from, in pixels: the card's at scale 2.
pub const SIDE: u32 = 128;
/// Pictures kept, the oldest forgotten first.
pub const CACHE: usize = 24;
/// What `curl` says it is: nothing of the user, nothing of the machine.
const USER_AGENT: &str = "Mozilla/5.0";
/// How often a download is looked at while it runs.
const POLL: Duration = Duration::from_millis(20);

/// Where a picture comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    File(PathBuf),
    Web(String),
    /// Its bytes, from a `data:` address.
    Data(Vec<u8>),
}

/// Where the picture named `url` comes from; `None` for an address the card never reads (plain
/// `http`, another scheme, a relative path, a `data:` that is not a picture).
pub fn source(url: &str) -> Option<Source> {
    if let Some(rest) = url.strip_prefix("file://") {
        let path = rest.strip_prefix("localhost").unwrap_or(rest);
        let path = PathBuf::from(String::from_utf8(unescape(path.as_bytes())).ok()?);
        return path.is_absolute().then_some(Source::File(path));
    }
    if url.starts_with("https://") {
        let fine = url.len() <= 4096 && !url.chars().any(|c| c.is_whitespace() || c.is_control());
        return fine.then(|| Source::Web(url.to_owned()));
    }
    let rest = url.strip_prefix("data:")?;
    let (kind, data) = rest.split_once(',')?;
    let mut parts = kind.split(';');
    if !parts.next()?.trim().to_lowercase().starts_with("image/") {
        return None;
    }
    let bytes = if parts.any(|p| p.trim() == "base64") {
        base64(data.as_bytes())?
    } else {
        unescape(data.as_bytes())
    };
    (bytes.len() <= MAX_BYTES).then_some(Source::Data(bytes))
}

/// `%XX` escapes replaced by their byte.
fn unescape(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        match (text[i], text.get(i + 1).copied(), text.get(i + 2).copied()) {
            (b'%', Some(a), Some(b)) if hex(a).is_some() && hex(b).is_some() => {
                out.push((hex(a).unwrap_or(0) * 16 + hex(b).unwrap_or(0)) as u8);
                i += 3;
            }
            (byte, _, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    out
}

/// Standard base64, padding and white space allowed; `None` past `MAX_BYTES` or for a
/// character outside it.
fn base64(text: &[u8]) -> Option<Vec<u8>> {
    if text.len() / 4 * 3 > MAX_BYTES + 3 {
        return None;
    }
    let value = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' | b'-' => Some(62),
        b'/' | b'_' => Some(63),
        _ => None,
    };
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut count) = (0u32, 0u32);
    for &c in text {
        if c.is_ascii_whitespace() || c == b'=' {
            continue;
        }
        bits = (bits << 6) | u32::from(value(c)?);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
            bits &= (1 << count) - 1;
        }
    }
    Some(out)
}

/// The bytes of `source`, within `MAX_BYTES`, `curl` being the program that downloads.
/// Blocking: run it on a thread of its own.
pub fn bytes(source: Source, curl: &Path) -> Option<Vec<u8>> {
    match source {
        Source::Data(bytes) => Some(bytes),
        Source::File(path) => read_file(&path),
        Source::Web(url) => download(&url, curl, TIMEOUT),
    }
}

/// A regular file of `MAX_BYTES` at most. Opened without blocking, then checked: a pipe or a
/// device named instead is never read.
fn read_file(path: &Path) -> Option<Vec<u8>> {
    use std::os::unix::fs::OpenOptionsExt;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > MAX_BYTES as u64 {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() <= MAX_BYTES).then_some(bytes)
}

/// The arguments of `curl` for `url`: see the module.
pub fn curl_args(url: &str, timeout: Duration) -> Vec<String> {
    let mut args: Vec<String> = [
        "-q",
        "--silent",
        "--fail",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--max-redirs",
        "3",
        "--max-time",
    ]
    .map(String::from)
    .to_vec();
    args.push(timeout.as_secs().max(1).to_string());
    args.push(String::from("--max-filesize"));
    args.push(MAX_BYTES.to_string());
    for more in [
        "--user-agent",
        USER_AGENT,
        "--header",
        "Accept: image/*",
        // The type the server gives, on the error output: the picture goes to the standard one.
        "--write-out",
        "%{stderr}%{content_type}",
        "--",
        url,
    ] {
        args.push(more.to_owned());
    }
    args
}

/// Downloads `url` with `curl`, killed past `timeout`; its bytes only when the server called
/// them a picture and they fit `MAX_BYTES`.
pub fn download(url: &str, curl: &Path, timeout: Duration) -> Option<Vec<u8>> {
    use std::os::unix::process::CommandExt;
    let mut child = Command::new(curl)
        .args(curl_args(url, timeout))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // A group of its own: killed with whatever it started.
        .process_group(0)
        .spawn()
        .ok()?;
    let pipe = |from: Option<Box<dyn Read + Send>>, most: usize| {
        let (sender, receiver) = std::sync::mpsc::channel();
        if let Some(from) = from {
            let _ = std::thread::Builder::new()
                .name(String::from("bar-art"))
                .spawn(move || {
                    let mut bytes = Vec::new();
                    let _ = from.take(most as u64 + 1).read_to_end(&mut bytes);
                    let _ = sender.send(bytes);
                });
        }
        receiver
    };
    let stdout = child
        .stdout
        .take()
        .map(|o| Box::new(o) as Box<dyn Read + Send>);
    let stderr = child
        .stderr
        .take()
        .map(|e| Box::new(e) as Box<dyn Read + Send>);
    let (body, kind) = (pipe(stdout, MAX_BYTES), pipe(stderr, 256));
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if start.elapsed() < timeout + Duration::from_secs(1) => {
                std::thread::sleep(POLL);
            }
            _ => {
                if let Ok(group) = i32::try_from(child.id()) {
                    // SAFETY: kill(2) on the process group the child leads; no memory shared.
                    unsafe { libc::kill(-group, libc::SIGKILL) };
                }
                let _ = child.wait();
                break None;
            }
        }
    };
    let wait = Duration::from_secs(1);
    let bytes = body.recv_timeout(wait).unwrap_or_default();
    let kind = String::from_utf8(kind.recv_timeout(wait).unwrap_or_default()).unwrap_or_default();
    let fine = status.is_some_and(|s| s.success())
        && kind.trim().to_lowercase().starts_with("image/")
        && !bytes.is_empty()
        && bytes.len() <= MAX_BYTES;
    if !fine {
        tracing::debug!(%url, "the picture of a track was not downloaded");
    }
    fine.then_some(bytes)
}

/// A picture ready to draw, square, `SIDE` pixels a side at most.
#[derive(Debug, Clone)]
pub struct Picture {
    pub handle: image::Handle,
    pub side: u32,
}

impl PartialEq for Picture {
    fn eq(&self, other: &Self) -> bool {
        self.handle.id() == other.handle.id()
    }
}

/// Decodes `bytes` (PNG, JPEG or WebP) within `MAX_SIDE`, cuts the black bands of a
/// letterboxed video, crops the square at its centre, reduces it to `SIDE` and rounds its
/// corners.
pub fn decode(bytes: &[u8]) -> Option<Picture> {
    let reader = ::image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = ::image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(128 * 1024 * 1024);
    // A photo the right way up, as its EXIF tag asks (lot Q-304).
    let picture = sherlock_ui::photo::decode(reader, limits)
        .ok()?
        .into_rgba8();
    let (top, bottom) = bands(&picture);
    let (width, height) = (picture.width(), bottom - top);
    let side = width.min(height);
    if side == 0 {
        return None;
    }
    let (x, y) = ((width - side) / 2, top + (height - side) / 2);
    let square = ::image::imageops::crop_imm(&picture, x, y, side, side).to_image();
    let drawn = SIDE.min(side);
    let square = if drawn < side {
        ::image::imageops::resize(
            &square,
            drawn,
            drawn,
            ::image::imageops::FilterType::Triangle,
        )
    } else {
        square
    };
    let mut square = square;
    round(&mut square, drawn as f32 * ROUNDING);
    Some(Picture {
        handle: image::Handle::from_rgba(drawn, drawn, square.into_raw()),
        side: drawn,
    })
}

/// The radius of the picture's corners, as a share of its side: the card's.
pub const ROUNDING: f32 = sherlock_ui::panels::MEDIA_ART_RADIUS / sherlock_ui::panels::MEDIA_ART;

/// Rounds the corners of `picture` to `radius` pixels, their edge smoothed: in the pixels
/// themselves, so that every renderer draws them alike.
fn round(picture: &mut ::image::RgbaImage, radius: f32) {
    let (width, height) = picture.dimensions();
    let reach = radius.ceil() as u32;
    for y in 0..height.min(reach) {
        for x in 0..width.min(reach) {
            // The distance from the centre of the corner's arc, for each corner.
            let dx = radius - (x as f32 + 0.5);
            let dy = radius - (y as f32 + 0.5);
            let outside = (dx * dx + dy * dy).sqrt() - radius;
            let coverage = (0.5 - outside).clamp(0.0, 1.0);
            if dx <= 0.0 || dy <= 0.0 || coverage >= 1.0 {
                continue;
            }
            for (px, py) in [
                (x, y),
                (width - 1 - x, y),
                (x, height - 1 - y),
                (width - 1 - x, height - 1 - y),
            ] {
                let pixel = picture.get_pixel_mut(px, py);
                pixel.0[3] = (f32::from(pixel.0[3]) * coverage).round() as u8;
            }
        }
    }
}

/// The rows of `picture` between its black bands at the top and the bottom, a quarter of its
/// height at most each: a video's thumbnail made 4:3 around a 16:9 frame.
fn bands(picture: &::image::RgbaImage) -> (u32, u32) {
    let dark = |y: u32| {
        (0..picture.width()).all(|x| {
            let [r, g, b, _] = picture.get_pixel(x, y).0;
            r.max(g).max(b) < 24
        })
    };
    let height = picture.height();
    let most = height / 4;
    let top = (0..most).take_while(|&y| dark(y)).count() as u32;
    let bottom = (0..most).take_while(|&y| dark(height - 1 - y)).count() as u32;
    // A picture all dark is kept whole.
    if top == most && bottom == most {
        return (0, height);
    }
    (top, height - bottom)
}

/// The picture named `url`, read and decoded on a thread of its own: never on the interface.
pub async fn load(url: String) -> (String, Option<Picture>) {
    let (sender, receiver) = iced::futures::channel::oneshot::channel();
    let key = url.clone();
    let spawned = std::thread::Builder::new()
        .name(String::from("bar-art"))
        .spawn(move || {
            let picture = source(&url)
                .and_then(|source| bytes(source, Path::new("curl")))
                .and_then(|bytes| decode(&bytes));
            let _ = sender.send(picture);
        });
    let picture = match spawned {
        Ok(_) => receiver.await.ok().flatten(),
        Err(error) => {
            tracing::warn!(%error, "cannot load the picture of a track");
            None
        }
    };
    (key, picture)
}

/// What the card knows of a picture.
#[derive(Debug, Clone, PartialEq)]
pub enum Art {
    Loading,
    Ready(Picture),
    /// It cannot be had: the application's icon instead.
    None,
}

/// The pictures asked for, `CACHE` at most, the newest last.
#[derive(Debug, Clone, Default)]
pub struct Cache {
    entries: VecDeque<(String, Art)>,
}

impl Cache {
    /// What is known of the picture of `url`.
    pub fn get(&self, url: &str) -> Option<&Art> {
        self.entries
            .iter()
            .find(|(known, _)| known == url)
            .map(|(_, art)| art)
    }

    /// Whether `url` must be loaded: not asked yet. It is then marked as loading.
    pub fn start(&mut self, url: &str) -> bool {
        if self.get(url).is_some() {
            return false;
        }
        self.put(url.to_owned(), Art::Loading);
        true
    }

    /// The picture of `url`, loaded, or not.
    pub fn done(&mut self, url: String, picture: Option<Picture>) {
        let art = picture.map_or(Art::None, Art::Ready);
        self.put(url, art);
    }

    fn put(&mut self, url: String, art: Art) {
        self.entries.retain(|(known, _)| *known != url);
        self.entries.push_back((url, art));
        while self.entries.len() > CACHE {
            self.entries.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(width: u32, height: u32, top_band: u32) -> Vec<u8> {
        let picture = ::image::RgbaImage::from_fn(width, height, |_, y| {
            if y < top_band || y >= height - top_band {
                ::image::Rgba([0, 0, 0, 255])
            } else {
                ::image::Rgba([200, 40, 40, 255])
            }
        });
        let mut bytes = Vec::new();
        picture
            .write_to(&mut Cursor::new(&mut bytes), ::image::ImageFormat::Png)
            .unwrap();
        bytes
    }

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("bar-art-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn only_files_https_and_pictures_written_in_the_address_are_read() {
        assert_eq!(
            source("file:///tmp/Mes%20images/a.png"),
            Some(Source::File(PathBuf::from("/tmp/Mes images/a.png")))
        );
        assert_eq!(
            source("file://localhost/tmp/a.png"),
            Some(Source::File(PathBuf::from("/tmp/a.png")))
        );
        assert_eq!(source("file://relative.png"), None);
        assert_eq!(source("http://i.ytimg.com/vi/x/hqdefault.jpg"), None);
        assert_eq!(source("ftp://host/a.png"), None);
        assert!(matches!(
            source("https://i.ytimg.com/vi/x/hqdefault.jpg"),
            Some(Source::Web(_))
        ));
        assert_eq!(source("https://a b"), None);
        assert_eq!(
            source("data:image/png;base64,aGVs bG8="),
            Some(Source::Data(b"hello".to_vec()))
        );
        assert_eq!(
            source("data:image/svg+xml,%3Csvg%3E"),
            Some(Source::Data(b"<svg>".to_vec()))
        );
        assert_eq!(source("data:text/html;base64,aGVsbG8="), None);
        assert_eq!(source("data:image/png;base64,***"), None);
        // A picture in the address larger than the bound is refused before it is decoded.
        let huge = format!(
            "data:image/png;base64,{}",
            "A".repeat(MAX_BYTES / 3 * 4 + 64)
        );
        assert_eq!(source(&huge), None);
    }

    #[test]
    fn a_file_is_read_within_its_bounds_and_never_a_pipe() {
        let dir = folder("files");
        let small = dir.join("small.png");
        std::fs::write(&small, png(4, 4, 0)).unwrap();
        assert!(read_file(&small).is_some());
        let big = dir.join("big.png");
        std::fs::write(&big, vec![0u8; MAX_BYTES + 1]).unwrap();
        assert_eq!(read_file(&big), None);
        assert_eq!(read_file(&dir.join("missing.png")), None);
        assert_eq!(read_file(&dir), None);
        // A pipe in place of the picture: refused at once, never waited on.
        let fifo = dir.join("fifo.png");
        let name = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
        // SAFETY: `name` is a valid C string for the duration of the call.
        assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
        let start = Instant::now();
        assert_eq!(read_file(&fifo), None);
        assert!(start.elapsed() < Duration::from_secs(1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_picture_is_decoded_within_bounds_cut_and_squared() {
        // A video's 480 × 360 thumbnail around a 16:9 frame: its bands cut, then a square.
        let picture = decode(&png(480, 360, 45)).unwrap();
        assert_eq!(picture.side, SIDE);
        let small = decode(&png(40, 20, 0)).unwrap();
        assert_eq!(small.side, 20);
        // Its corners rounded in its pixels, its middle whole.
        let mut square = ::image::RgbaImage::from_pixel(48, 48, ::image::Rgba([9, 9, 9, 255]));
        round(&mut square, 10.0);
        assert_eq!(square.get_pixel(0, 0).0[3], 0);
        assert_eq!(square.get_pixel(47, 47).0[3], 0);
        assert_eq!(square.get_pixel(24, 0).0[3], 255);
        assert_eq!(square.get_pixel(24, 24).0[3], 255);
        assert!(decode(b"not a picture").is_none());
        // Wider than the bound: refused by the decoder, never allocated.
        assert!(decode(&png(MAX_SIDE + 1, 1, 0)).is_none());
        let thumbnail = ::image::load_from_memory(&png(480, 360, 45))
            .unwrap()
            .into_rgba8();
        assert_eq!(bands(&thumbnail), (45, 315));
        let dark = ::image::RgbaImage::new(10, 10);
        assert_eq!(bands(&dark), (0, 10));
    }

    /// A fake `curl` that writes `body`, says `kind` on its error output, and sleeps `sleep`
    /// seconds first.
    fn fake_curl(dir: &Path, body: &Path, kind: &str, sleep: u32) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let script = dir.join(format!("curl-{sleep}-{}", kind.replace('/', "-")));
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\nsleep {sleep}\ncat '{}'\nprintf '{kind}' >&2\n",
                body.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        script
    }

    #[test]
    fn a_download_is_bounded_in_time_and_size_and_must_be_a_picture() {
        let dir = folder("web");
        let body = dir.join("body.png");
        std::fs::write(&body, png(8, 8, 0)).unwrap();
        let url = "https://i.ytimg.com/vi/x/hqdefault.jpg";
        let fine = fake_curl(&dir, &body, "image/jpeg", 0);
        assert!(download(url, &fine, TIMEOUT).is_some());
        // A page, not a picture.
        let page = fake_curl(&dir, &body, "text/html", 0);
        assert_eq!(download(url, &page, TIMEOUT), None);
        // Too large.
        let big = dir.join("big.bin");
        std::fs::write(&big, vec![7u8; MAX_BYTES + 10]).unwrap();
        let large = fake_curl(&dir, &big, "image/png", 0);
        assert_eq!(download(url, &large, TIMEOUT), None);
        // Too slow: killed past its time.
        let slow = fake_curl(&dir, &body, "image/png", 30);
        let start = Instant::now();
        assert_eq!(download(url, &slow, Duration::from_secs(1)), None);
        assert!(start.elapsed() < Duration::from_secs(5));
        // What curl is told: HTTPS only, a picture asked for, within bounds.
        let args = curl_args(url, TIMEOUT).join(" ");
        for wanted in [
            "-q",
            "--proto =https",
            "--proto-redir =https",
            "--max-filesize 4194304",
            "--max-time 8",
            "Accept: image/*",
            "-- https://",
        ] {
            assert!(args.contains(wanted), "{wanted} in {args}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_cache_asks_once_and_forgets_the_oldest() {
        let mut cache = Cache::default();
        assert!(cache.start("a"));
        assert!(!cache.start("a"));
        assert_eq!(cache.get("a"), Some(&Art::Loading));
        cache.done(String::from("a"), None);
        assert_eq!(cache.get("a"), Some(&Art::None));
        for i in 0..CACHE {
            cache.start(&i.to_string());
        }
        assert_eq!(cache.get("a"), None);
        assert!(cache.get("0").is_some());
    }
}
