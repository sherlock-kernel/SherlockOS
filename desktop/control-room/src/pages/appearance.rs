//! The Appearance page: the theme and the hours of its automatic mode, the accent colour (lot
//! PZ-01), the wallpaper, and the way to the other pages of the look. The dock has its page
//! (lot D-26l).

use appearance_config::{Accent, AccentChoice, Mode};
use iced::widget::{Column, Row, column, container, image, space, stack};
use iced::{Alignment, Element, Length};
use sherlock_ui::component as ui;
use sherlock_ui::control_room::{self as cr, texts as t};
use sherlock_ui::{color, metrics, theme, typography, wallpapers};

use std::sync::Arc;

use crate::app::{App, Change, Every, LinkMsg, Message, PictureFor, VideoStatus, hours, intern};
use crate::search::{Page, Setting};
use crate::settings::File;
use desktop_config::wallpaper::{FPS_OFFERED, Interval, Mode as Fit, OnBattery, Slideshow};
use desktop_config::wallpaper_video;

impl App {
    pub(crate) fn appearance(&self, width: f32) -> Vec<Element<'_, Message>> {
        let s = &self.settings;
        let set = |change| self.message(change);
        let mode = s.appearance.mode;
        let modes = [
            (t::DARK, Mode::Dark),
            (t::LIGHT, Mode::Light),
            (t::AUTO, Mode::Auto),
        ]
        .map(|(label, m)| (label, m == mode, set(Change::Mode(m))));
        let mut theme_rows = vec![self.row(
            Setting::Theme,
            width,
            t::THEME_HELP.get(),
            ui::segmented(modes.to_vec()),
            true,
        )];
        if mode == Mode::Auto {
            let (light, dark) = (s.appearance.light_from, s.appearance.dark_from);
            let menu = |current, other, change: fn(_) -> Change| {
                let chosen = crate::app::Hour(appearance_config::TimeOfDay::minutes(current));
                if !self.can_change(File::Appearance) {
                    return ui::description(chosen.to_string()).into();
                }
                self.dropdown(
                    hours(current, other),
                    Some(chosen),
                    move |hour| Message::Set(change(hour)),
                    cr::HOUR_WIDTH,
                )
            };
            let light_menu = menu(light, dark, Change::LightFrom);
            let dark_menu = menu(dark, light, Change::DarkFrom);
            theme_rows.push(self.row(
                Setting::LightFrom,
                width,
                t::LIGHT_FROM_HELP.get(),
                light_menu,
                false,
            ));
            theme_rows.push(self.row(
                Setting::DarkFrom,
                width,
                t::DARK_FROM_HELP.get(),
                dark_menu,
                false,
            ));
        }

        let follow = ui::toggle(
            s.wallpaper.follow_theme,
            self.enabled(File::Wallpaper, |on| Message::Set(Change::FollowTheme(on))),
        );
        let mut wallpaper_rows = vec![
            self.wallpapers(width),
            self.own_images(width),
            self.own_videos(width),
            self.video_battery(width),
            self.video_fps(width),
            self.light_picture(width),
            self.slideshow(width),
            self.interval(width),
            self.shuffle(width),
            self.fit(width),
            self.row(
                Setting::FollowTheme,
                width,
                t::FOLLOW_THEME_HELP.get(),
                follow.into(),
                false,
            ),
            self.lock_picture(width),
        ];
        if let Some(downloads) = self.downloads(width) {
            wallpaper_rows.insert(3, downloads);
        }

