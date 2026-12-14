//! The applications SherlockOS's store can show, read from the AppStream catalogs on the disk
//! (ADR 0065, lot ST-01): Arch's `archlinux-appstream-data`, the `flathub` remote's data kept by
//! flatpak, and the metainfo files of our own programs.
//!
//! Only components of type `desktop-application` (and the legacy `desktop`) are kept. Every
//! catalog is untrusted input: its size, its count of components, each field and each list are
//! bounded ([`Bounds`]); what goes over a bound is truncated or skipped, never a panic. Nothing
//! here touches the network nor runs a program. See `docs/store.md`.

mod index;
mod installed;
mod merge;
mod parse;
mod text;

pub use index::{Catalog, Locations, load_catalog};
pub use installed::{Installation, Installed};
pub use merge::{App, Offer, merge};

use std::cell::Cell;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use serde::{Deserialize, Serialize};

/// Where an application comes from.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Source {
    /// Our own programs' metainfo files: part of the base or of a module.
    #[default]
    SherlockOs,
    /// A repository of Arch Linux (`core`, `extra`, `multilib`).
    Arch {
        /// The repository's name.
        repo: String,
    },
    /// The `flathub` remote.
    Flathub,
}

/// The limits put on a catalog. Over them, the rest is truncated or skipped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bounds {
    /// The most bytes read from a compressed catalog's file.
    pub max_compressed: u64,
    /// The most bytes of XML read, after decompression.
    pub max_decompressed: u64,
    /// The most applications kept from one catalog.
    pub max_components: usize,
    /// The most bytes of one field (an id, a name, a summary, a URL…).
    pub max_field: usize,
    /// The most bytes of text of one description.
    pub max_description: usize,
    /// The most items of one list: categories, keywords, icons, screenshots, the images of one
    /// screenshot, the blocks of a description, the items of one of its lists.
    pub max_items: usize,
}

impl Default for Bounds {
    /// Several times what Flathub's and Arch's catalogs held when measured (`docs/store.md`).
    fn default() -> Self {
        Self {
            max_compressed: 64 << 20,
            max_decompressed: 256 << 20,
            max_components: 20_000,
            max_field: 1024,
            max_description: 16 << 10,
            max_items: 64,
        }
    }
}

/// One application of a catalog.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Component {
    /// The AppStream id (`org.gimp.GIMP`).
    pub id: String,
    /// The name, in the locale asked if the catalog has it, otherwise untranslated.
    pub name: String,
    /// The summary, chosen as the name; empty when the catalog has none.
    pub summary: String,
    /// The description, as data: paragraphs and lists of plain, emphasized and code text.
    pub description: Vec<Block>,
    /// The desktop entry it installs (`gimp.desktop`).
    pub desktop_id: Option<String>,
    /// Arch's package that holds it (`<pkgname>`).
    pub pkgname: Option<String>,
    /// The Flatpak reference (`app/org.gimp.GIMP/x86_64/stable`).
    pub bundle: Option<String>,
    /// The icons the catalog keeps on the disk, as paths under its icon folder.
    pub icons: Vec<CachedIcon>,
    /// The icon theme's name for it (`<icon type="stock">`).
    pub stock_icon: Option<String>,
    /// freedesktop categories (`Graphics`).
    pub categories: Vec<String>,
    /// Search words, in the locale asked if the catalog has them.
    pub keywords: Vec<String>,
    /// The SPDX expression of its licence.
    pub license: Option<String>,
    /// Its licence says `LicenseRef-proprietary`.
    pub proprietary: bool,
    /// The developer's name.
    pub developer: Option<String>,
    /// Its homepage, `http` or `https` only.
    pub homepage: Option<String>,
    /// Screenshots on Flathub's mirror only (`https://dl.flathub.org/media/`).
    pub screenshots: Vec<Screenshot>,
    /// Flathub's « verified » mark; never set for another source.
    pub verified: bool,
    /// AppStream's end of life (`date_eol`), as the catalog writes it.
    pub end_of_life: Option<String>,
    /// Its latest release, in seconds since 1970 (`<release timestamp>` or its `date`): the
    /// store's « Nouveautés » (lot ST-06).
    #[serde(default)]
    pub released: Option<u64>,
    /// The catalog it was read from.
    pub source: Source,
}

