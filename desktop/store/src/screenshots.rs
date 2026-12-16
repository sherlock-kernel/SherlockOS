//! The screenshots of a sheet (lot ST-05, ADR 0065 « Screenshots and the network »): from
//! Flathub's mirror only (`https://dl.flathub.org/media/`, as the catalog keeps them), fetched
//! when a sheet opens and only then, by `curl` without its configuration (`-q`), without cookies,
//! without `Referer`, with a generic `User-Agent`, over HTTPS without a redirection, each bounded
//! in bytes and time; kept in `$XDG_CACHE_HOME/sherlockos/store/screenshots` within
//! `CACHE_BYTES`, the oldest dropped first; decoded within `sherlock_ui::raster`'s bounds and drawn
//! at most `SIDE` pixels wide.

use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::time::Duration;

use app_catalog::{Component, ScreenshotImage};
use iced::widget::image;

use crate::system::{self, Paths};

/// The only address screenshots come from.
pub const MIRROR: &str = "https://dl.flathub.org/media/";
/// Most screenshots of a sheet.
pub const MOST: usize = 4;
/// Most bytes of one, as downloaded.
pub const MOST_BYTES: u64 = 4 * 1024 * 1024;
/// Most bytes the cache keeps: past it, the oldest files go.
pub const CACHE_BYTES: u64 = 64 * 1024 * 1024;
/// The width a screenshot is chosen for and drawn at most, in pixels (twice the sheet's).
pub const SIDE: u32 = 1248;
/// How long one may take.
const TIMEOUT: Duration = Duration::from_secs(30);
/// What `curl` says it is: nothing of the user, nothing of the machine.
const USER_AGENT: &str = "Mozilla/5.0";

/// The images to show of an application: those of its first offer that has any (Flathub's for
/// an application of both sources, ADR 0065), the default one first, `MOST` at most; for each,
/// its smallest image at least `SIDE` wide, else its largest.
pub fn chosen(components: &[&Component]) -> Vec<ScreenshotImage> {
    let Some(component) = components.iter().find(|c| !c.screenshots.is_empty()) else {
        return Vec::new();
    };
    let mut shots: Vec<_> = component.screenshots.iter().collect();
    shots.sort_by_key(|s| !s.default);
    shots
        .into_iter()
        .filter_map(|shot| {
            let images = shot.images.iter().filter(|i| i.url.starts_with(MIRROR));
            let wide: Vec<_> = images.clone().filter(|i| i.width >= SIDE).collect();
            match wide.into_iter().min_by_key(|i| i.width) {
                Some(image) => Some(image.clone()),
                None => images.max_by_key(|i| i.width).cloned(),
            }
        })
        .take(MOST)
        .collect()
}

/// The cache's name of `url`: its path on the mirror, `/` made `_`; `None` for anything else
/// (another host, a character that is not a file name's).
pub fn file_name(url: &str) -> Option<String> {
    let path = url.strip_prefix(MIRROR)?;
    let fine = !path.is_empty()
        && path.len() <= 200
        && !path.contains("..")
        && path
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/'));
    fine.then(|| path.replace('/', "_"))
}

/// A screenshot drawn: its pixels, its size.
#[derive(Debug, Clone)]
pub struct Drawn {
    pub handle: image::Handle,
    pub width: u32,
    pub height: u32,
}

/// The screenshot at `url`: from the cache, else downloaded into it; then drawn. `None` when it
/// cannot be had or is not a picture. Blocking: a task runs it.
pub fn fetch(paths: &Paths, url: &str) -> Option<Drawn> {
    let name = file_name(url)?;
    let dir = paths.screenshots.as_ref()?;
    let file = dir.join(&name);
    if !file.is_file() {
        download(paths, dir, &file, url)?;
    }
    let drawn = draw(&file);
    if drawn.is_none() {
        let _ = std::fs::remove_file(&file);
    }
    drawn
}

/// Downloads `url` to `file`, through a file beside it renamed: never half of one.
fn download(paths: &Paths, dir: &Path, file: &Path, url: &str) -> Option<()> {
    std::fs::create_dir_all(dir).ok()?;
    let part = file.with_extension("part");
    let part_name = part.to_str()?;
    let most = MOST_BYTES.to_string();
    let seconds = TIMEOUT.as_secs().to_string();
    let args = [
        "-q",
        "--silent",
        "--fail",
        "--proto",
        "=https",
        "--max-redirs",
        "0",
        "--max-time",
        &seconds,
        "--max-filesize",
        &most,
        "--user-agent",
        USER_AGENT,
        "--output",
        part_name,
        "--",
        url,
    ];
    let said = system::run(&paths.curl, &args, TIMEOUT + Duration::from_secs(5), 0);
    let size = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    if !said.is_some_and(|s| s.success) || size == 0 || size > MOST_BYTES {
        tracing::info!(%url, "a screenshot was not downloaded");
        let _ = std::fs::remove_file(&part);
        return None;
    }
    std::fs::rename(&part, file).ok()?;
    prune(dir, CACHE_BYTES);
    Some(())
}