        vec![
            self.card(None, theme_rows),
            self.allures(width),
            self.card(None, vec![self.accent(width)]),
            self.icon_themes(width),
            self.card(Some(t::WALLPAPER.get()), wallpaper_rows),
            self.text(width),
            self.windows_look(width),
            self.more_looks(),
        ]
    }

    /// « Couleur d'accentuation » (lot PZ-01): the eight colours, then the wallpaper's, the one
    /// chosen ringed and named under them.
    fn accent(&self, width: f32) -> Element<'_, Message> {
        let appearance = &self.settings.appearance;
        let chosen = appearance.accent;
        let can = self.can_change(File::Appearance);
        let pick = |choice: AccentChoice| can.then(|| Message::Set(Change::Accent(choice)));
        let rgb = |c: color::Color| [c.r, c.g, c.b];
        let mut dots = Row::new()
            .spacing(cr::SWATCH_GAP)
            .align_y(Alignment::Center);
        for accent in Accent::ALL {
            let choice = AccentChoice::Preset(accent);
            dots = dots.push(ui::colour_swatch(
                rgb(accent.fill()),
                chosen == choice,
                pick(choice),
            ));
        }
        // The wallpaper's colour as it is known: drawn from the thumbnail, else the file's.
        let wallpaper = self
            .shown_wallpaper_accent()
            .or(appearance.wallpaper_accent)
            .map_or(rgb(color::palette().text_tertiary), |c| c.0);
        dots = dots.push(ui::colour_swatch(
            wallpaper,
            chosen == AccentChoice::Wallpaper,
            pick(AccentChoice::Wallpaper),
        ));
        let mut picker = column![dots].spacing(cr::SWATCH_GAP);
        picker = match chosen {
            AccentChoice::Wallpaper => picker
                .push(ui::description(t::ACCENT_WALLPAPER))
                .push(ui::description(t::ACCENT_WALLPAPER_HELP)),
            AccentChoice::Preset(accent) => picker.push(ui::description(accent_name(accent))),
        };
        self.row(
            Setting::Accent,
            width,
            t::ACCENT_HELP.get(),
            picker.into(),
            true,
        )
    }

    /// « Tes images » (lot PZ-03): a picture of the user's added through the file chooser, the
    /// one shown taken out of the list.
    fn own_images(&self, width: f32) -> Element<'_, Message> {
        let can = self.can_change(File::Wallpaper);
        let mut buttons = Row::new()
            .spacing(metrics::GAP_ICON)
            .push(ui::secondary_button(
                t::ADD_IMAGE.get(),
                can.then_some(Message::Choose(PictureFor::Wallpaper)),
            ));
        let wallpaper = &self.settings.wallpaper;
        if let Some(path) = wallpaper
            .path
            .as_ref()
            .filter(|_| wallpaper.video.is_none())
        {
            let forget = Message::Set(Change::ForgetOwn(intern(path.clone())));
            buttons = buttons.push(ui::secondary_button(
                t::FORGET_IMAGE.get(),
                can.then_some(forget),
            ));
        }
        self.row(
            Setting::OwnWallpaper,
            width,
            t::OWN_IMAGES_HELP.get(),
            buttons.into(),
            false,
        )
    }

    /// « Tes vidéos » (lot PZ-15): a video or an animation of the user's, added through the
    /// file chooser; its stills are made before it shows, and a video that cannot play says why.
    fn own_videos(&self, width: f32) -> Element<'_, Message> {
        let can = self.can_change(File::Wallpaper);
        let preparing = self.video_status == VideoStatus::Preparing;
        // One above the other: beside them, the help would be a column of words.
        let mut buttons = Column::new()
            .spacing(metrics::GAP_TIGHT)
            .align_x(Alignment::End)
            .push(ui::secondary_button(
                t::ADD_VIDEO.get(),
                (can && !preparing).then_some(Message::Choose(PictureFor::Video)),
            ))
            .push(ui::secondary_button(
                t::ADD_LINK.get(),
                (can && !preparing && self.link.is_none()).then_some(Message::Link(LinkMsg::Open)),
            ));
        if let Some(video) = &self.settings.wallpaper.video {
            let forget = Message::Set(Change::ForgetVideo(intern(video.clone())));
            buttons = buttons.push(ui::secondary_button(
                t::FORGET_IMAGE.get(),
                can.then_some(forget),
            ));
        }
        let help = match self.video_status {
            VideoStatus::Idle => t::OWN_VIDEOS_HELP.get(),
            VideoStatus::Preparing => t::VIDEO_PREPARING.get(),
            VideoStatus::Unreadable => t::VIDEO_UNREADABLE.get(),
            VideoStatus::NoPlayer => t::VIDEO_NO_PLAYER.get(),
        };
        let mut control = column![buttons].spacing(metrics::GAP_TIGHT);
        if let Some(link) = &self.link {
            control = control.push(self.link_panel(link, can));
        }
        // The link's field wide, under the help in a narrow page.
        let wide = self.link.is_some();
        self.row(Setting::OwnVideos, width, help, control.into(), wide)
    }

    /// « Ajouter depuis un lien… » open (lot PZ-16): the link, « Télécharger » and « Annuler »;
    /// while it downloads, its progress; then why it gave no video, if it did not.
    fn link_panel(&self, link: &crate::app::Link, can: bool) -> Element<'_, Message> {
        use desktop_config::wallpaper_link::LinkError;
        let cancel =
            ui::secondary_button(t::LINK_CANCEL.get(), Some(Message::Link(LinkMsg::Close)));
        let mut panel = Column::new().spacing(metrics::GAP_TIGHT);
        match &link.downloading {
            Some((_, progress)) => {
                let said = match progress {
                    Some(percent) => t::link_progress(*percent),
                    None => t::LINK_STARTING.get().to_owned(),
                };
                panel = panel.push(
                    Row::new()
                        .spacing(metrics::GAP_ICON)
                        .align_y(Alignment::Center)
                        .push(ui::description(said))
                        .push(cancel),
                );
            }
            None => {
                let on_input: Option<fn(String) -> Message> =
                    can.then_some(|text| Message::Link(LinkMsg::Edit(text)));
                let field = ui::text_field(t::LINK_PLACEHOLDER.get(), &link.text, on_input)
                    .on_submit(Message::Link(LinkMsg::Start))
                    .width(Length::Fill);
                let start =
                    (can && !link.text.trim().is_empty()).then_some(Message::Link(LinkMsg::Start));
                panel = panel.push(field).push(
                    Row::new()
                        .spacing(metrics::GAP_ICON)
                        .push(ui::secondary_button(t::LINK_DOWNLOAD.get(), start))
                        .push(cancel),
                );
            }
        }
        if let Some(error) = link.error {
            let said = match error {
                LinkError::NotALink => t::LINK_NOT_A_LINK,
                LinkError::NoDownloader => t::LINK_NO_DOWNLOADER,
                LinkError::Unavailable => t::LINK_UNAVAILABLE,
                LinkError::Network => t::LINK_NETWORK,
                LinkError::TooBig => t::LINK_TOO_BIG,
                LinkError::NotAVideo => t::LINK_NOT_A_VIDEO,
                LinkError::Cancelled | LinkError::Failed => t::LINK_FAILED,
            };
            panel = panel.push(ui::description(said.get()));
        }
        panel.into()
    }

    /// « Vidéos téléchargées » (lot PZ-16): what the videos downloaded from links take in the
    /// cache, and « Supprimer », which removes them all; shown while there are some.
    fn downloads(&self, width: f32) -> Option<Element<'_, Message>> {
        (self.downloads_size > 0).then(|| {
            let remove = self
                .can_change(File::Wallpaper)
                .then_some(Message::Link(LinkMsg::RemoveAll));
            self.row(
                Setting::VideoDownloads,
                width,
                t::downloads_help(self.downloads_size),
                ui::secondary_button(t::DOWNLOADS_REMOVE.get(), remove).into(),
                false,
            )
        })
    }

    /// « Vidéo sur batterie » (lot PZ-15): paused on battery always (the default), below a
    /// charge, or never, `video-on-battery`.
    fn video_battery(&self, width: f32) -> Element<'_, Message> {
        let wallpaper = &self.settings.wallpaper;
        let chosen = OnBatteryChoice(wallpaper.on_battery);
        let control = if self.can_change(File::Wallpaper) && wallpaper.video.is_some() {
            let mut choices: Vec<OnBatteryChoice> = OnBattery::OFFERED
                .into_iter()
                .map(OnBatteryChoice)
                .collect();
            if !choices.contains(&chosen) {
                choices.insert(0, chosen);
            }
            self.dropdown(
                choices,
                Some(chosen),
                |choice: OnBatteryChoice| Message::Set(Change::VideoOnBattery(choice.0)),
                cr::INTERVAL_WIDTH,
            )
        } else {
            ui::description(chosen.to_string()).into()
        };
        self.row(
            Setting::VideoOnBattery,
            width,
            t::VIDEO_BATTERY_HELP.get(),
            control,
            false,
        )
    }

    /// « Fluidité de la vidéo » (lot PZ-15): its own frame rate, or 30 or 15 frames a second
    /// at most, `video-fps`.
    fn video_fps(&self, width: f32) -> Element<'_, Message> {
        let wallpaper = &self.settings.wallpaper;
        let can = self.can_change(File::Wallpaper) && wallpaper.video.is_some();
        // Built once, as the other labels, kept for the life of the program.
        static LABELS: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();
        let labels = LABELS.get_or_init(|| {
            FPS_OFFERED
                .iter()
                .map(|fps| match fps {
                    None => t::VIDEO_FPS_NATIVE.get(),
                    Some(fps) => Box::leak(t::video_fps(*fps).into_boxed_str()),
                })
                .collect()
        });
        let choices: Vec<_> = FPS_OFFERED
            .iter()
            .zip(labels)
            .map(|(fps, label)| {
                (
                    *label,
                    wallpaper.video_fps == *fps,
                    can.then_some(Message::Set(Change::VideoFps(*fps))),
                )
            })
            .collect();
        self.row(
            Setting::VideoFps,
            width,
            t::VIDEO_FPS_HELP.get(),
            ui::segmented(choices),
            true,
        )
    }

    /// « Pour le thème clair » (lot PZ-04): a picture of the user's for the day beside the one
    /// shown, `path-light`; offered once an own picture shows.
    fn light_picture(&self, width: f32) -> Element<'_, Message> {
        let wallpaper = &self.settings.wallpaper;
        let can = self.can_change(File::Wallpaper)
            && wallpaper.path.is_some()
            && wallpaper.video.is_none();
        let help: std::borrow::Cow<'_, str> = match &wallpaper.path_light {
            None => t::LIGHT_PICTURE_SAME.get().into(),
            Some(path) => {
                let name = path
                    .file_name()
                    .unwrap_or(path.as_os_str())
                    .to_string_lossy();
                format!("{} {name}", t::LIGHT_PICTURE_OWN.get()).into()
            }
        };
        let mut buttons = Row::new()
            .spacing(metrics::GAP_ICON)
            .push(ui::secondary_button(
                t::LIGHT_PICTURE_CHOOSE.get(),
                can.then_some(Message::Choose(PictureFor::Light)),
            ));
        if wallpaper.path_light.is_some() {
            buttons = buttons.push(ui::secondary_button(
                t::LIGHT_PICTURE_RESET.get(),
                can.then_some(Message::Set(Change::LightPicture(None))),
            ));
        }
        self.row(Setting::LightPicture, width, help, buttons.into(), false)
    }

    /// « Faire défiler » (lot PZ-04): no slideshow, the collection, or a folder of the user's,
    /// chosen through the file chooser.
    fn slideshow(&self, width: f32) -> Element<'_, Message> {
        let slideshow = &self.settings.wallpaper.slideshow;
        let can = self.can_change(File::Wallpaper);
        let choices = [
            (
                t::SLIDESHOW_OFF,
                matches!(slideshow, Slideshow::Off),
                Message::Set(Change::SlideshowOff),
            ),
            (
                t::SLIDESHOW_COLLECTION,
                matches!(slideshow, Slideshow::Collection),
                Message::Set(Change::SlideshowCollection),
            ),
            (
                t::SLIDESHOW_FOLDER,
                matches!(slideshow, Slideshow::Folder(_)),
                Message::Choose(PictureFor::Folder),
            ),
        ]
        .map(|(label, on, message)| (label, on, can.then_some(message)));
        let mut control = column![ui::segmented(choices.to_vec())].spacing(metrics::GAP_TIGHT);
        let help: std::borrow::Cow<'_, str> = match slideshow {
            Slideshow::Folder(dir) => {
                let name = dir.file_name().unwrap_or(dir.as_os_str()).to_string_lossy();
                control = control.push(ui::secondary_button(
                    t::SLIDESHOW_CHOOSE.get(),
                    can.then_some(Message::Choose(PictureFor::Folder)),
                ));
                format!("{} {name}", t::SLIDESHOW_FROM.get()).into()
            }
            _ => t::SLIDESHOW_HELP.get().into(),
        };
        self.row(Setting::Slideshow, width, help, control.into(), true)
    }

    /// « Changer d'image » (lot PZ-04): 5 minutes to a day, or at each session; offered while
    /// a slideshow runs.
    fn interval(&self, width: f32) -> Element<'_, Message> {
        let wallpaper = &self.settings.wallpaper;
        let chosen = Every(wallpaper.interval);
        let can = self.can_change(File::Wallpaper) && wallpaper.slideshow != Slideshow::Off;
        let control = if can {
            let mut choices: Vec<Every> = Interval::OFFERED.into_iter().map(Every).collect();
            if !choices.contains(&chosen) {
                choices.insert(0, chosen);
            }
            self.dropdown(
                choices,
                Some(chosen),
                |every: Every| Message::Set(Change::Interval(every.0)),
                cr::INTERVAL_WIDTH,
            )
        } else {
            ui::description(chosen.to_string()).into()
        };
        self.row(
            Setting::SlideshowInterval,
            width,
            t::INTERVAL_HELP.get(),
            control,
            false,
        )
    }

    /// « Ordre aléatoire » (lot PZ-04).
    fn shuffle(&self, width: f32) -> Element<'_, Message> {
        let wallpaper = &self.settings.wallpaper;
        let on_change: Option<fn(bool) -> Message> = (self.can_change(File::Wallpaper)
            && wallpaper.slideshow != Slideshow::Off)
            .then_some(|on| Message::Set(Change::Shuffle(on)));
        self.row(
            Setting::Shuffle,
            width,
            t::SHUFFLE_HELP.get(),
            ui::toggle(wallpaper.shuffle, on_change).into(),
            false,
        )
    }

    /// « Remplissage » (lot PZ-03): how the picture fills the screen, `mode` of the file.
    fn fit(&self, width: f32) -> Element<'_, Message> {
        let mode = self.settings.wallpaper.mode;
        let can = self.can_change(File::Wallpaper);
        let modes = [
            (t::FIT_COVER, Fit::Cover),
            (t::FIT_CONTAIN, Fit::Contain),
            (t::FIT_CENTER, Fit::Center),
        ]
        .map(|(label, m)| {
            (
                label,
                m == mode,
                can.then_some(Message::Set(Change::Fit(m))),
            )
        });
        self.row(
            Setting::WallpaperFit,
            width,
            t::FIT_HELP.get(),
            ui::segmented(modes.to_vec()),
            true,
        )
    }

    /// « Écran de verrouillage » (lot PZ-03): the wallpaper blurred, or a picture of its own,
    /// `background` of `lock.conf`.
    fn lock_picture(&self, width: f32) -> Element<'_, Message> {
        let can = self.can_change(File::Lock);
        let background = &self.settings.lock.background;
        let help: std::borrow::Cow<'_, str> = match background {
            None => t::LOCK_PICTURE_DESKTOP.get().into(),
            Some(path) => {
                let name = path
                    .file_name()
                    .unwrap_or(path.as_os_str())
                    .to_string_lossy();
                format!("{} {name}", t::LOCK_PICTURE_OWN.get()).into()
            }
        };
        let mut buttons = Row::new()
            .spacing(metrics::GAP_ICON)
            .push(ui::secondary_button(
                t::LOCK_PICTURE_CHOOSE.get(),
                can.then_some(Message::Choose(PictureFor::Lock)),
            ));
        if background.is_some() {
            buttons = buttons.push(ui::secondary_button(
                t::LOCK_PICTURE_RESET.get(),
                can.then_some(Message::Set(Change::LockPicture(None))),
            ));
        }
        self.row(Setting::LockPicture, width, help, buttons.into(), false)
    }

    /// « Texte » (lot PZ-06): the size of the text, from 90 to 150 %, and the interface and
    /// monospace fonts among the installed ones, followed live by every shell program, GTK and
    /// Qt.
    fn text(&self, width: f32) -> Element<'_, Message> {
        use appearance_config::TextSize;
        let text = &self.settings.appearance.text;
        let sizes = TextSize::offered().map(|size| {
            let label = crate::app::intern_name(&sherlock_ui::strings::percent(
                u8::try_from(size.percent()).unwrap_or(u8::MAX),
            ));
            (
                label,
                text.size == size,
                self.message(Change::TextSize(size)),
            )
        });
        let (proportional, monospaced) = &*self
            .font_families
            .get_or_init(|| Arc::new(typography::installed_families()))
            .clone();
        let menu = |house: &'static str,
                    installed: &[String],
                    chosen: Option<&str>,
                    change: fn(Option<&'static str>) -> Change| {
            let chosen = FontChoice(chosen.map(crate::app::intern_name), house);
            if !self.can_change(File::Appearance) {
                return ui::description(chosen.to_string()).into();
            }
            let mut choices = vec![FontChoice(None, house)];
            choices.extend(
                installed
                    .iter()
                    .map(|f| FontChoice(Some(crate::app::intern_name(f)), house)),
            );
            // A family named in the file but not installed (any more) stays shown as chosen.
            if !choices.contains(&chosen) {
                choices.push(chosen);
            }
            self.dropdown(
                choices,
                Some(chosen),
                move |choice: FontChoice| Message::Set(change(choice.0)),
                cr::FONT_MENU_WIDTH,
            )
        };
        let interface = menu(
            t::INTERFACE_FONT_HOUSE.get(),
            proportional,
            text.interface_font.as_deref(),
            Change::InterfaceFont,
        );
        let monospace = menu(
            t::MONOSPACE_FONT_HOUSE.get(),
            monospaced,
            text.monospace_font.as_deref(),
            Change::MonospaceFont,
        );
        let rows = vec![
            self.row(
                Setting::TextSize,
                width,
                t::TEXT_SIZE_HELP.get(),
                ui::segmented(sizes.to_vec()),
                true,
            ),
            self.row(
                Setting::InterfaceFont,
                width,
                t::INTERFACE_FONT_HELP.get(),
                interface,
                false,
            ),
            self.row(
                Setting::MonospaceFont,
                width,
                t::MONOSPACE_FONT_HELP.get(),
                monospace,
                false,
            ),
        ];
        self.card(Some(t::TEXT_CARD.get()), rows)
    }

    /// « Fenêtres » (lot PZ-05): their corners, the glass, the blur behind it, the focus.
    fn windows_look(&self, width: f32) -> Element<'_, Message> {
        use appearance_config::{BlurStrength, Corners, Glass};
        let look = self.settings.appearance.look;
        let corners = [
            (t::CORNERS_SQUARE, Corners::Square),
            (t::CORNERS_SMALL, Corners::Small),
            (t::CORNERS_ROUND, Corners::Round),
            (t::CORNERS_ROUNDER, Corners::Rounder),
        ]
        .map(|(label, c)| (label, look.corners == c, self.message(Change::Corners(c))));
        let glass = [
            (t::GLASS_CLEAR, Glass::Clear),
            (t::GLASS_FROSTED, Glass::Frosted),
            (t::GLASS_SOLID, Glass::Solid),
        ]
        .map(|(label, g)| (label, look.glass == g, self.message(Change::Glass(g))));
        let blur = [
            (t::BLUR_LIGHT, BlurStrength::Light),
            (t::BLUR_NORMAL, BlurStrength::Normal),
            (t::BLUR_STRONG, BlurStrength::Strong),
        ]
        .map(|(label, b)| (label, look.blur == b, self.message(Change::Blur(b))));
        let focus = ui::toggle(
            look.focus_follows_pointer,
            self.enabled(File::Appearance, |on| {
                Message::Set(Change::FocusFollows(on))
            }),
        );
        let rows = vec![
            self.row(
                Setting::WindowCorners,
                width,
                t::CORNERS_HELP.get(),
                ui::segmented(corners.to_vec()),
                true,
            ),
            self.row(
                Setting::Glass,
                width,
                t::GLASS_HELP.get(),
                ui::segmented(glass.to_vec()),
                true,
            ),
            self.row(
                Setting::Blur,
                width,
                t::BLUR_HELP.get(),
                ui::segmented(blur.to_vec()),
                true,
            ),
            self.row(
                Setting::FocusFollows,
                width,
                t::FOCUS_FOLLOWS_HELP.get(),
                focus.into(),
                false,
            ),
        ];
        self.card(Some(t::WINDOWS_CARD.get()), rows)
    }

    /// « Personnaliser aussi »: the pages that hold the rest of the look, a button each.
    fn more_looks(&self) -> Element<'_, Message> {
        let go = |label: &'static str, page| ui::secondary_button(label, Some(Message::Go(page)));
        let buttons = Row::new()
            .spacing(metrics::GAP_ICON)
            .push(go(Page::Desktop.name(), Page::Desktop))
            .push(go(Page::Dock.name(), Page::Dock))
            .push(go(Page::Bar.name(), Page::Bar))
            .push(go(t::MORE_MOTION.get(), Page::Accessibility))
            .push(go(t::MORE_PICTURE.get(), Page::Users))
            .wrap();
        let lines = column![
            ui::description(t::MORE_LOOKS_HELP),
            container(buttons).padding([metrics::GAP_ICON, 0.0]),
        ]
        .spacing(metrics::GAP_TIGHT);
        self.card(Some(t::MORE_LOOKS.get()), vec![lines.into()])
    }

    /// « Icônes des applications » (lot PZ-11): SherlockOS's icons and each installed theme
    /// that draws applications, a few of its icons each; the chosen one ringed, a click
    /// chooses another, followed live by the session.
    fn icon_themes(&self, width: f32) -> Element<'_, Message> {
        let can = self.can_change(File::Appearance);
        let choices = self
            .icon_choices
            .get_or_init(|| Arc::new(icon_choices_of_session()))
            .clone();
        let chosen = self
            .settings
            .appearance
            .icon_theme
            .as_deref()
            .map(crate::app::intern_name);
        let mut shown: Vec<IconChoice> = choices.as_ref().clone();
        // A theme named in the file but not installed (any more) stays shown as chosen.
        if !shown.iter().any(|c| c.folder == chosen) {
            shown.push(IconChoice {
                folder: chosen,
                name: chosen.unwrap_or_default().to_owned(),
                icons: Vec::new(),
            });
        }
        let header = self.row(
            Setting::IconTheme,
            width,
            t::ICON_THEME_HELP.get(),
            space().into(),
            false,
        );
        let ring = cr::WALLPAPER_RING + cr::WALLPAPER_RING_GAP;
        let tile = ICON_SAMPLES.len() as f32 * (ICON_SAMPLE + metrics::GAP_TIGHT)
            + 2.0 * metrics::GAP_ICON;
        let gap = cr::WALLPAPER_GAP;
        let inside = width - 2.0 * metrics::CARD_PADDING.1;
        let frame = 2.0 * (ring + metrics::GAP_TIGHT);
        let per_line = (((inside + gap) / (tile + frame + gap)) as usize).max(1);
        let mut tiles = shown
            .into_iter()
            .map(|choice| {
                let current = choice.folder == chosen;
                let icons = choice.icons.iter().fold(
                    Row::new()
                        .spacing(metrics::GAP_TIGHT)
                        .align_y(Alignment::Center),
                    |line, handle| {
                        line.push(
                            image(handle.clone())
                                .width(ICON_SAMPLE)
                                .height(ICON_SAMPLE)
                                .opacity(color::opacity()),
                        )
                    },
                );
                let board = container(icons)
                    .width(tile)
                    .height(ICON_SAMPLE + 2.0 * metrics::GAP_ICON)
                    .center_y(ICON_SAMPLE + 2.0 * metrics::GAP_ICON)
                    .padding([0.0, metrics::GAP_ICON])
                    .style(|theme| theme::veil(theme::palette(theme).desktop));
                let ringed = container(board)
                    .padding(ring)
                    .style(theme::picture_ring(current, cr::WALLPAPER_RADIUS + ring));
                let name = ui::ellipsis(choice.name)
                    .size(typography::small_size())
                    .color(color::palette().text_secondary)
                    .width(tile + 2.0 * ring);
                let content = column![ringed, name].spacing(metrics::GAP_TIGHT);
                let choose =
                    (can && !current).then_some(Message::Set(Change::IconTheme(choice.folder)));
                ui::picture_choice(content, cr::WALLPAPER_RADIUS, choose).into()
            })
            .peekable();
        let mut lines = Column::new()
            .spacing(cr::WALLPAPER_GAP)
            .padding([metrics::GAP_ICON, 0.0]);
        while tiles.peek().is_some() {
            let line: Vec<Element<'_, Message>> = tiles.by_ref().take(per_line).collect();
            lines = lines.push(Row::with_children(line).spacing(gap));
        }
        self.card(None, vec![header, lines.into()])
    }

    /// « Allures » (lot PZ-10): a miniature of the desktop for each look, the one the settings
    /// are ringed; a click applies it, « Annuler » brings back what it replaced.
    fn allures(&self, width: f32) -> Element<'_, Message> {
        use crate::allures::{Allure, FILES};
        let can = FILES.iter().all(|f| self.can_change(*f));
        let undo: Element<'_, Message> = match &self.allure_undo {
            Some(_) if can => {
                ui::secondary_button(t::ALLURE_UNDO.get(), Some(Message::UndoAllure)).into()
            }
            _ => space().into(),
        };
        let header = self.row(Setting::Allures, width, t::ALLURES_HELP.get(), undo, false);
        // As many to a line as the card holds, all five on one line of a wide window: their
        // smallest is a little under the wallpapers'.
        let frame = cr::WALLPAPER_RING + cr::WALLPAPER_RING_GAP + metrics::GAP_TIGHT;
        let gap = cr::WALLPAPER_GAP;
        let inside = width - 2.0 * metrics::CARD_PADDING.1;
        let smallest = cr::ALLURE_TILE_MIN + 2.0 * frame;
        let per_line = (((inside + gap) / (smallest + gap)) as usize).clamp(1, Allure::ALL.len());
        let share = (inside - gap * (per_line - 1) as f32) / per_line as f32 - 2.0 * frame;
        let tile = share.clamp(cr::ALLURE_TILE_MIN, cr::WALLPAPER_TILE_MAX);
        let mut lines = Column::new()
            .spacing(cr::WALLPAPER_GAP)
            .padding([metrics::GAP_ICON, 0.0]);
        let mut tiles = Allure::ALL
            .into_iter()
            .map(|allure| {
                let values = allure.values();
                let picture = allure_preview(&values, self.thumbnails.get(values.wallpaper), tile);
                let ring = cr::WALLPAPER_RING + cr::WALLPAPER_RING_GAP;
                let current = allure.is_current(&self.settings);
                let ringed = container(picture)
                    .padding(ring)
                    .style(theme::picture_ring(current, cr::WALLPAPER_RADIUS + ring));
                let name = ui::ellipsis(allure.name().get())
                    .size(typography::small_size())
                    .color(color::palette().text_secondary)
                    .width(tile + 2.0 * ring);
                let content = column![ringed, name].spacing(metrics::GAP_TIGHT);
                let choose = (can && !current).then_some(Message::Allure(allure));
                ui::picture_choice(content, cr::WALLPAPER_RADIUS, choose).into()
            })
            .peekable();
        while tiles.peek().is_some() {
            let line: Vec<Element<'_, Message>> = tiles.by_ref().take(per_line).collect();
            lines = lines.push(Row::with_children(line).spacing(cr::WALLPAPER_GAP));
        }
        self.card(None, vec![header, lines.into()])
    }

    /// The installed wallpapers, as many to a line as the card holds; the chosen one ringed.
    fn wallpapers(&self, width: f32) -> Element<'_, Message> {
        // Found off the interface thread: never a look at the disk while drawing.
        let Some(installed) = self.installed.clone() else {
            return space().height(cr::WALLPAPER_TILE.1).into();
        };
        if installed.is_empty() {
            return container(ui::description(t::NO_WALLPAPER))
                .padding([metrics::GAP_ICON, 0.0])
                .into();
        }
        // As many to a line as the card holds at their smallest, then grown to fill it.
        let frame = cr::WALLPAPER_RING + cr::WALLPAPER_RING_GAP + metrics::GAP_TIGHT;
        let gap = cr::WALLPAPER_GAP;
        let inside = width - 2.0 * metrics::CARD_PADDING.1;
        let smallest = cr::WALLPAPER_TILE.0 + 2.0 * frame;
        let per_line = (((inside + gap) / (smallest + gap)) as usize).max(1);
        let share = (inside - gap * (per_line - 1) as f32) / per_line as f32 - 2.0 * frame;
        let tile = share.clamp(cr::WALLPAPER_TILE.0, cr::WALLPAPER_TILE_MAX);
        let chosen = self.wallpaper();
        // The user's videos first (lot PZ-15), then their images, as macOS puts the photos
        // above the collection (lot PZ-03). A video's still is not an image of the list.
        let video = self.settings.wallpaper.video.as_deref();
        let mut videos: Vec<&std::path::Path> = self
            .settings
            .wallpaper
            .videos
            .iter()
            .map(|p| p.as_path())
            .collect();
        if let Some(shown) = video.filter(|v| !videos.contains(v)) {
            videos.insert(0, shown);
        }
        let shown = self
            .settings
            .wallpaper
            .path
            .as_deref()
            .filter(|_| video.is_none());
        let mut own: Vec<&std::path::Path> = self
            .settings
            .wallpaper
            .own
            .iter()
            .map(|p| p.as_path())
            .collect();
        if let Some(path) = shown.filter(|p| !own.contains(p)) {
            own.insert(0, path);
        }
        let tiles: Vec<Element<'_, Message>> = videos
            .into_iter()
            .filter_map(|path| self.video_tile(path, video == Some(path), tile))
            .chain(
                own.into_iter()
                    .map(|path| self.own_tile(path, shown == Some(path), tile)),
            )
            .chain(
                installed
                    .into_iter()
                    .map(|w| self.wallpaper_tile(w, chosen == Some(w.id), tile)),
            )
            .collect();
        let mut lines = Column::new()
            .spacing(cr::WALLPAPER_GAP)
            .padding([metrics::GAP_ICON, 0.0]);
        let mut tiles = tiles.into_iter().peekable();
        while tiles.peek().is_some() {
            let line: Vec<_> = tiles.by_ref().take(per_line).collect();
            lines = lines.push(Row::with_children(line).spacing(cr::WALLPAPER_GAP));
        }
        lines.into()
    }

    fn wallpaper_tile(
        &self,
        wallpaper: &'static wallpapers::Wallpaper,
        chosen: bool,
        width: f32,
    ) -> Element<'_, Message> {
        let handle = self.thumbnails.get(wallpaper.id);
        let message = self.message(Change::Wallpaper(wallpaper.id));
        picture_tile(
            handle,
            wallpaper.name.get().to_owned(),
            chosen,
            message,
            width,
        )
    }

    /// An image of the user's in the picker (lot PZ-03), named by its file.
    fn own_tile(&self, path: &std::path::Path, chosen: bool, width: f32) -> Element<'_, Message> {
        let handle = self.own_thumbnails.get(path).map(|(handle, _)| handle);
        let name = path.file_name().unwrap_or(path.as_os_str());
        let message = self.message(Change::OwnImage(intern(path.to_owned())));
        picture_tile(
            handle,
            name.to_string_lossy().into_owned(),
            chosen,
            message,
            width,
        )
    }

    /// A video of the user's in the picker (lot PZ-15): its still, its preview played while
    /// the pointer stays over it, marked « Vidéo ». One whose still is not made yet is left out.
    fn video_tile(
        &self,
        path: &std::path::Path,
        chosen: bool,
        width: f32,
    ) -> Option<Element<'_, Message>> {
        let tile = self.video_tiles.get(path)?;
        let handle = match &self.video_hover {
            Some((over, since)) if over == path && !tile.preview.is_empty() => {
                let frame = self.now().saturating_sub(*since).as_millis()
                    * u128::from(wallpaper_video::PREVIEW_FPS)
                    / 1000;
                &tile.preview[(frame % tile.preview.len() as u128) as usize]
            }
            _ => &tile.still,
        };
        let name = path.file_name().unwrap_or(path.as_os_str());
        let still = intern(tile.still_path.clone());
        let message = self.message(Change::Video(intern(path.to_owned()), still));
        let picture = picture_tile(
            Some(handle),
            name.to_string_lossy().into_owned(),
            chosen,
            message,
            width,
        );
        let badge = container(
            iced::widget::text(t::VIDEO_BADGE.get())
                .size(typography::small_size())
                .color(color::palette().text_primary),
        )
        .padding([0.0, metrics::GAP_TIGHT])
        .style(|theme| theme::veil(theme::palette(theme).desktop));
        let ring = cr::WALLPAPER_RING + cr::WALLPAPER_RING_GAP;
        let marked = stack![picture, container(badge).padding(ring + metrics::GAP_TIGHT)];
        let over = path.to_owned();
        Some(
            iced::widget::mouse_area(marked)
                .on_enter(Message::VideoHover(Some(over)))
                .on_exit(Message::VideoHover(None))
                .into(),
        )
    }
}