impl Component {
    /// The smallest cached icon on the disk at least `size` pixels wide, otherwise the largest
    /// there: a catalog names sizes its folder may lack (flatpak keeps `64x64` and `128x128`).
    pub fn icon_path(&self, size: u32) -> Option<&Path> {
        let pixels = |icon: &CachedIcon| icon.width.saturating_mul(icon.scale);
        let there: Vec<&CachedIcon> = self
            .icons
            .iter()
            .filter(|icon| icon.path.is_file())
            .collect();
        let at_least = there
            .iter()
            .filter(|icon| pixels(icon) >= size)
            .min_by_key(|icon| pixels(icon));
        at_least
            .or_else(|| there.iter().max_by_key(|icon| pixels(icon)))
            .map(|icon| icon.path.as_path())
    }
}

/// A block of a description.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Block {
    /// `<p>`.
    Paragraph(Vec<Inline>),
    /// `<ul>` or `<ol>`, each item its runs of text.
    List {
        /// `<ol>`.
        ordered: bool,
        /// The `<li>`.
        items: Vec<Vec<Inline>>,
    },
}

/// A run of text in a description.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inline {
    /// How it is drawn.
    pub style: Style,
    /// The text, its spaces collapsed.
    pub text: String,
}

/// The only styles drawn; every other element's text is plain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Style {
    /// Plain text.
    Plain,
    /// `<em>`.
    Emphasis,
    /// `<code>`.
    Code,
}

/// An icon file of a catalog (`<icon type="cached">`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CachedIcon {
    /// Width in pixels at scale 1.
    pub width: u32,
    /// Height in pixels at scale 1.
    pub height: u32,
    /// 1, or 2 for `@2` folders.
    pub scale: u32,
    /// `<icon folder>/<width>x<height>[@<scale>]/<file>`. Arch's are JPEG XL (`.jxl`),
    /// Flathub's PNG.
    pub path: PathBuf,
}

/// A screenshot: its images, all on Flathub's mirror.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Screenshot {
    /// `type="default"`.
    pub default: bool,
    /// The source and its thumbnails.
    pub images: Vec<ScreenshotImage>,
}

/// One image of a screenshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenshotImage {
    /// `https://dl.flathub.org/media/…`.
    pub url: String,
    /// Pixels, 0 when not given.
    pub width: u32,
    /// Pixels, 0 when not given.
    pub height: u32,
    /// `type="thumbnail"`; otherwise the source.
    pub thumbnail: bool,
}

/// A catalog's file, where its icons are, and what it is the catalog of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogFile {
    /// The collection: gzip XML or plain XML.
    pub path: PathBuf,
    /// The folder of its cached icons (`<size>/<file>` under it).
    pub icon_dir: PathBuf,
    /// Its source.
    pub source: Source,
}

/// The applications of one catalog.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Collection {
    /// The applications kept, in the catalog's order.
    pub components: Vec<Component>,
    /// Components left out: another type, a `merge`, no id or no name.
    pub skipped: usize,
    /// A bound cut the catalog short: its size or its count of applications.
    pub truncated: bool,
}

/// Why a catalog could not be read.
#[derive(Debug)]
pub enum CatalogError {
    /// The file could not be opened or read.
    Io(io::Error),
    /// Not well-formed XML (at a byte of the decompressed text).
    Xml {
        /// The byte where the reader stopped.
        position: u64,
        /// quick-xml's message.
        message: String,
    },
}

impl std::fmt::Display for CatalogError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => write!(f, "cannot read the catalog: {error}"),
            Self::Xml { position, message } => {
                write!(f, "malformed catalog at byte {position}: {message}")
            }
        }
    }
}

impl std::error::Error for CatalogError {}

impl From<io::Error> for CatalogError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// Reads a catalog's file, gzip or plain XML, within `bounds`. `locale` is the session's
/// (`fr_FR.UTF-8`): its translations first, the untranslated text otherwise.
pub fn read_catalog(
    file: &CatalogFile,
    bounds: &Bounds,
    locale: &str,
) -> Result<Collection, CatalogError> {
    let cut = Rc::new(Cell::new(false));
    let raw = Limited {
        inner: File::open(&file.path)?,
        left: bounds.max_compressed,
        cut: Rc::clone(&cut),
    };
    let mut raw = BufReader::new(raw);
    let gzip = raw.fill_buf()?.starts_with(&[0x1f, 0x8b]);
    let xml: Box<dyn Read> = if gzip {
        Box::new(flate2::bufread::GzDecoder::new(raw))
    } else {
        Box::new(raw)
    };
    let xml = Limited {
        inner: xml,
        left: bounds.max_decompressed,
        cut: Rc::clone(&cut),
    };
    let options = parse::Options {
        source: &file.source,
        icon_dir: Some(&file.icon_dir),
        bounds,
        locale,
    };
    parse::parse(BufReader::new(xml), &options, &cut)
}