/// Drops the oldest files of `dir` until it holds `most` bytes at most.
pub fn prune(dir: &Path, most: u64) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = read
        .flatten()
        .filter_map(|entry| {
            let meta = entry.metadata().ok().filter(|m| m.is_file())?;
            Some((meta.modified().ok()?, meta.len(), entry.path()))
        })
        .collect();
    let mut total: u64 = files.iter().map(|(_, len, _)| len).sum();
    files.sort();
    for (_, len, path) in files {
        if total <= most {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total -= len;
        }
    }
}

/// Decodes the picture at `file` (PNG or JPEG), within `sherlock_ui::raster`'s bounds, at most
/// `SIDE` wide.
pub fn draw(file: &Path) -> Option<Drawn> {
    use sherlock_ui::raster::{MAX_PICTURE_BYTES, MAX_PICTURE_SIDE};
    let bytes = std::fs::read(file).ok()?;
    if bytes.len() as u64 > MOST_BYTES.max(MAX_PICTURE_BYTES) {
        return None;
    }
    let reader = ::image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = ::image::Limits::default();
    limits.max_image_width = Some(MAX_PICTURE_SIDE);
    limits.max_image_height = Some(MAX_PICTURE_SIDE);
    limits.max_alloc = Some(256 * 1024 * 1024);
    // The right way up, as the EXIF tag of a photo asks (lot Q-304).
    let mut picture = sherlock_ui::photo::decode(reader, limits).ok()?;
    if picture.width() > SIDE {
        let height = (u64::from(picture.height()) * u64::from(SIDE) / u64::from(picture.width()))
            .max(1) as u32;
        picture = picture.resize_exact(SIDE, height, ::image::imageops::FilterType::Triangle);
    }
    let rgba = picture.into_rgba8();
    let (width, height) = rgba.dimensions();
    Some(Drawn {
        handle: image::Handle::from_rgba(width, height, rgba.into_raw()),
        width,
        height,
    })
}

#[cfg(test)]
mod tests {
    use app_catalog::Screenshot;

    use super::*;

    fn image(url: &str, width: u32, thumbnail: bool) -> ScreenshotImage {
        ScreenshotImage {
            url: url.to_owned(),
            width,
            height: width * 9 / 16,
            thumbnail,
        }
    }

    #[test]
    fn the_images_are_flathubs_the_default_first_wide_enough() {
        let m = |p: &str| format!("{MIRROR}{p}");
        let shots = vec![
            Screenshot {
                default: false,
                images: vec![image(&m("b/624.png"), 624, true)],
            },
            Screenshot {
                default: true,
                images: vec![
                    image(&m("a/src.png"), 1920, false),
                    image(&m("a/624.png"), 624, true),
                    image(&m("a/1248.png"), 1248, true),
                    image("https://example.org/a.png", 1300, true),
                ],
            },
        ];
        let mut component = test_component();
        component.screenshots = shots;
        let none = test_component();
        let chosen = chosen(&[&none, &component]);
        let urls: Vec<&str> = chosen.iter().map(|i| i.url.as_str()).collect();
        assert_eq!(urls, [m("a/1248.png"), m("b/624.png")]);

        assert_eq!(
            file_name(&m("ab/cd/org.gimp.GIMP/1.png")).as_deref(),
            Some("ab_cd_org.gimp.GIMP_1.png")
        );
        assert_eq!(file_name("https://example.org/media/a.png"), None);
        assert_eq!(file_name(&m("a/../../x.png")), None);
        assert_eq!(file_name(&m("a b.png")), None);
    }

    fn test_component() -> Component {
        let xml = "<components><component type=\"desktop-application\"><id>a.b.C</id>\
                   <name>C</name></component></components>";
        app_catalog::parse_collection(
            xml.as_bytes(),
            &app_catalog::Source::Flathub,
            None,
            &app_catalog::Bounds::default(),
            "C",
        )
        .unwrap()
        .components
        .remove(0)
    }

    #[test]
    fn the_cache_keeps_its_bound_the_oldest_going_first() {
        let dir = std::env::temp_dir().join(format!("store-shots-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["1", "2", "3"] {
            std::fs::write(dir.join(name), [0u8; 100]).unwrap();
            std::thread::sleep(Duration::from_millis(20));
        }
        prune(&dir, 250);
        assert!(!dir.join("1").exists() && dir.join("2").exists() && dir.join("3").exists());
        std::fs::write(dir.join("bad.png"), b"not a picture").unwrap();
        assert!(draw(&dir.join("bad.png")).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