/// What a video wallpaper does on battery, as its menu shows it (lot PZ-15).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct OnBatteryChoice(OnBattery);

impl std::fmt::Display for OnBatteryChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0 {
            OnBattery::Pause => f.write_str(t::VIDEO_BATTERY_PAUSE.get()),
            OnBattery::Play => f.write_str(t::VIDEO_BATTERY_PLAY.get()),
            OnBattery::Below(percent) => f.write_str(&t::video_battery_below(percent)),
        }
    }
}

/// An icon theme to choose (lot PZ-11): SherlockOS's (`folder` `None`) or an installed one,
/// with a few of its applications' icons, drawn when the list was read.
#[derive(Debug, Clone)]
pub struct IconChoice {
    pub folder: Option<&'static str>,
    pub name: String,
    pub icons: Vec<image::Handle>,
}

/// The side of the icons shown for each theme.
const ICON_SAMPLE: f32 = 28.0;

/// The icons shown for each theme: a file manager, a terminal, a browser, a text editor and
/// the settings, each by the first of its names the theme draws.
const ICON_SAMPLES: [&[&str]; 5] = [
    &[
        "system-file-manager",
        "org.gnome.Nautilus",
        "org.kde.dolphin",
        "evidence",
    ],
    &[
        "utilities-terminal",
        "org.gnome.Terminal",
        "org.gnome.Console",
        "terminal",
    ],
    &["web-browser", "firefox", "org.mozilla.firefox", "chromium"],
    &[
        "accessories-text-editor",
        "org.gnome.TextEditor",
        "org.kde.kate",
        "sherlock-app",
    ],
    &[
        "preferences-system",
        "org.gnome.Settings",
        "systemsettings",
        "control-room",
    ],
];

