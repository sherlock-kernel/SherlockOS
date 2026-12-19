//! Thumbnails of the installed wallpapers, for the picker of the Appearance page: the smallest
//! variant of each, decoded and reduced off the interface thread.

use std::path::{Path, PathBuf};

use desktop_config::wallpaper;
use sherlock_ui::control_room::{THUMBNAIL_SCALE, WALLPAPER_TILE, WALLPAPER_TILE_MAX};
use sherlock_ui::wallpapers;

/// A thumbnail: its pixels, RGBA, row by row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thumbnail {
    pub id: &'static str,
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    /// The accent colour drawn from it (lot PZ-01), for « Celle du fond d'écran ».
    pub accent: appearance_config::Rgb,
}

/// The wallpapers of the collection that are installed in `dirs`, in the picker's order.
pub fn installed(dirs: &[PathBuf]) -> Vec<&'static wallpapers::Wallpaper> {
    wallpapers::ALL
        .iter()
        .filter(|w| wallpaper::find(w.id, dirs).is_some())
        .collect()
}

/// What the picker shows: the installed wallpapers, found once, and their thumbnails.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loaded {
    pub installed: Vec<&'static wallpapers::Wallpaper>,
    pub thumbnails: Vec<Thumbnail>,
}

/// The installed wallpapers and the thumbnail of each: off the interface thread, which never
/// looks at the folders itself. One that cannot be read is left out, and goes to the log: the
/// picker shows its name on a plain tile.
pub fn load(dirs: &[PathBuf]) -> Loaded {
    let installed = installed(dirs);
    let thumbnails = installed
        .iter()
        .filter_map(|w| {
            let folder = wallpaper::find(w.id, dirs)?;
            match read(w.id, &folder) {
                Ok(thumbnail) => Some(thumbnail),
                Err(error) => {
                    tracing::warn!(%error, folder = %folder.display(), "no wallpaper thumbnail");
                    None
                }
            }
        })
        .collect();
    Loaded {
        installed,
        thumbnails,
    }
}

fn read(id: &'static str, folder: &Path) -> Result<Thumbnail, image::ImageError> {
    let smallest = wallpaper::variants(folder)?
        .into_iter()
        .next()
        .ok_or_else(|| std::io::Error::other("no variant"))?;
    // A photo the right way up, as its EXIF tag asks (lot Q-304).
    let reader = image::ImageReader::open(&smallest.path)?.with_guessed_format()?;
    let picture = sherlock_ui::photo::decode(reader, image::Limits::default())?.to_rgba8();
    let (width, height) = size();
    let small = image::imageops::thumbnail(&picture, width, height);
    let pixels = small.into_raw();
    let accent = appearance_config::Rgb::of(sherlock_ui::color::accent_from_pixels(&pixels));
    Ok(Thumbnail {
        id,
        width,
        height,
        pixels,
        accent,
    })
}

/// Pixels of a thumbnail: the widest tile, at `THUMBNAIL_SCALE`.
pub fn size() -> (u32, u32) {
    let width = WALLPAPER_TILE_MAX * THUMBNAIL_SCALE;
    (
        width as u32,
        (width * WALLPAPER_TILE.1 / WALLPAPER_TILE.0) as u32,
    )
}

/// The thumbnail of an image of the user's (lot PZ-03): its path, its pixels and its accent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Own {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    pub accent: appearance_config::Rgb,
}

/// The thumbnails of the user's images, off the interface thread; one that cannot be read is
/// left out and goes to the log. The image comes from the user: a regular file of `MAX_FILE`
/// bytes at most, decoded with bounded sides and memory, the bounds of the lock screen's
/// picture (`desktop_config::lock_background`).
pub fn own(paths: &[PathBuf]) -> Vec<Own> {
    paths
        .iter()
        .filter_map(|path| match read_own(path) {
            Ok(own) => Some(own),
            Err(error) => {
                tracing::warn!(%error, path = %path.display(), "no thumbnail of an own image");
                None
            }
        })
        .collect()
}

/// The bounds of a picture of the user's, those of the lock screen's.
const MAX_FILE: u64 = 64 * 1024 * 1024;
const MAX_SIDE: u32 = 16_384;
const MAX_ALLOC: u64 = 256 * 1024 * 1024;

fn read_own(path: &Path) -> Result<Own, image::ImageError> {
    let meta = std::fs::metadata(path)?;
    if !meta.is_file() || meta.len() > MAX_FILE {
        return Err(std::io::Error::other("not a picture file of a sensible size").into());
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_ALLOC);
    let reader = image::ImageReader::open(path)?.with_guessed_format()?;
    let (width, height) = size();
    // Filled as `cover` shows it, as the tiles of the collection.
    let picture = sherlock_ui::photo::decode(reader, limits)?
        .resize_to_fill(width, height, image::imageops::FilterType::Triangle)
        .to_rgba8();
    let pixels = picture.into_raw();
    let accent = appearance_config::Rgb::of(sherlock_ui::color::accent_from_pixels(&pixels));
    Ok(Own {
        path: path.to_owned(),
        width,
        height,
        pixels,
        accent,
    })
}

/// A video of the user's in the picker (lot PZ-15): the thumbnail of its still, and the frames
/// of its preview, played while the pointer stays over its tile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Video {
    pub video: PathBuf,
    pub still: Own,
    pub preview: Vec<PathBuf>,
}

/// The tiles of the user's videos, off the interface thread: their stills made by mpv in its
/// sandbox when they are not in `cache` yet (`desktop_config::wallpaper_video`). One that cannot
/// be read is left out and goes to the log.
pub fn videos(cache: &Path, paths: &[PathBuf]) -> Vec<Video> {
    use desktop_config::wallpaper_video;
    paths
        .iter()
        .filter_map(|video| {
            let stills = wallpaper_video::make(cache, video)
                .inspect_err(|error| {
                    tracing::warn!(%error, video = %video.display(), "no still of a video");
                })
                .ok()?;
            let still = read_own(&stills.still)
                .inspect_err(|error| tracing::warn!(%error, "no thumbnail of a video's still"))
                .ok()?;
            Some(Video {
                video: video.clone(),
                still,
                preview: stills.previews,
            })
        })
        .collect()
}
