//! The stills of a video wallpaper (lot PZ-15): its first frame, which the compositor shows
//! before the video and every other program instead of it (`wallpaper.conf`'s `path`), and a
//! short preview, a dozen small frames that Control Room's tile plays on hover. mpv makes them,
//! in bubblewrap's sandbox when it is installed (no network, nothing written but their folder):
//! a video is untrusted. They live in the cache of the video wallpapers,
//! `$XDG_CACHE_HOME/sherlockos/wallpaper-videos/stills/<key>/`, the key drawn from the video's
//! path, size and date, so that a video changed in place gets new ones.

use std::{
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant, UNIX_EPOCH},
};

/// The folder of the video wallpapers in the cache: their stills, and the videos downloaded.
pub const CACHE_SUBDIR: &str = "sherlockos/wallpaper-videos";

/// The extensions of the videos and animated pictures offered: what mpv plays.
pub const EXTENSIONS: [&str; 9] = [
    "mp4", "m4v", "webm", "mkv", "mov", "avi", "gif", "webp", "apng",
];

/// The MIME types the file chooser offers for them.
pub const MIME_TYPES: [&str; 8] = [
    "video/mp4",
    "video/webm",
    "video/x-matroska",
    "video/quicktime",
    "video/x-msvideo",
    "image/gif",
    "image/webp",
    "image/apng",
];

/// Frames of the preview, and their rate: two seconds.
pub const PREVIEW_FRAMES: usize = 12;
pub const PREVIEW_FPS: u32 = 6;

/// The width of the preview's frames, in pixels: the widest tile at twice its size.
pub const PREVIEW_WIDTH: u32 = 320;

/// The longest mpv may take for each: a video that takes longer is refused.
const TIMEOUT: Duration = Duration::from_secs(30);

/// `$XDG_CACHE_HOME/sherlockos/wallpaper-videos` (`~/.cache/…`).
pub fn cache_dir(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let absolute = |key: &str| var(key).map(PathBuf::from).filter(|p| p.is_absolute());
    let cache =
        absolute("XDG_CACHE_HOME").or_else(|| absolute("HOME").map(|h| h.join(".cache")))?;
    Some(cache.join(CACHE_SUBDIR))
}

/// Whether `path` names a video or an animated picture, by its extension.
pub fn is_video(path: &Path) -> bool {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    EXTENSIONS.iter().any(|x| x.eq_ignore_ascii_case(ext))
}

/// FNV-1a, 64 bits: the same key on every machine and with every Rust.
fn fnv(bytes: impl IntoIterator<Item = u8>) -> u64 {
    bytes.into_iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The folder of the stills of `video` in `cache`: keyed by its path, its size and its date.
pub fn stills_dir(cache: &Path, video: &Path) -> PathBuf {
    use std::os::unix::ffi::OsStrExt;
    let meta = fs::metadata(video).ok();
    let size = meta.as_ref().map_or(0, fs::Metadata::len);
    let date = meta
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    let key = fnv(video
        .as_os_str()
        .as_bytes()
        .iter()
        .copied()
        .chain(size.to_le_bytes())
        .chain(date.to_le_bytes()));
    cache.join("stills").join(format!("{key:016x}"))
}

/// The stills of a video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stills {
    /// Its first frame, at its size: the wallpaper's `path`.
    pub still: PathBuf,
    /// Its preview's frames, in order.
    pub previews: Vec<PathBuf>,
}

/// The stills of `video` already made in `cache`, if any.
pub fn read(cache: &Path, video: &Path) -> Option<Stills> {
    let dir = stills_dir(cache, video);
    let still = dir.join("still.png");
    if !still.is_file() {
        return None;
    }
    let mut previews: Vec<PathBuf> = fs::read_dir(dir.join("preview"))
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|e| e == "png"))
                .collect()
        })
        .unwrap_or_default();
    previews.sort();
    previews.truncate(PREVIEW_FRAMES);
    Some(Stills { still, previews })
}

/// Why the stills of a video could not be made.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("mpv is not installed")]
    NoPlayer,
    #[error("not a video mpv can read")]
    NotAVideo,
    #[error("{0}")]
    Io(#[from] io::Error),
}

/// The first program of `PATH` named `name`.
fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

/// Makes the stills of `video` in `cache` with mpv (blocking: off the interface thread), or
/// reads those already made.
pub fn make(cache: &Path, video: &Path) -> Result<Stills, Error> {
    if let Some(stills) = read(cache, video) {
        return Ok(stills);
    }
    if !video.is_file() {
        return Err(Error::NotAVideo);
    }
    let mpv = which("mpv").ok_or(Error::NoPlayer)?;
    let dir = stills_dir(cache, video);
    let work = dir.with_extension("making");
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(work.join("preview"))?;
    let made = work.join("00000001.png");
    // A second try: a loaded machine's mpv failing once must not make a video unreadable
    // (a download said unreadable is removed).
    let first = (0..2).any(|_| run(&mpv, video, &work, &["--frames=1"]) && made.is_file());
    let filter = format!("--vf=fps={PREVIEW_FPS},scale={PREVIEW_WIDTH}:-2");
    let frames = format!("--frames={PREVIEW_FRAMES}");
    let preview = run(&mpv, video, &work.join("preview"), &[&frames, &filter]);
    if !first {
        let _ = fs::remove_dir_all(&work);
        return Err(Error::NotAVideo);
    }
    fs::rename(made, work.join("still.png"))?;
    // Without its preview (mpv's filters refused it), the tile stays still.
    if !preview {
        let _ = fs::remove_dir_all(work.join("preview"));
    }
    let _ = fs::remove_dir_all(&dir);
    fs::rename(&work, &dir)?;
    read(cache, video).ok_or(Error::NotAVideo)
}

