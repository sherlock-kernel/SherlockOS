//! A video wallpaper from a link (lot PZ-16): downloaded once with yt-dlp into the cache of the
//! video wallpapers, never streamed. The link and the file are untrusted: only `http` and
//! `https` links, given after `--`; yt-dlp runs without any configuration, cookies, plugins or
//! playlist, in bubblewrap's sandbox when it is installed (the network, but the home folder
//! hidden and only its own folder writable), the video alone (no sound), at most as tall as the
//! largest screen and `MAX_BYTES` big. What it wrote is kept only if it is a regular file of its
//! folder with a video's extension; the caller then has its stills made, which mpv refuses for a
//! file that is not a video.

use std::{
    ffi::OsString,
    fs,
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
};

use crate::wallpaper_video;

/// The downloader.
pub const PROGRAM: &str = "yt-dlp";

/// The largest video downloaded: 2 GiB.
pub const MAX_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// The longest link taken.
const MAX_LINK: usize = 2048;

/// The height of the video when no screen says its own: 1080 lines.
pub const DEFAULT_HEIGHT: u32 = 1080;

/// Why a link gave no video.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum LinkError {
    #[error("not an http or https link")]
    NotALink,
    #[error("yt-dlp is not installed")]
    NoDownloader,
    #[error("no video at this link")]
    Unavailable,
    #[error("the network did not answer")]
    Network,
    #[error("the video is larger than the limit")]
    TooBig,
    #[error("what was downloaded is not a video")]
    NotAVideo,
    #[error("the download was cancelled")]
    Cancelled,
    #[error("the download failed")]
    Failed,
}

/// The link `text` once checked: trimmed, `http` or `https` with a host, no space nor control
/// character, `MAX_LINK` bytes at most.
pub fn check(text: &str) -> Result<String, LinkError> {
    let link = text.trim();
    let rest = link
        .strip_prefix("https://")
        .or_else(|| link.strip_prefix("http://"))
        .ok_or(LinkError::NotALink)?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let bad = |c: char| c.is_whitespace() || c.is_control();
    if host.is_empty() || link.len() > MAX_LINK || link.chars().any(bad) {
        return Err(LinkError::NotALink);
    }
    Ok(link.to_owned())
}

/// Where the videos downloaded are kept, in the cache of the video wallpapers.
pub fn downloads_dir(cache: &Path) -> PathBuf {
    cache.join("downloads")
}

/// The bytes the videos downloaded take.
pub fn downloads_size(cache: &Path) -> u64 {
    fs::read_dir(downloads_dir(cache))
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter_map(|e| e.metadata().ok())
                .filter(fs::Metadata::is_file)
                .map(|m| m.len())
                .sum()
        })
        .unwrap_or(0)
}

/// The videos downloaded, removed, with their stills; what is not a file is left.
pub fn remove_downloads(cache: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(downloads_dir(cache)) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .filter(|video| {
            let _ = fs::remove_dir_all(wallpaper_video::stills_dir(cache, video));
            fs::remove_file(video).is_ok()
        })
        .collect()
}

/// The height of the largest screen plugged in, from its preferred mode in `drm`
/// (`/sys/class/drm`), or `DEFAULT_HEIGHT`.
pub fn largest_screen_height(drm: &Path) -> u32 {
    let heights = fs::read_dir(drm).into_iter().flatten().filter_map(|entry| {
        let dir = entry.ok()?.path();
        let status = fs::read_to_string(dir.join("status")).ok()?;
        if status.trim() != "connected" {
            return None;
        }
        let modes = fs::read_to_string(dir.join("modes")).ok()?;
        let (_, height) = modes.lines().next()?.split_once('x')?;
        height
            .trim_end_matches(|c: char| !c.is_ascii_digit())
            .parse::<u32>()
            .ok()
    });
    heights.max().unwrap_or(DEFAULT_HEIGHT)
}

/// What yt-dlp prints before a progress line and before the file it wrote.
const PROGRESS: &str = "SHERLOCKOS-PROGRESS";
const FILE: &str = "SHERLOCKOS-FILE";