/// The icon themes of `data_dirs` and `home/.icons` to choose: SherlockOS's first, then each
/// installed one that draws applications (`icon_theme::installed_themes`), a few of its own
/// icons each, rasterized here.
pub fn icon_choices(
    data_dirs: &[std::path::PathBuf],
    home: Option<&std::path::Path>,
) -> Vec<IconChoice> {
    let house = (
        None,
        t::ICON_THEME_HOUSE.get().to_owned(),
        icon_theme::sherlockos::THEME.to_owned(),
    );
    let installed = icon_theme::installed_themes(data_dirs, home)
        .into_iter()
        .filter(|theme| theme.applications)
        .map(|theme| {
            (
                Some(crate::app::intern_name(&theme.folder)),
                theme.name,
                theme.folder,
            )
        });
    std::iter::once(house)
        .chain(installed)
        .map(|(folder, name, dir)| {
            let lookup = icon_theme::Lookup::only(data_dirs, home, &dir).context("Applications");
            let side = sherlock_ui::raster::raster_side(ICON_SAMPLE);
            let icons = ICON_SAMPLES
                .iter()
                .filter_map(|names| names.iter().find_map(|n| lookup.find(n, 32, 2)))
                .filter_map(|path| {
                    let pixels = sherlock_ui::raster::rasterize_app_file(&path, side)?;
                    Some(image::Handle::from_rgba(side, side, pixels))
                })
                .collect();
            IconChoice {
                folder,
                name,
                icons,
            }
        })
        .collect()
}