/// Runs mpv on `video`, its frames written as PNG into `out` with `extra`'s options, in the
/// sandbox when there is one (the video and `out` seen even in `/tmp`, which it replaces);
/// `false` if it failed or took too long.
fn run(mpv: &Path, video: &Path, out: &Path, extra: &[&str]) -> bool {
    let options = [
        "--no-config",
        "--load-scripts=no",
        "--ytdl=no",
        "--access-references=no",
        "--load-unsafe-playlists=no",
        "--audio=no",
        "--sub=no",
        "--hwdec=no",
        "--untimed",
        "--loop-file=no",
        "--msg-level=all=error",
        "--vo=image",
        "--vo-image-format=png",
    ];
    let mut command = match which("bwrap") {
        Some(bwrap) => {
            let mut command = Command::new(bwrap);
            command
                .args(["--ro-bind", "/", "/", "--dev", "/dev", "--proc", "/proc"])
                .args(["--tmpfs", "/tmp", "--ro-bind-try"])
                .arg(video)
                .arg(video)
                .arg("--bind")
                .arg(out)
                .arg(out)
                .args(["--unshare-all", "--die-with-parent", "--new-session", "--"])
                .arg(mpv);
            command
        }
        None => Command::new(mpv),
    };
    command
        .args(options)
        .arg(format!("--vo-image-outdir={}", out.display()))
        .args(extra)
        .arg("--")
        .arg(video)
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("WAYLAND_SOCKET")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let Ok(mut child) = command.spawn() else {
        return false;
    };
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) if started.elapsed() < TIMEOUT => {
                std::thread::sleep(Duration::from_millis(20));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("wallpaper-video-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_cache_and_the_key_of_a_video() {
        let var = |home: &'static str| move |k: &str| (k == "HOME").then(|| OsString::from(home));
        assert_eq!(
            cache_dir(var("/home/me")),
            Some(PathBuf::from("/home/me/.cache/sherlockos/wallpaper-videos"))
        );
        assert_eq!(cache_dir(var("relative")), None);
        let dir = temp_dir("key");
        let video = dir.join("a.mp4");
        fs::write(&video, b"one").unwrap();
        let first = stills_dir(&dir, &video);
        assert_eq!(first, stills_dir(&dir, &video));
        // The same video changed in place: new stills.
        fs::write(&video, b"other").unwrap();
        assert_ne!(first, stills_dir(&dir, &video));
        assert!(is_video(Path::new("/v/A.MP4")) && is_video(Path::new("/v/a.gif")));
        assert!(!is_video(Path::new("/v/a.png")));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn what_is_not_a_video_has_no_stills() {
        let dir = temp_dir("broken");
        let video = dir.join("broken.webm");
        fs::write(&video, b"not a video").unwrap();
        match make(&dir.join("cache"), &video) {
            Err(Error::NotAVideo | Error::NoPlayer) => {}
            other => panic!("{other:?}"),
        }
        assert!(read(&dir.join("cache"), &video).is_none());
        assert!(matches!(
            make(&dir, &dir.join("missing.mp4")),
            Err(Error::NotAVideo | Error::NoPlayer)
        ));
        fs::remove_dir_all(&dir).unwrap();
    }

    /// A video made by ffmpeg: mpv makes its still and its preview, read back afterwards.
    #[test]
    fn mpv_makes_the_still_and_the_preview_of_a_video() {
        let (Some(ffmpeg), Some(_)) = (which("ffmpeg"), which("mpv")) else {
            assert!(
                std::env::var_os("CI").is_none(),
                "the CI installs mpv and ffmpeg: the stills must be made"
            );
            eprintln!("no mpv or no ffmpeg: no stills made");
            return;
        };
        let dir = temp_dir("stills");
        let video = dir.join("pattern.webm");
        let made = Command::new(ffmpeg)
            .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi"])
            .args(["-i", "testsrc2=size=160x100:rate=25:duration=3"])
            .args(["-c:v", "libvpx-vp9", "-b:v", "200k", "-an"])
            .arg(&video)
            .status()
            .unwrap();
        assert!(made.success());
        let cache = dir.join("cache");
        let stills = make(&cache, &video).unwrap();
        assert!(stills.still.is_file());
        assert!(stills.still.starts_with(&cache));
        assert_eq!(stills.previews.len(), PREVIEW_FRAMES);
        assert_eq!(read(&cache, &video), Some(stills));
        fs::remove_dir_all(&dir).unwrap();
    }
}