/// Parses a collection or a metainfo file from XML already in memory or a stream; the size of
/// what `xml` gives is the caller's to bound.
pub fn parse_collection(
    xml: impl BufRead,
    source: &Source,
    icon_dir: Option<&Path>,
    bounds: &Bounds,
    locale: &str,
) -> Result<Collection, CatalogError> {
    let options = parse::Options {
        source,
        icon_dir,
        bounds,
        locale,
    };
    parse::parse(xml, &options, &Cell::new(false))
}

/// The most bytes read from one metainfo file.
pub const MAX_METAINFO: u64 = 1 << 20;

/// Reads one of our programs' metainfo files (`/usr/share/metainfo/<id>.metainfo.xml`), at most
/// [`MAX_METAINFO`] bytes. `None` when it is not an application or is longer.
pub fn read_metainfo(
    path: &Path,
    bounds: &Bounds,
    locale: &str,
) -> Result<Option<Component>, CatalogError> {
    let cut = Rc::new(Cell::new(false));
    let file = Limited {
        inner: File::open(path)?,
        left: MAX_METAINFO,
        cut: Rc::clone(&cut),
    };
    let options = parse::Options {
        source: &Source::SherlockOs,
        icon_dir: None,
        bounds,
        locale,
    };
    let collection = parse::parse(BufReader::new(file), &options, &cut)?;
    Ok(collection
        .components
        .into_iter()
        .next()
        .filter(|_| !collection.truncated))
}

/// Arch's catalogs as `archlinux-appstream-data` installs them under `root` (`/` on a system):
/// `usr/share/swcatalog/xml/<repo>.xml.gz`, icons in `usr/share/swcatalog/icons/archlinux-arch-<repo>`.
pub fn arch_catalogs(root: &Path) -> Vec<CatalogFile> {
    let catalog = root.join("usr/share/swcatalog");
    ["core", "extra", "multilib"]
        .into_iter()
        .map(|repo| CatalogFile {
            path: catalog.join(format!("xml/{repo}.xml.gz")),
            icon_dir: catalog.join(format!("icons/archlinux-arch-{repo}")),
            source: Source::Arch {
                repo: repo.to_owned(),
            },
        })
        .collect()
}

/// The `flathub` remote's catalog in the system installation under `root`:
/// `var/lib/flatpak/appstream/flathub/<arch>/active/appstream.xml.gz` and its `icons`.
pub fn flathub_system_catalog(root: &Path, arch: &str) -> CatalogFile {
    flathub_catalog(&root.join("var/lib/flatpak"), arch)
}

/// The same in a user's installation: `<home>/.local/share/flatpak/appstream/flathub/…`.
pub fn flathub_user_catalog(home: &Path, arch: &str) -> CatalogFile {
    flathub_catalog(&home.join(".local/share/flatpak"), arch)
}

fn flathub_catalog(installation: &Path, arch: &str) -> CatalogFile {
    let active = installation
        .join("appstream/flathub")
        .join(arch)
        .join("active");
    CatalogFile {
        path: active.join("appstream.xml.gz"),
        icon_dir: active.join("icons"),
        source: Source::Flathub,
    }
}

/// The folder of the metainfo files under `root`: `usr/share/metainfo`.
pub fn metainfo_dir(root: &Path) -> PathBuf {
    root.join("usr/share/metainfo")
}

/// flatpak's name of this machine's architecture (`x86_64`, `aarch64`).
pub fn flatpak_arch() -> &'static str {
    match std::env::consts::ARCH {
        "x86" => "i386",
        "arm" => "arm",
        other => other,
    }
}

/// A reader that stops at a count of bytes and says so in `cut`.
struct Limited<R> {
    inner: R,
    left: u64,
    cut: Rc<Cell<bool>>,
}

impl<R: Read> Read for Limited<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.left == 0 {
            // One byte more tells a file exactly at the bound from a longer one.
            let mut probe = [0u8; 1];
            if self.inner.read(&mut probe)? > 0 {
                self.cut.set(true);
                return Err(io::Error::other("over the bound"));
            }
            return Ok(0);
        }
        let most = buf
            .len()
            .min(usize::try_from(self.left).unwrap_or(usize::MAX));
        let read = self.inner.read(&mut buf[..most])?;
        self.left -= read as u64;
        Ok(read)
    }
}