/// `icon_choices` of this session's data folders and home.
fn icon_choices_of_session() -> Vec<IconChoice> {
    // The scenarios never read the machine's themes: their captures are the same everywhere.
    if cfg!(test) {
        return icon_choices(&[], None);
    }
    let Some(home) = std::env::home_dir() else {
        return Vec::new();
    };
    let dirs = mime_apps::Dirs::from_env(&home);
    let data: Vec<std::path::PathBuf> = dirs.data().cloned().collect();
    icon_choices(&data, Some(&home))
}

/// A picture to choose in the picker: its thumbnail ringed when chosen, its name under it.
fn picture_tile<'a>(
    handle: Option<&image::Handle>,
    name: String,
    chosen: bool,
    message: Option<Message>,
    width: f32,
) -> Element<'a, Message> {
    {
        let height = width * cr::WALLPAPER_TILE.1 / cr::WALLPAPER_TILE.0;
        let picture: Element<'_, Message> = match handle {
            Some(handle) => image(handle.clone())
                .width(width)
                .height(height)
                .opacity(color::opacity())
                .border_radius(cr::WALLPAPER_RADIUS)
                .into(),
            // Not read yet, or unreadable: the desktop's own color.
            None => container(space())
                .width(width)
                .height(height)
                .style(|theme| theme::veil(theme::palette(theme).desktop))
                .into(),
        };
        let ring = cr::WALLPAPER_RING + cr::WALLPAPER_RING_GAP;
        let ringed = container(picture)
            .padding(ring)
            .style(theme::picture_ring(chosen, cr::WALLPAPER_RADIUS + ring));
        let name = ui::ellipsis(name)
            .size(typography::small_size())
            .color(color::palette().text_secondary)
            .width(width + 2.0 * ring);
        let content = column![ringed, name].spacing(metrics::GAP_TIGHT);
        ui::picture_choice(content, cr::WALLPAPER_RADIUS, message).into()
    }
}