/// yt-dlp's arguments for `link`, written into `work`, at most `height` lines tall.
pub fn arguments(link: &str, work: &Path, height: u32) -> Vec<OsString> {
    let format = format!(
        "bv[height<=?{height}][vcodec!^=av01]/bv[height<=?{height}]/bv*[height<=?{height}]/b[height<=?{height}]"
    );
    let mut arguments: Vec<OsString> = [
        "--ignore-config",
        "--no-cookies",
        "--no-cookies-from-browser",
        "--no-playlist",
        "--no-exec",
        "--no-cache-dir",
        "--no-mtime",
        "--no-part",
        "--restrict-filenames",
        "--no-warnings",
        "--newline",
        "--progress",
        "--no-simulate",
        "--socket-timeout",
        "30",
        "--max-filesize",
        "2G",
        "--progress-template",
    ]
    .into_iter()
    .map(OsString::from)
    .collect();
    // yt-dlp's output templates, not text shown.
    // check-language: allow-next-line
    arguments.push(format!("download:{PROGRESS} %(progress.downloaded_bytes)s %(progress.total_bytes)s %(progress.total_bytes_estimate)s").into());
    arguments.extend([
        "--print".into(),
        // check-language: allow-next-line
        format!("after_move:{FILE} %(filepath)s").into(),
    ]);
    arguments.extend(["-f".into(), format.into()]);
    let mut paths = OsString::from("home:");
    paths.push(work);
    let mut temp = OsString::from("temp:");
    temp.push(work);
    arguments.extend(["-P".into(), paths, "-P".into(), temp]);
    arguments.extend([
        "-o".into(),
        "%(id)s.%(ext)s".into(),
        "--".into(),
        link.into(),
    ]);
    arguments
}

/// The progress of a line of yt-dlp, from 0 to 100, `None` while the size is unknown; the
/// bytes downloaded.
fn progress(line: &str) -> Option<(Option<u8>, u64)> {
    let mut words = line.strip_prefix(PROGRESS)?.split_whitespace();
    let done: u64 = words.next()?.parse().ok()?;
    let total = words
        .filter_map(|w| w.parse::<f64>().ok())
        .find(|t| *t > 0.0)
        .map(|t| ((done as f64 / t) * 100.0).clamp(0.0, 100.0) as u8);
    Some((total, done))
}

/// What yt-dlp's last words on its error output say.
fn failure(stderr: &str) -> LinkError {
    let said = stderr.to_ascii_lowercase();
    if said.contains("max-filesize") || said.contains("larger than") {
        LinkError::TooBig
    } else if [
        "unable to download",
        "name or service not known",
        "timed out",
        "network is unreachable",
        "temporary failure in name resolution",
    ]
    .iter()
    .any(|w| said.contains(w))
    {
        LinkError::Network
    } else if [
        "unsupported url",
        "unavailable",
        "404",
        "not found",
        "requested format is not available",
        "private video",
    ]
    .iter()
    .any(|w| said.contains(w))
    {
        LinkError::Unavailable
    } else {
        LinkError::Failed
    }
}

/// yt-dlp, the first of `PATH`.
pub fn program() -> Option<PathBuf> {
    which(PROGRAM)
}

/// The first program of `PATH` named `name`.
fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

/// Downloads `link` (checked) into the cache with `program` (yt-dlp), at most `height` lines
/// tall: blocking, off the interface thread. `progress` hears each step, from 0 to 100 (`None`
/// while the size is unknown), and stops the download when it answers `false`. The video is
/// kept as `downloads/<its id>.<ext>`.
pub fn download(
    program: &Path,
    link: &str,
    cache: &Path,
    height: u32,
    mut on_progress: impl FnMut(Option<u8>) -> bool,
) -> Result<PathBuf, LinkError> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let link = check(link)?;
    if !program.is_file() {
        return Err(LinkError::NoDownloader);
    }
    let downloads = downloads_dir(cache);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let work = downloads.join(format!(".work-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).map_err(|_| LinkError::Failed)?;
    let result = run(program, &link, &work, height, &mut on_progress)
        .and_then(|written| keep(&written, &work, &downloads));
    let _ = fs::remove_dir_all(&work);
    result
}

/// Runs yt-dlp in `work`, the file it wrote.
fn run(
    program: &Path,
    link: &str,
    work: &Path,
    height: u32,
    on_progress: &mut impl FnMut(Option<u8>) -> bool,
) -> Result<PathBuf, LinkError> {
    let mut command = match which("bwrap") {
        Some(bwrap) => {
            let mut command = Command::new(bwrap);
            command.args(["--ro-bind", "/", "/", "--dev", "/dev", "--proc", "/proc"]);
            command.args(["--tmpfs", "/tmp"]);
            // The home folder hidden: no cookie, no configuration, nothing of the user's.
            if let Some(home) = std::env::var_os("HOME").filter(|h| Path::new(h).is_absolute()) {
                command.arg("--tmpfs").arg(home);
            }
            command.arg("--bind").arg(work).arg(work);
            command.arg("--ro-bind-try").arg(program).arg(program);
            command.args([
                "--unshare-all",
                "--share-net",
                "--die-with-parent",
                "--new-session",
            ]);
            command.arg("--").arg(program);
            command
        }
        None => Command::new(program),
    };
    command
        .args(arguments(link, work, height))
        .current_dir(work)
        .env("HOME", work)
        .env("XDG_CONFIG_HOME", work)
        .env("XDG_CACHE_HOME", work)
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|_| LinkError::NoDownloader)?;
    let mut stderr = child.stderr.take();
    // Its error output read beside, so that it never fills.
    let said = std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(stderr) = stderr.as_mut() {
            let _ = stderr.take(64 * 1024).read_to_string(&mut text);
        }
        text
    });
    let mut written = None;
    let mut outcome = Ok(());
    if let Some(stdout) = child.stdout.take() {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if let Some((percent, done)) = progress(&line) {
                if done > MAX_BYTES {
                    outcome = Err(LinkError::TooBig);
                } else if !on_progress(percent) {
                    outcome = Err(LinkError::Cancelled);
                }
            } else if let Some(file) = line.strip_prefix(FILE) {
                written = Some(PathBuf::from(file.trim()));
            }
            if outcome.is_err() {
                let _ = child.kill();
                break;
            }
        }
    }
    let status = child.wait().map_err(|_| LinkError::Failed)?;
    let said = said.join().unwrap_or_default();
    outcome?;
    if !status.success() {
        return Err(failure(&said));
    }
    written.ok_or(LinkError::Failed)
}

