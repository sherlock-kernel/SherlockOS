//! The AppStream reader: one pass over the events, no tree, what is not kept skipped whole.

use std::cell::Cell;
use std::io::BufRead;
use std::path::Path;

use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesRef, BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

use crate::text::{self, Field, push_collapsed};
use crate::{
    Block, Bounds, CachedIcon, CatalogError, Collection, Component, Inline, Screenshot,
    ScreenshotImage, Source, Style,
};

pub(crate) struct Options<'a> {
    pub(crate) source: &'a Source,
    pub(crate) icon_dir: Option<&'a Path>,
    pub(crate) bounds: &'a Bounds,
    pub(crate) locale: &'a str,
}

/// AppStream nests six deep at most; deeper elements are skipped.
const MAX_DEPTH: usize = 16;
/// The only host screenshots are kept from (ADR 0065, « Screenshots and the network »).
const FLATHUB_MEDIA: &str = "https://dl.flathub.org/media/";
const VERIFIED: &str = "flathub::verification::verified";

pub(crate) fn parse(
    xml: impl BufRead,
    options: &Options,
    cut: &Cell<bool>,
) -> Result<Collection, CatalogError> {
    let mut reader = Reader::from_reader(xml);
    let mut parser = Parser::new(options);
    let mut buf = Vec::new();
    while !parser.full {
        buf.clear();
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => parser.start(&e),
            Ok(Event::Empty(e)) => {
                parser.start(&e);
                parser.end();
            }
            Ok(Event::End(_)) => parser.end(),
            Ok(Event::Text(e)) => {
                if let Ok(text) = e.xml10_content() {
                    parser.text(&text);
                }
            }
            Ok(Event::CData(e)) => {
                if let Ok(text) = e.xml10_content() {
                    parser.text(&text);
                }
            }
            Ok(Event::GeneralRef(e)) => {
                if let Some(text) = resolve(&e) {
                    parser.text(&text);
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(_) if cut.get() => {
                parser.out.truncated = true;
                break;
            }
            Err(error) => {
                return Err(CatalogError::Xml {
                    position: reader.error_position(),
                    message: error.to_string(),
                });
            }
        }
    }
    parser.out.truncated |= parser.full;
    Ok(parser.out)
}

/// `&amp;` and the four others, `&#233;`; no other entity is defined (a DTD's are ignored).
fn resolve(reference: &BytesRef) -> Option<String> {
    if reference.is_char_ref() {
        return reference
            .resolve_char_ref()
            .ok()
            .flatten()
            .map(String::from);
    }
    resolve_predefined_entity(&reference.decode().ok()?).map(str::to_owned)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tag {
    Top,
    Component,
    Leaf(Leaf),
    Developer,
    Categories,
    Keywords,
    Screenshots,
    Screenshot,
    Releases,
    Custom,
    Description,
    Paragraph,
    List,
    Item,
    Styled(Style),
    /// Any other element of a description: its text is kept, plain.
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Leaf {
    Id,
    Name(u8),
    Summary(u8),
    License,
    Developer(u8),
    Pkgname,
    Bundle,
    DesktopId,
    /// Width, height, scale.
    CachedIcon(u32, u32, u32),
    StockIcon,
    Homepage,
    Category,
    Keyword,
    /// Width, height, a thumbnail.
    Image(u32, u32, bool),
    Verified,
}

/// The value of rank 0 (the full locale), 1 (its language) or 2 (untranslated) seen best.
struct Best<T>(Option<(u8, T)>);

impl<T> Default for Best<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T> Best<T> {
    fn better(&self, rank: u8) -> bool {
        self.0.as_ref().is_none_or(|(best, _)| rank < *best)
    }

    fn offer(&mut self, rank: u8, value: T) {
        if self.better(rank) {
            self.0 = Some((rank, value));
        }
    }

    fn get(self) -> Option<T> {
        self.0.map(|(_, value)| value)
    }
}

/// An application being read: its translated fields apart until the best is known.
struct Builder {
    app: Component,
    name: Best<String>,
    summary: Best<String>,
    description: Best<Vec<Block>>,
    keywords: Best<Vec<String>>,
    developer: Best<String>,
}

/// A description being read, within its budget of bytes.
struct Description {
    rank: u8,
    blocks: Vec<Block>,
    list: Option<(bool, Vec<Vec<Inline>>)>,
    runs: Option<Vec<Inline>>,
    style: Style,
    space: bool,
    budget: usize,
}

impl Description {
    fn push_text(&mut self, s: &str) {
        let Some(runs) = self.runs.as_mut() else {
            return;
        };
        self.space |= s.starts_with(char::is_whitespace);
        if runs.last().is_none_or(|run| run.style != self.style) {
            // The space between two runs goes at the end of the first.
            if let Some(last) = runs.last_mut().filter(|_| self.space && self.budget > 0) {
                last.text.push(' ');
                self.budget -= 1;
                self.space = false;
            }
            runs.push(Inline {
                style: self.style,
                text: String::new(),
            });
        }
        if let Some(run) = runs.last_mut() {
            push_collapsed(&mut run.text, s, &mut self.space, &mut self.budget);
        }
    }

    fn end_runs(&mut self) -> Option<Vec<Inline>> {
        self.space = false;
        let mut runs = self.runs.take()?;
        runs.retain(|run| !run.text.is_empty());
        (!runs.is_empty()).then_some(runs)
    }
}

struct Locale {
    full: Option<String>,
    language: Option<String>,
}

impl Locale {
    /// `fr_FR.UTF-8@euro` gives `fr-FR` and `fr`; `C`, `POSIX` and nothing give none.
    fn new(locale: &str) -> Self {
        let base = locale
            .split(['.', '@'])
            .next()
            .unwrap_or_default()
            .replace('_', "-");
        if base.is_empty() || base == "C" || base == "POSIX" {
            return Self {
                full: None,
                language: None,
            };
        }
        let language = base.split('-').next().unwrap_or_default().to_owned();
        Self {
            full: (base != language).then_some(base),
            language: Some(language),
        }
    }

    /// 0 for the full locale, 1 for its language, 2 untranslated, `None` for another language.
    fn rank(&self, element: &BytesStart) -> Option<u8> {
        let Some(lang) = attribute(element, "xml:lang", 64) else {
            return Some(2);
        };
        let lang = Some(lang.replace('_', "-"));
        if lang == self.full {
            Some(0)
        } else if lang == self.language {
            Some(1)
        } else {
            None
        }
    }
}

fn attribute(element: &BytesStart, key: &str, limit: usize) -> Option<String> {
    let attribute = element.try_get_attribute(key).ok().flatten()?;
    if attribute.value.len() > limit {
        return None;
    }
    attribute
        .normalized_value(XmlVersion::Implicit1_0)
        .ok()
        .map(|value| value.into_owned())
}

/// `2026-12-14` (or `2026-12-14T…`) in seconds since 1970, at midnight UTC (Howard Hinnant's
/// days from civil).
fn date_seconds(date: &str) -> Option<u64> {
    let day = date.get(..10)?;
    let mut parts = day.split('-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: i64 = parts.next()?.parse().ok()?;
    let day: i64 = parts.next()?.parse().ok()?;
    if !(1970..=9999).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    u64::try_from(days * 86_400).ok()
}

fn number(element: &BytesStart, key: &str, default: u32) -> Option<u32> {
    attribute(element, key, 8).map_or(Some(default), |value| value.parse().ok())
}

struct Parser<'a> {
    options: &'a Options<'a>,
    bounds: &'a Bounds,
    locale: Locale,
    stack: Vec<Tag>,
    /// Inside an element skipped whole: how deep.
    skip: u32,
    field: Field,
    component: Option<Builder>,
    description: Option<Description>,
    keywords: Option<(u8, Vec<String>)>,
    screenshot: Option<Screenshot>,
    out: Collection,
    /// One application more than the bound: stop there.
    full: bool,
}

impl<'a> Parser<'a> {
    fn new(options: &'a Options<'a>) -> Self {
        Self {
            options,
            bounds: options.bounds,
            locale: Locale::new(options.locale),
            stack: Vec::new(),
            skip: 0,
            field: Field::default(),
            component: None,
            description: None,
            keywords: None,
            screenshot: None,
            out: Collection::default(),
            full: false,
        }
    }

    fn start(&mut self, element: &BytesStart) {
        if self.skip > 0 {
            self.skip += 1;
            return;
        }
        let top = self.stack.last().copied().unwrap_or(Tag::Top);
        match self.classify(top, element) {
            Some(tag) if self.stack.len() < MAX_DEPTH => {
                if let Tag::Styled(style) = tag
                    && let Some(description) = self.description.as_mut()
                {
                    description.style = style;
                }
                self.field.clear();
                self.stack.push(tag);
            }
            _ => self.skip = 1,
        }
    }

    fn classify(&mut self, top: Tag, element: &BytesStart) -> Option<Tag> {
        let name = element.local_name();
        let name = name.as_ref();
        let max = self.bounds.max_items;
        let rank = self.locale.rank(element);
        let kind = |value: &str| attribute(element, "type", 64).as_deref() == Some(value);
        if top == Tag::Top {
            return match name {
                b"components" if self.stack.is_empty() => Some(Tag::Top),
                b"component" => self.begin_component(element),
                _ => None,
            };
        }
        let component = self.component.as_mut()?;
        let leaf = |leaf| Some(Tag::Leaf(leaf));
        match (top, name) {
            (Tag::Component, b"id") => leaf(Leaf::Id),
            (Tag::Component, b"name") => rank
                .filter(|r| component.name.better(*r))
                .map(|r| Tag::Leaf(Leaf::Name(r))),
            (Tag::Component, b"summary") => rank
                .filter(|r| component.summary.better(*r))
                .map(|r| Tag::Leaf(Leaf::Summary(r))),
            (Tag::Component, b"description") => {
                let rank = rank.filter(|r| component.description.better(*r))?;
                self.description = Some(Description {
                    rank,
                    blocks: Vec::new(),
                    list: None,
                    runs: None,
                    style: Style::Plain,
                    space: false,
                    budget: self.bounds.max_description,
                });
                Some(Tag::Description)
            }
            (Tag::Component, b"project_license") => leaf(Leaf::License),
            (Tag::Component, b"developer") => Some(Tag::Developer),
            // The older form, after `<developer><name>`.
            (Tag::Component, b"developer_name") | (Tag::Developer, b"name") => {
                let rank = rank? + if top == Tag::Developer { 0 } else { 3 };
                component
                    .developer
                    .better(rank)
                    .then_some(Tag::Leaf(Leaf::Developer(rank)))
            }
            (Tag::Component, b"pkgname") => leaf(Leaf::Pkgname),
            (Tag::Component, b"bundle") if kind("flatpak") => leaf(Leaf::Bundle),
            (Tag::Component, b"launchable") if kind("desktop-id") => leaf(Leaf::DesktopId),
            (Tag::Component, b"icon") if kind("stock") => leaf(Leaf::StockIcon),
            (Tag::Component, b"icon") if kind("cached") && component.app.icons.len() < max => {
                let width = number(element, "width", 0).filter(|w| (1..=1024).contains(w))?;
                let height = number(element, "height", 0).filter(|h| (1..=1024).contains(h))?;
                let scale = number(element, "scale", 1).filter(|s| (1..=4).contains(s))?;
                leaf(Leaf::CachedIcon(width, height, scale))
            }
            (Tag::Component, b"url") if kind("homepage") => leaf(Leaf::Homepage),
            (Tag::Component, b"categories") => Some(Tag::Categories),
            (Tag::Categories, b"category") if component.app.categories.len() < max => {
                leaf(Leaf::Category)
            }
            (Tag::Component, b"keywords") => {
                let rank = rank.filter(|r| component.keywords.better(*r))?;
                self.keywords = Some((rank, Vec::new()));
                Some(Tag::Keywords)
            }
            // A metainfo file's translated keywords sit in the untranslated list: left out.
            (Tag::Keywords, b"keyword") if rank == Some(2) => leaf(Leaf::Keyword),
            (Tag::Component, b"screenshots") => Some(Tag::Screenshots),
            (Tag::Screenshots, b"screenshot") if component.app.screenshots.len() < max => {
                self.screenshot = Some(Screenshot {
                    default: kind("default"),
                    images: Vec::new(),
                });
                Some(Tag::Screenshot)
            }
            (Tag::Screenshot, b"image") => {
                let (width, height) = (number(element, "width", 0)?, number(element, "height", 0)?);
                leaf(Leaf::Image(width, height, kind("thumbnail")))
            }
            (Tag::Component, b"releases") => Some(Tag::Releases),
            // Read from its attributes; its children are left out.
            (Tag::Releases, b"release") => {
                let when = attribute(element, "timestamp", 20)
                    .and_then(|t| t.parse::<u64>().ok())
                    .or_else(|| attribute(element, "date", 32).and_then(|d| date_seconds(&d)));
                if let Some(when) = when {
                    component.app.released = component.app.released.max(Some(when));
                }
                None
            }
            // Only Flathub's own catalog vouches for Flathub's verification.
            (Tag::Component, b"custom") if *self.options.source == Source::Flathub => {
                Some(Tag::Custom)
            }
            (Tag::Custom, b"value")
                if attribute(element, "key", 64).as_deref() == Some(VERIFIED) =>
            {
                leaf(Leaf::Verified)
            }
            (Tag::Description | Tag::List, _)
            | (Tag::Paragraph | Tag::Item | Tag::Styled(_) | Tag::Other, _) => {
                self.description_tag(top, name, rank == Some(2))
            }
            _ => None,
        }
    }

    /// `p`, `ul`, `ol`, `li` where AppStream puts them, `em` and `code` inside them; any other
    /// element's text stays, plain. Translated paragraphs of a metainfo file are left out.
    fn description_tag(&mut self, top: Tag, name: &[u8], untranslated: bool) -> Option<Tag> {
        let max = self.bounds.max_items;
        let description = self.description.as_mut()?;
        match (top, name) {
            (Tag::Description, b"p") if untranslated && description.blocks.len() < max => {
                description.runs = Some(Vec::new());
                Some(Tag::Paragraph)
            }
            (Tag::Description, b"ul" | b"ol") if untranslated && description.blocks.len() < max => {
                description.list = Some((name == b"ol", Vec::new()));
                Some(Tag::List)
            }
            (Tag::List, b"li")
                if untranslated
                    && description
                        .list
                        .as_ref()
                        .is_some_and(|(_, items)| items.len() < max) =>
            {
                description.runs = Some(Vec::new());
                Some(Tag::Item)
            }
            (Tag::Description | Tag::List, _) => None,
            (_, b"em") => Some(Tag::Styled(Style::Emphasis)),
            (_, b"code") => Some(Tag::Styled(Style::Code)),
            _ => Some(Tag::Other),
        }
    }

    fn begin_component(&mut self, element: &BytesStart) -> Option<Tag> {
        if self.component.is_some() {
            return None;
        }
        let kind = attribute(element, "type", 64);
        let application = matches!(kind.as_deref(), Some("desktop-application" | "desktop"));
        // `merge` components amend another catalog's: not applications of their own.
        if !application || attribute(element, "merge", 64).is_some() {
            self.out.skipped += 1;
            return None;
        }
        if self.out.components.len() >= self.bounds.max_components {
            self.full = true;
            return None;
        }
        let end_of_life = attribute(element, "date_eol", 32).filter(|date| text::is_name(date));
        let app = Component {
            end_of_life,
            source: self.options.source.clone(),
            ..Component::default()
        };
        self.component = Some(Builder {
            app,
            name: Best::default(),
            summary: Best::default(),
            description: Best::default(),
            keywords: Best::default(),
            developer: Best::default(),
        });
        Some(Tag::Component)
    }

    fn text(&mut self, text: &str) {
        if self.skip > 0 {
            return;
        }
        match self.stack.last() {
            Some(Tag::Leaf(_)) => self.field.push(text, self.bounds.max_field),
            Some(Tag::Paragraph | Tag::Item | Tag::Styled(_) | Tag::Other) => {
                if let Some(description) = self.description.as_mut() {
                    description.push_text(text);
                }
            }
            _ => {}
        }
    }

    fn end(&mut self) {
        if self.skip > 0 {
            self.skip -= 1;
            return;
        }
        let Some(tag) = self.stack.pop() else { return };
        let max = self.bounds.max_items;
        match tag {
            Tag::Component => self.finish_component(),
            Tag::Leaf(leaf) => self.finish_leaf(leaf),
            Tag::Description => {
                if let (Some(description), Some(component)) =
                    (self.description.take(), self.component.as_mut())
                {
                    component
                        .description
                        .offer(description.rank, description.blocks);
                }
            }
            Tag::Paragraph | Tag::Item | Tag::List | Tag::Styled(_) => {
                let style = self.stack.iter().rev().find_map(|tag| match tag {
                    Tag::Styled(style) => Some(*style),
                    _ => None,
                });
                let Some(description) = self.description.as_mut() else {
                    return;
                };
                description.style = style.unwrap_or(Style::Plain);
                match tag {
                    Tag::Paragraph => {
                        if let Some(runs) = description.end_runs() {
                            description.blocks.push(Block::Paragraph(runs));
                        }
                    }
                    Tag::Item => {
                        if let (Some(runs), Some((_, items))) =
                            (description.end_runs(), description.list.as_mut())
                        {
                            items.push(runs);
                        }
                    }
                    Tag::List => {
                        if let Some((ordered, items)) = description
                            .list
                            .take()
                            .filter(|(_, items)| !items.is_empty())
                        {
                            description.blocks.push(Block::List { ordered, items });
                        }
                    }
                    _ => {}
                }
            }
            Tag::Keywords => {
                if let (Some((rank, keywords)), Some(component)) =
                    (self.keywords.take(), self.component.as_mut())
                {
                    component.keywords.offer(rank, keywords);
                }
            }
            Tag::Screenshot => {
                if let (Some(shot), Some(component)) =
                    (self.screenshot.take(), self.component.as_mut())
                    && !shot.images.is_empty()
                    && component.app.screenshots.len() < max
                {
                    component.app.screenshots.push(shot);
                }
            }
            _ => {}
        }
    }

    fn finish_leaf(&mut self, leaf: Leaf) {
        let whole = !self.field.over;
        let Some(text) = self.field.take() else {
            return;
        };
        let Some(component) = self.component.as_mut() else {
            return;
        };
        let max = self.bounds.max_items;
        // Identifiers and addresses are kept whole or not at all; names and texts are cut.
        let exact = |valid: bool| (whole && valid).then(|| text.clone());
        match leaf {
            Leaf::Id => component.app.id = exact(text::is_name(&text)).unwrap_or_default(),
            Leaf::Name(rank) => component.name.offer(rank, text),
            Leaf::Summary(rank) => component.summary.offer(rank, text),
            Leaf::Developer(rank) => component.developer.offer(rank, text),
            Leaf::License => component.app.license = Some(text),
            Leaf::Pkgname => component.app.pkgname = exact(text::is_pkgname(&text)),
            Leaf::Bundle => component.app.bundle = exact(text::is_app_ref(&text)),
            Leaf::DesktopId if component.app.desktop_id.is_none() => {
                component.app.desktop_id =
                    exact(text::is_name(&text) && text.ends_with(".desktop"));
            }
            Leaf::StockIcon if component.app.stock_icon.is_none() => {
                component.app.stock_icon = exact(text::is_name(&text));
            }
            Leaf::CachedIcon(width, height, scale) => {
                if let Some(dir) = self.options.icon_dir
                    && whole
                    && text::is_name(&text)
                {
                    let size = if scale > 1 {
                        format!("{width}x{height}@{scale}")
                    } else {
                        format!("{width}x{height}")
                    };
                    component.app.icons.push(CachedIcon {
                        width,
                        height,
                        scale,
                        path: dir.join(size).join(&text),
                    });
                }
            }
            Leaf::Homepage if component.app.homepage.is_none() => {
                component.app.homepage = exact(text::is_url(&text, &["http://", "https://"]));
            }
            Leaf::Category => {
                if let Some(category) = exact(
                    text.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
                ) {
                    component.app.categories.push(category);
                }
            }
            Leaf::Keyword => {
                if let Some((_, keywords)) = self
                    .keywords
                    .as_mut()
                    .filter(|(_, keywords)| keywords.len() < max)
                {
                    keywords.push(text);
                }
            }
            Leaf::Image(width, height, thumbnail) => {
                if let Some(shot) = self.screenshot.as_mut()
                    && shot.images.len() < max
                    && let Some(url) = exact(text::is_url(&text, &[FLATHUB_MEDIA]))
                {
                    shot.images.push(ScreenshotImage {
                        url,
                        width,
                        height,
                        thumbnail,
                    });
                }
            }
            Leaf::Verified => component.app.verified = text == "true",
            Leaf::DesktopId | Leaf::StockIcon | Leaf::Homepage => {}
        }
    }

    fn finish_component(&mut self) {
        let Some(builder) = self.component.take() else {
            return;
        };
        let mut app = builder.app;
        let Some(name) = builder.name.get().filter(|_| !app.id.is_empty()) else {
            self.out.skipped += 1;
            return;
        };
        app.name = name;
        app.summary = builder.summary.get().unwrap_or_default();
        app.description = builder.description.get().unwrap_or_default();
        app.keywords = builder.keywords.get().unwrap_or_default();
        app.developer = builder.developer.get();
        app.proprietary = app.license.as_deref().is_some_and(text::is_proprietary);
        // The legacy `desktop` components are named after their desktop entry.
        if app.desktop_id.is_none() && app.id.ends_with(".desktop") {
            app.desktop_id = Some(app.id.clone());
        }
        self.out.components.push(app);
    }
}