/// The name of a colour offered, as Control Room says it.
pub(crate) fn accent_name(accent: Accent) -> &'static str {
    match accent {
        Accent::Green => t::ACCENT_GREEN.get(),
        Accent::Blue => t::ACCENT_BLUE.get(),
        Accent::Purple => t::ACCENT_PURPLE.get(),
        Accent::Pink => t::ACCENT_PINK.get(),
        Accent::Red => t::ACCENT_RED.get(),
        Accent::Orange => t::ACCENT_ORANGE.get(),
        Accent::Yellow => t::ACCENT_YELLOW.get(),
        Accent::Graphite => t::ACCENT_GRAPHITE.get(),
    }
}

/// The miniature of an allure (lot PZ-10): its wallpaper, the bar at the top in its glass, a
/// window in the middle with its corners, its glass and a button in its accent, and the dock
/// at the bottom, larger or smaller.
fn allure_preview<'a>(
    values: &crate::allures::Values,
    handle: Option<&image::Handle>,
    width: f32,
) -> Element<'a, Message> {
    use appearance_config::Glass;
    let height = width * cr::WALLPAPER_TILE.1 / cr::WALLPAPER_TILE.0;
    // The desktop of 1920 pixels drawn in `width`, its corners a little larger to be seen.
    let scale = width / 1920.0;
    let picture: Element<'a, Message> = match handle {
        Some(handle) => image(handle.clone())
            .width(width)
            .height(height)
            .opacity(color::opacity())
            .border_radius(cr::WALLPAPER_RADIUS)
            .into(),
        None => container(space())
            .width(width)
            .height(height)
            .style(|theme| theme::veil(theme::palette(theme).desktop))
            .into(),
    };
    let accent = values.accent.fill();
    // The palette of the theme drawn, read when each part is drawn, as every style does: the
    // global one may be half way through a change of theme (`theme::palette`).
    let glass = values.glass;
    let glassy = move |theme: &iced::Theme| {
        let base = *theme::palette(theme);
        match glass {
            Glass::Clear => base,
            Glass::Frosted => base.frosted(),
            Glass::Solid => base.opaque(),
        }
    };
    let bar_look = crate::allures::bar_look(values.bar_glass);
    let bar = container(space())
        .width(width)
        .height((height * 0.08).max(4.0))
        .style(move |theme| {
            let tinted = color::Palette {
                accent,
                ..glassy(theme)
            };
            container::Style {
                border: iced::border::rounded(iced::border::Radius {
                    top_left: cr::WALLPAPER_RADIUS,
                    top_right: cr::WALLPAPER_RADIUS,
                    ..Default::default()
                }),
                ..theme::veil(theme::top_bar_fill(&tinted, 0.0, bar_look))
            }
        });
    let radius = (values.corners.radius() * scale * 4.0).min(height * 0.2);
    let button = container(space())
        .width(width * 0.12)
        .height(height * 0.08)
        .style(move |_| container::Style {
            border: iced::border::rounded(height * 0.04),
            ..theme::veil(accent)
        });
    let window = container(button)
        .width(width * 0.5)
        .height(height * 0.42)
        .padding(height * 0.06)
        .align_x(iced::alignment::Horizontal::Right)
        .align_y(iced::alignment::Vertical::Bottom)
        .style(move |theme| {
            let glassy = glassy(theme);
            container::Style {
                border: iced::Border {
                    color: glassy.border.exact(),
                    width: 1.0,
                    radius: radius.into(),
                },
                ..theme::veil(glassy.window)
            }
        });
    let icon = values.dock_size * scale * 2.0;
    let mut icons = Row::new().spacing(icon * 0.3);
    for _ in 0..4 {
        icons = icons.push(container(space()).width(icon).height(icon).style(move |_| {
            container::Style {
                border: iced::border::rounded(icon * 0.25),
                ..theme::veil(color::Color { a: 0.85, ..accent })
            }
        }));
    }
    let dock = container(icons)
        .padding(icon * 0.25)
        .style(move |theme| container::Style {
            border: iced::border::rounded(icon * 0.45),
            ..theme::veil(glassy(theme).dock_glass)
        });
    let overlay = column![
        bar,
        container(window).center_x(width).center_y(Length::Fill),
        container(dock).center_x(width).padding([0.0, 0.0]),
        space().height(height * 0.04),
    ]
    .width(width)
    .height(height);
    container(stack![picture, overlay])
        .width(width)
        .height(height)
        .clip(true)
        .into()
}

/// A font to choose on « Texte » (lot PZ-06): an installed family, or the house one (`None`),
/// shown by the name `.1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FontChoice(pub Option<&'static str>, pub &'static str);

impl std::fmt::Display for FontChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0.unwrap_or(self.1))
    }
}