/// Keeps `written`, if it is a video file of `work` of a sensible size, in `downloads`.
fn keep(written: &Path, work: &Path, downloads: &Path) -> Result<PathBuf, LinkError> {
    let work = work.canonicalize().map_err(|_| LinkError::Failed)?;
    let written = written.canonicalize().map_err(|_| LinkError::NotAVideo)?;
    let meta = fs::symlink_metadata(&written).map_err(|_| LinkError::NotAVideo)?;
    if written.parent() != Some(work.as_path()) || !meta.is_file() {
        return Err(LinkError::NotAVideo);
    }
    if meta.len() > MAX_BYTES {
        return Err(LinkError::TooBig);
    }
    if !wallpaper_video::is_video(&written) {
        return Err(LinkError::NotAVideo);
    }
    let name = written
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let safe = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
    if name.is_empty() || name.starts_with('.') || !name.chars().all(safe) {
        return Err(LinkError::NotAVideo);
    }
    let kept = downloads.join(&name);
    fs::rename(&written, &kept).map_err(|_| LinkError::Failed)?;
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("wallpaper-link-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn only_web_links_are_taken() {
        assert_eq!(
            check("  https://example.org/v?id=1 ").as_deref(),
            Ok("https://example.org/v?id=1")
        );
        assert!(check("http://example.org").is_ok());
        for bad in [
            "file:///etc/passwd",
            "ftp://example.org/a.mp4",
            "-o/tmp/x",
            "https://",
            "https:///path",
            "https://exa mple.org",
            "https://example.org/\n--exec=x",
            "example.org",
        ] {
            assert_eq!(check(bad), Err(LinkError::NotALink), "{bad}");
        }
        assert_eq!(
            check(&format!("https://e.org/{}", "a".repeat(3000))),
            Err(LinkError::NotALink)
        );
    }

    #[test]
    fn yt_dlp_is_told_no_cookies_no_config_and_the_link_last() {
        let arguments = arguments("https://example.org/v", Path::new("/c/w"), 1440);
        let has = |a: &str| arguments.iter().any(|x| x == a);
        for wanted in [
            "--ignore-config",
            "--no-cookies",
            "--no-playlist",
            "--no-exec",
            "--no-cache-dir",
        ] {
            assert!(has(wanted), "{wanted}");
        }
        let n = arguments.len();
        assert_eq!(arguments[n - 2], "--");
        assert_eq!(arguments[n - 1], "https://example.org/v");
        let format = arguments.iter().position(|a| a == "-f").unwrap() + 1;
        let format = arguments[format].to_string_lossy().into_owned();
        assert!(
            format.contains("height<=?1440") && format.starts_with("bv["),
            "{format}"
        );
        assert!(has("home:/c/w") && has("temp:/c/w"));
    }

    #[test]
    fn its_progress_and_its_failures_are_read() {
        assert_eq!(
            progress("SHERLOCKOS-PROGRESS 50 200 NA"),
            Some((Some(25), 50))
        );
        assert_eq!(
            progress("SHERLOCKOS-PROGRESS 50 NA 100"),
            Some((Some(50), 50))
        );
        assert_eq!(progress("SHERLOCKOS-PROGRESS 50 NA NA"), Some((None, 50)));
        assert_eq!(progress("[download] 10%"), None);
        assert_eq!(
            failure("ERROR: Unsupported URL: https://x"),
            LinkError::Unavailable
        );
        assert_eq!(
            failure("ERROR: [youtube] x: Video unavailable"),
            LinkError::Unavailable
        );
        assert_eq!(
            failure("ERROR: Unable to download webpage: timed out"),
            LinkError::Network
        );
        assert_eq!(
            failure("File is larger than max-filesize"),
            LinkError::TooBig
        );
        assert_eq!(failure("ERROR: something"), LinkError::Failed);
    }

    #[test]
    fn the_largest_screen_gives_the_height() {
        let drm = temp_dir("drm");
        for (name, status, mode) in [
            ("card1-DP-1", "connected", "2560x1440\n1920x1080\n"),
            ("card1-HDMI-A-1", "connected", "1920x1080i\n"),
            ("card1-DP-2", "disconnected", "3840x2160\n"),
        ] {
            fs::create_dir_all(drm.join(name)).unwrap();
            fs::write(drm.join(name).join("status"), status).unwrap();
            fs::write(drm.join(name).join("modes"), mode).unwrap();
        }
        assert_eq!(largest_screen_height(&drm), 1440);
        assert_eq!(largest_screen_height(&drm.join("none")), DEFAULT_HEIGHT);
        fs::remove_dir_all(&drm).unwrap();
    }

    /// A fake yt-dlp, a shell script: it says its progress and writes what `body` makes in the
    /// folder of `-P home:`. No network.
    fn fake(dir: &Path, body: &str) -> PathBuf {
        let program = dir.join("yt-dlp");
        let script = format!(
            "#!/bin/sh\nfor a in \"$@\"; do case \"$a\" in home:*) out=\"${{a#home:}}\";; esac; done\n{body}\n"
        );
        fs::write(&program, script).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        program
    }

    #[test]
    fn a_download_is_kept_in_the_cache_with_its_progress() {
        let dir = temp_dir("ok");
        let program = fake(
            &dir,
            "echo 'SHERLOCKOS-PROGRESS 10 100 NA'\necho 'SHERLOCKOS-PROGRESS 100 100 NA'\nprintf video > \"$out/abc_1.webm\"\necho \"SHERLOCKOS-FILE $out/abc_1.webm\"",
        );
        let cache = dir.join("cache");
        let mut seen = Vec::new();
        let kept = download(&program, "https://example.org/v", &cache, 1080, |p| {
            seen.push(p);
            true
        })
        .unwrap();
        assert_eq!(seen, [Some(10), Some(100)]);
        assert_eq!(kept, downloads_dir(&cache).join("abc_1.webm"));
        assert_eq!(fs::read(&kept).unwrap(), b"video");
        assert_eq!(downloads_size(&cache), 5);
        // Nothing else left in the cache.
        assert_eq!(fs::read_dir(downloads_dir(&cache)).unwrap().count(), 1);
        assert_eq!(remove_downloads(&cache), std::slice::from_ref(&kept));
        assert_eq!(downloads_size(&cache), 0);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn what_is_not_a_video_of_its_folder_is_not_kept() {
        let dir = temp_dir("bad");
        let cache = dir.join("cache");
        let outside = dir.join("outside.webm");
        fs::write(&outside, b"x").unwrap();
        for (body, error) in [
            (
                "printf x > \"$out/a.sh\"\necho \"SHERLOCKOS-FILE $out/a.sh\"",
                LinkError::NotAVideo,
            ),
            (
                &format!("echo 'SHERLOCKOS-FILE {}'", outside.display()) as &str,
                LinkError::NotAVideo,
            ),
            (
                "ln -s /etc/hostname \"$out/l.webm\"\necho \"SHERLOCKOS-FILE $out/l.webm\"",
                LinkError::NotAVideo,
            ),
            (
                "echo 'ERROR: Unsupported URL' >&2\nexit 1",
                LinkError::Unavailable,
            ),
            ("exit 0", LinkError::Failed),
        ] {
            let program = fake(&dir, body);
            let got = download(&program, "https://example.org/v", &cache, 1080, |_| true);
            assert_eq!(got, Err(error), "{body}");
            assert_eq!(downloads_size(&cache), 0, "{body}");
        }
        assert!(outside.exists());
        // Cancelled at its first step.
        let program = fake(&dir, "echo 'SHERLOCKOS-PROGRESS 1 100 NA'\nsleep 5");
        let got = download(&program, "https://example.org/v", &cache, 1080, |_| false);
        assert_eq!(got, Err(LinkError::Cancelled));
        assert_eq!(
            download(
                &dir.join("missing"),
                "https://example.org/v",
                &cache,
                1080,
                |_| true
            ),
            Err(LinkError::NoDownloader)
        );
        assert_eq!(
            download(&program, "file:///etc/passwd", &cache, 1080, |_| true),
            Err(LinkError::NotALink)
        );
        fs::remove_dir_all(&dir).unwrap();
    }
}
