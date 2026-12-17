//! What the Games interface draws (lots J-24 and J-27), after the « Mode jeu » board: behind
//! everything the focused game's picture, blurred, sliding a little with the focus; the header
//! with its three sections and its status (lot J-37), or one level down the back button that
//! names where B leads; « Accueil » (`home`, lot J-38); the library's grid, the focused cover
//! growing with a glow; the downloads; a game's page over its sharp picture, with its figures
//! and its actions; the sheets over it; placeholders that breathe while the library loads; the
//! controller's hints at the bottom.

use games::source::{Health, Id, Listed, Runtime, Status};
use iced::widget::{Space, button, column, container, image, pin, row, stack, text};
use iced::{Alignment, ContentFit, Element, Length, Padding};
use sherlock_ui::games::{self as look, text as t};
use sherlock_ui::theme::palette;
use sherlock_ui::typography;

use crate::app::{App, Busy, Message, Picture, Screen, Sheet, Tab, Target};

mod auth;
mod controllers;
mod downloads;
mod home;
mod launch;
mod leave;
pub(crate) mod library;
mod menu;
mod notice;
mod onboarding;
mod options;
mod page;
mod panel;
mod quick;
pub use panel::PANEL_LIST;
pub use quick::QUICK_LIST;
mod settings;
pub use settings::SETTINGS_LIST;
mod sherlock;
mod toast;
mod unwheeled;

use unwheeled::unwheeled;

type Part<'a> = Element<'a, Message>;
/// A button's style chosen at run time.
type Style = Box<dyn Fn(&iced::Theme, button::Status) -> button::Style>;

fn label<'a>(words: impl text::IntoFragment<'a>, size: f32) -> text::Text<'a> {
    text(words).size(size)
}

/// A button of the game mode that says it is pressed (lot UX-32d): it sinks as the kit's
/// controls do and takes its style's press color, under the pointer, and `held` after the
/// controller or the keyboard chose it (`App::shows_press`), so that A is seen as a click is.
/// Under « Réduire les animations » the color alone.
fn pressing<'a>(
    held: bool,
    button: button::Button<'a, Message>,
    style: impl Fn(&iced::Theme, button::Status) -> button::Style + 'a,
) -> Part<'a> {
    pressing_if(true, held, button, style)
}

/// `pressing` for a button that may be off: an `enabled` one only says a press.
fn pressing_if<'a>(
    enabled: bool,
    held: bool,
    button: button::Button<'a, Message>,
    style: impl Fn(&iced::Theme, button::Status) -> button::Style + 'a,
) -> Part<'a> {
    let held = held && enabled;
    let button = button.style(move |theme, status| {
        style(
            theme,
            if held {
                button::Status::Pressed
            } else {
                status
            },
        )
    });
    if !enabled {
        return button.into();
    }
    sherlock_ui::animated::hoverable(button, sherlock_ui::color::TRANSPARENT, 0.0)
        .press_scale(sherlock_ui::metrics::PRESS_SCALE)
        .held(held)
        .into()
}

/// The cover of a game without a picture we may show (lot G-14e): no art of Star Citizen's or
/// Minecraft's may be shipped, and Lutris gives none. A deep ground of its own, always the same
/// for the game (`look::generated_cover`), its name large at the bottom on the left, as a
/// poster's title.
fn generated_cover<'a>(id: &Id, name: &'a str, size: f32) -> Element<'a, Message> {
    container(
        text(name)
            .size(size)
            .font(typography::ui_semibold())
            .line_height(1.1)
            .wrapping(text::Wrapping::WordOrGlyph),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(look::SMALL_GAP + 2.0)
    .align_x(Alignment::Start)
    .align_y(Alignment::End)
    .clip(true)
    .style(look::generated_cover(id.as_str()))
    .into()
}

fn title<'a>(words: impl text::IntoFragment<'a>, size: f32) -> text::Text<'a> {
    text(words).size(size).font(typography::title())
}

/// A secondary text: descriptions, values.
fn muted<'a>(words: impl text::IntoFragment<'a>, size: f32) -> text::Text<'a> {
    text(words).size(size).style(|theme| text::Style {
        color: Some(palette(theme).text_secondary.into()),
    })
}

/// An overline: a section's label, in capitals.
fn overline<'a>(words: &str) -> text::Text<'a> {
    text(words.to_uppercase())
        .size(look::overline_size())
        .font(typography::ui_semibold())
        .style(|theme| text::Style {
            color: Some(palette(theme).text_secondary.into()),
        })
}

impl App {
    /// `pic` filling a `width` by `height` box: cropped to its shape, never drawn outside it.
    fn fill(
        &self,
        pic: &crate::picture::Pic,
        width: f32,
        height: f32,
        radius: f32,
    ) -> image::Image {
        image(self.fitted(pic, width, height, radius))
            .content_fit(ContentFit::Fill)
            .width(width)
            .height(height)
    }

    pub fn view_window(&self, id: iced::window::Id) -> Part<'_> {
        if self.is_quick_window(id) {
            return self.quick_view();
        }
        if self.is_toast_window(id) {
            return self.toast_view();
        }
        self.view()
    }

    pub fn view(&self) -> Part<'_> {
        if self.onboarding.is_some() || self.connecting.is_some() {
            return self.onboarding_view();
        }
        if let Some(launch) = &self.launch {
            return self.launch_view(launch);
        }
        let entered = self.motion.entered();
        let rise = (1.0 - entered) * look::SCREEN_RISE;
        let (background, page): (Part<'_>, Part<'_>) = match &self.screen {
            // A message screen replaces everything, the header too: its buttons say the way
            // out, and ≡ opens « Menu » with « Revenir au bureau ».
            Screen::NoSource => (
                self.backdrop(),
                self.message_screen(
                    t::NO_STEAM.get(),
                    t::NO_STEAM_LINE.get(),
                    vec![(Target::Desktop, t::BACK_TO_DESKTOP.get().to_owned())],
                ),
            ),
            Screen::SignIn => (
                self.backdrop(),
                self.message_screen(
                    t::SIGN_IN.get(),
                    t::SIGN_IN_LINE.get(),
                    vec![
                        (Target::SignIn, t::SIGN_IN_STEAM.get().to_owned()),
                        (Target::Desktop, t::BACK_TO_DESKTOP.get().to_owned()),
                    ],
                ),
            ),
            Screen::LauncherDown => (self.backdrop(), self.launcher_down()),
            Screen::Tab(Tab::Home) => (self.backdrop(), self.home()),
            Screen::Tab(Tab::Library) => (self.backdrop(), self.library_section()),
            Screen::Tab(Tab::Downloads) => (self.backdrop(), self.downloads_page()),
            Screen::Controllers => (
                self.backdrop(),
                column![self.back_button()]
                    .push(self.banner_part())
                    .push(self.controllers_page())
                    .spacing(look::GAP)
                    .into(),
            ),
            Screen::Game(id) => (self.page_picture(id), self.page(id)),
        };
        let mut body = column![].spacing(look::GAP);
        if matches!(self.screen, Screen::Tab(_)) {
            // The banner under the header, across the page (lot J-40).
            body = body.push(self.header()).push(self.banner_part());
        }
        let body = body
            .push(container(page).height(Length::Fill))
            .push(self.footer())
            .padding(Padding {
                top: look::TOP + rise,
                bottom: look::TOP,
                left: self.margin(),
                right: self.margin(),
            });
        let mut layers = stack![
            container(Space::new().width(Length::Fill).height(Length::Fill)).style(look::screen),
            background,
            body,
        ]
        .width(Length::Fill)
        .height(Length::Fill);
        if let (Screen::Game(_), Some(banner)) = (&self.screen, self.banner_part()) {
            // Under the back button: the page's words are at its bottom.
            layers = layers.push(container(banner).padding(Padding {
                top: look::TOP + look::TAB_HEIGHT + look::SMALL_GAP + rise,
                bottom: 0.0,
                left: self.margin(),
                right: self.margin(),
            }));
        }
        if entered < 1.0 {
            layers = layers.push(
                container(Space::new().width(Length::Fill).height(Length::Fill))
                    .style(look::veil(1.0 - entered)),
            );
        }
        if let (Screen::Game(id), Some(sheet)) = (&self.screen, self.sheet) {
            layers = layers.push(self.sheet_layer(id, sheet));
        }
        if let Some(menu) = &self.account_menu {
            layers = layers.push(self.menu_layer(menu));
        }
        if let Some(options) = &self.options {
            layers = layers.push(self.options_layer(options));
        }
        if let Some(band) = self.discord_band() {
            layers = layers.push(band);
        }
        // The toast, above the hints (lot J-40).
        if let Some(toast) = self.toast_part(look::TOP + look::FOOTER_HEIGHT + look::TOAST_LIFT) {
            layers = layers.push(toast);
        }
        // « Paramètres » opened from « Menu » (lot J-59).
        if let Some(page) = self
            .settings
            .as_ref()
            .filter(|s| s.from == crate::settings::Origin::Menu)
        {
            layers = layers.push(self.settings_layer(page));
        }
        // Over « Accès rapide » when it is open, in its own surface.
        if let Some(leave) = self.leave.as_ref().filter(|_| self.menu.is_none()) {
            layers = layers.push(self.leave_layer(leave));
        }
        // polkit's question, over everything (lot J-60).
        if let Some(auth) = self.auth.as_ref().filter(|_| self.menu.is_none()) {
            layers = layers.push(self.auth_layer(auth));
        }
        layers.into()
    }

    /// Under Discord's window shown over the screen (lot Q-220), in the band it leaves at the
    /// bottom: that Discord runs on once hidden, with a controller that it needs a mouse or a
    /// keyboard (lot J-49), and the button that hides it; « Terminé » in its sign-in frame,
    /// which hides it too.
    fn discord_band(&self) -> Option<Part<'_>> {
        if self.discord_panel != crate::quick::Panel::Shown {
            return None;
        }
        let height = self.logical().height * (1.0 - look::DISCORD_PANEL.1) / 2.0;
        let signing_in = matches!(
            self.connecting,
            Some((crate::onboarding::Service::Discord, _))
        );
        let (words, press) = if signing_in {
            (
                t::CONNECT_DONE.get(),
                Message::Activate(Target::ConnectDone),
            )
        } else {
            (t::DISCORD_HIDE.get(), Message::DiscordPanel(false))
        };
        let hide = pressing(
            false,
            button(label(words, look::body_size()).font(typography::ui_semibold()))
                .padding([4.0, look::TAB_PADDING])
                .on_press(press),
            look::action(true),
        );
        let mut words = column![
            sherlock_ui::component::ellipsis(t::DISCORD_OVER.get())
                .size(look::body_size())
                .width(Length::Fill),
        ]
        .spacing(2)
        .width(Length::Fill);
        // With a controller, that Discord needs a mouse or a keyboard (lot J-49).
        if self.input.now.marks() {
            words = words.push(
                sherlock_ui::component::ellipsis(t::DISCORD_POINTER.get())
                    .size(look::meta_size())
                    .color(sherlock_ui::color::palette().text_secondary)
                    .width(Length::Fill),
            );
        }
        let line = row![
            sherlock_ui::component::icon(
                sherlock_ui::icon::Icon::Microphone,
                look::QUICK_ICON,
                sherlock_ui::color::palette().text_primary
            ),
            words,
            self.mark(look::Button::East),
            hide,
        ]
        .spacing(look::SMALL_GAP)
        .align_y(Alignment::Center);
        Some(
            column![
                Space::new().height(Length::Fill),
                container(line)
                    .padding([0.0, self.margin()])
                    .width(Length::Fill)
                    .height(height)
                    .align_y(Alignment::Center)
                    .style(look::screen),
            ]
            .into(),
        )
    }

    /// The focused game's picture, blurred, across the screen; the one before fading out.
    fn backdrop(&self) -> Part<'_> {
        let room = look::PARALLAX_STEP * look::PARALLAX_COLUMNS as f32;
        let size = self.logical();
        let shown = self.motion.backdrop_shown();
        let mut layers = stack![].width(Length::Fill).height(Length::Fill);
        for (game, opacity) in [
            (&self.motion.previous, 1.0 - shown),
            (&self.motion.backdrop, shown),
        ] {
            let Some(pic) = game
                .as_deref()
                .and_then(Id::parse)
                .and_then(|id| self.handle(&id, Picture::Backdrop))
            else {
                continue;
            };
            if opacity <= 0.0 {
                continue;
            }
            let (w, h) = (size.width + 2.0 * room, size.height);
            let picture = self
                .fill(pic, w, h, 0.0)
                .opacity(opacity * look::BACKDROP_OPACITY);
            layers = layers.push(
                pin(picture)
                    .x(self.motion.parallax() - room)
                    .width(Length::Fill)
                    .height(Length::Fill),
            );
        }
        layers = layers.push(
            container(Space::new().width(Length::Fill).height(Length::Fill))
                .style(look::backdrop_scrim),
        );
        container(layers).clip(true).into()
    }

    /// The controller used last (lot J-52), and its charge when its driver gives it: in the
    /// header and in « Accès rapide ».
    fn pad_status<'a>(&self) -> Option<Part<'a>> {
        let pad = self.shown_controller()?;
        let ink = sherlock_ui::color::palette().text_primary;
        let mut part = row![sherlock_ui::component::icon(
            sherlock_ui::icon::Icon::Gamepad,
            20.0,
            ink
        )]
        .spacing(look::TIGHT)
        .align_y(Alignment::Center);
        if let Some(percent) = pad.battery {
            part = part.push(
                label(
                    sherlock_ui::t!("games-battery-level", percent = percent),
                    look::body_size(),
                )
                .font(typography::ui_semibold()),
            );
        }
        Some(part.into())
    }

    /// The header of the sections (lot J-37): the three sections between the marks of LB and
    /// RB, the current one in cream, « Téléchargements » with its count; then the search field,
    /// the controller used and its charge, the network, the time, and the round button of
    /// « Menu ». None of it is in the focus path: LB RB, Y and ≡ reach it, and the pointer.
    fn header(&self) -> Part<'_> {
        let chosen = match &self.screen {
            Screen::Tab(tab) => Some(*tab),
            _ => None,
        };
        let mut tabs = row![self.mark(look::Button::Previous)]
            .spacing(look::TABS_PADDING)
            .align_y(Alignment::Center);
        for tab in Tab::ALL {
            let font = if Some(tab) == chosen {
                typography::ui_semibold()
            } else {
                typography::ui()
            };
            let mut words = row![label(tab.label().get(), look::body_size()).font(font)]
                .spacing(look::TIGHT)
                .align_y(Alignment::Center);
            let count = self.downloads().len();
            if tab == Tab::Downloads && count > 0 {
                words = words.push(
                    container(
                        label(count.to_string(), typography::small_size())
                            .font(typography::ui_semibold()),
                    )
                    .center(look::BADGE)
                    .style(look::badge),
                );
            }
            tabs = tabs.push(self.focusable(
                Target::Tab(tab),
                words,
                look::tab(Some(tab) == chosen, false),
            ));
        }
        let tabs = container(tabs.push(self.mark(look::Button::Next)))
            .padding([look::TABS_PADDING, look::TIGHT])
            .style(look::tabs);
        let ink = sherlock_ui::color::palette().text_primary;
        let search_words = if self.search.is_empty() {
            t::SEARCH.get().to_owned()
        } else {
            self.search.clone()
        };
        // While the search is typed it holds the caret, ringed (lot J-39).
        let typing = self.keyboard.is_some();
        let mut field = row![sherlock_ui::component::icon(
            sherlock_ui::icon::Icon::Search,
            18.0,
            sherlock_ui::color::palette().text_secondary,
        )]
        .spacing(look::TIGHT)
        .align_y(Alignment::Center);
        if typing {
            field = field
                .push(sherlock_ui::component::ellipsis(self.search.clone()).size(look::body_size()))
                .push(
                    container(Space::new().width(2.0).height(look::body_size() + 4.0))
                        .style(look::caret),
                )
                .push(Space::new().width(Length::Fill));
        } else {
            field = field.push(
                sherlock_ui::component::ellipsis(search_words)
                    .size(look::body_size())
                    .width(Length::Fill),
            );
        }
        let search = pressing(
            self.shows_press(&Target::Search),
            button(
                container(field.push(self.mark(look::Button::North)))
                    .height(look::TAB_HEIGHT)
                    .align_y(Alignment::Center),
            )
            .padding([0.0, look::SMALL_GAP])
            .width(look::SEARCH_WIDTH)
            .on_press(Message::Activate(Target::Search)),
            look::back(typing),
        );
        let mut status = row![].spacing(look::SMALL_GAP).align_y(Alignment::Center);
        if let Some(pad) = self.pad_status() {
            status = status.push(pad);
        }
        match self.quick.online {
            Some(true) => {
                status = status.push(sherlock_ui::component::icon(
                    sherlock_ui::icon::Icon::Network,
                    20.0,
                    ink,
                ));
            }
            Some(false) => {
                let amber = sherlock_ui::color::palette().amber_text;
                status = status.push(
                    row![
                        sherlock_ui::component::icon(
                            sherlock_ui::icon::Icon::NetworkOff,
                            20.0,
                            amber
                        ),
                        label(t::OFFLINE.get(), look::body_size())
                            .font(typography::ui_semibold())
                            .color(amber),
                    ]
                    .spacing(look::TIGHT)
                    .align_y(Alignment::Center),
                );
            }
            None => {}
        }
        status = status.push(
            label(self.clock.clone().unwrap_or_else(clock), look::body_size())
                .font(typography::ui_semibold()),
        );
        // The « Menu » panel (lot J-36), named under the pointer and in the hints.
        let menu = iced::widget::tooltip(
            self.focusable(
                Target::Accounts,
                row![
                    sherlock_ui::component::icon(sherlock_ui::icon::Icon::Person, 18.0, ink),
                    self.mark(look::Button::Start),
                ]
                .spacing(look::TIGHT)
                .align_y(Alignment::Center),
                look::back(self.account_menu.is_some()),
            ),
            container(label(t::HINT_MENU.get(), look::meta_size()))
                .padding(sherlock_ui::metrics::MENU_PADDING)
                .style(sherlock_ui::theme::tooltip),
            iced::widget::tooltip::Position::Bottom,
        );
        row![
            tabs,
            Space::new().width(Length::Fill),
            row![search, status, menu]
                .spacing(look::GAP)
                .align_y(Alignment::Center),
        ]
        .spacing(look::GAP)
        .height(look::HEADER_HEIGHT)
        .align_y(Alignment::Center)
        .into()
    }

    /// The back button of a level below (lot J-37), where the header was: it names where B
    /// leads. Not in the focus path, since B is what it does.
    fn back_button(&self) -> Part<'_> {
        pressing(
            self.shows_press(&Target::Back),
            button(
                row![
                    back_icon(),
                    label(self.back_label().get(), look::body_size())
                ]
                .spacing(look::TIGHT)
                .align_y(Alignment::Center),
            )
            .padding([12.0, look::TAB_PADDING])
            .on_press(Message::Activate(Target::Back)),
            look::back(false),
        )
    }

    /// A part the controller can reach: a button whose style rings it when focused.
    fn focusable<'a>(
        &self,
        target: Target,
        content: impl Into<Part<'a>>,
        style: impl Fn(&iced::Theme, button::Status) -> button::Style + 'a,
    ) -> Part<'a> {
        pressing(
            self.shows_press(&target),
            button(
                container(content)
                    .height(look::TAB_HEIGHT)
                    .align_y(Alignment::Center),
            )
            .padding([0.0, look::TAB_PADDING])
            .on_press(Message::Activate(target)),
            style,
        )
    }

    /// The height the page has between the header and the hints, under the banner when one
    /// shows.
    pub fn page_room(&self) -> f32 {
        let banner = if self.banner().is_some() {
            sherlock_ui::games_notice::BANNER_HEIGHT + look::GAP
        } else {
            0.0
        };
        self.logical().height
            - 2.0 * look::TOP
            - look::HEADER_HEIGHT
            - look::FOOTER_HEIGHT
            - 2.0 * look::GAP
            - banner
    }

    /// The short state under a cover: Proton or Natif when installed, else where it stands.
    pub(crate) fn state_line(&self, id: &Id) -> String {
        if self.queued(id) {
            return t::QUEUED.get().to_owned();
        }
        if let Some(since) = self.stalled(id) {
            let name = self.source(id).map_or("Steam", |s| s.name());
            return match self.health(id) {
                Health::Stalled => sherlock_ui::t!("games-download-launcher-stalled", name = name),
                Health::Stopped | Health::Crashing => {
                    sherlock_ui::t!("games-download-launcher-stopped", name = name)
                }
                Health::Fine => sherlock_ui::t!(
                    "games-download-stalled",
                    duration = look::duration(since.as_secs())
                ),
            };
        }
        if let Some(progress) = self.progress(id) {
            return match progress.status {
                Status::Downloading => match fraction(progress) {
                    Some(f) => sherlock_ui::t!("games-percent", value = (f * 100.0).floor() as u32),
                    None => t::QUEUED.get().to_owned(),
                },
                Status::Queued | Status::Installed => t::QUEUED.get().to_owned(),
                Status::Paused => t::PAUSED.get().to_owned(),
                Status::Validating => t::VALIDATING.get().to_owned(),
                Status::Uninstalling => t::UNINSTALLING.get().to_owned(),
                Status::Damaged => t::DAMAGED.get().to_owned(),
                Status::Failed(fault) => fault_words(fault).get().to_owned(),
            };
        }
        match self.game(id) {
            Some(game) if game.installed => {
                self.runtime(id).unwrap_or(t::INSTALLED.get()).to_owned()
            }
            Some(_) => t::NOT_INSTALLED.get().to_owned(),
            None => String::new(),
        }
    }

    /// Proton or Natif, as the source knows it.
    fn runtime(&self, id: &Id) -> Option<&'static str> {
        let details = self.full.details.get(id)?;
        match details.runtime {
            Runtime::Compat => Some(t::PROTON.get()),
            Runtime::Native => Some(t::NATIVE.get()),
            Runtime::Unknown => None,
        }
    }

    /// The game's name: its logo when Steam has one, its title otherwise.
    fn name_mark<'a>(&'a self, game: &'a Listed) -> Part<'a> {
        match self.handle(&game.id, Picture::Logo) {
            Some(pic) => {
                let (width, height) = logo_size(pic.width, pic.height);
                image(pic.handle.clone())
                    .content_fit(ContentFit::Contain)
                    .width(width)
                    .height(height)
                    .into()
            }
            None => title(game.name.as_str(), look::hero_title_size()).into(),
        }
    }

    /// « 4,2 Go sur 12,4 Go · 18 Mo/s, encore 7 min ».
    pub(crate) fn progress_line(&self, id: &Id) -> String {
        let Some(progress) = self.progress(id) else {
            return String::new();
        };
        let mut line = sherlock_ui::t!(
            "games-progress",
            done = look::bytes(progress.done),
            total = look::bytes(progress.total)
        );
        if let Some((speed, Some(left))) = self.rate(id) {
            line = format!(
                "{line} · {}",
                sherlock_ui::t!(
                    "games-speed",
                    speed = look::bytes(speed as u64),
                    left = look::duration(left)
                )
            );
        }
        line
    }

    fn busy_line<'a>(&self, busy: &Busy) -> Part<'a> {
        let mut line = row![
            sherlock_ui::component::spinner(16.0),
            label(busy.label.clone(), look::body_size())
        ]
        .spacing(look::TIGHT + 2.0)
        .align_y(Alignment::Center);
        if let Some((done, total)) = &busy.bytes {
            let done = done.load(std::sync::atomic::Ordering::Relaxed);
            line = line.push(muted(
                sherlock_ui::t!(
                    "games-moving",
                    done = look::bytes(done),
                    total = look::bytes(*total)
                ),
                look::meta_size(),
            ));
        }
        line.into()
    }

    /// Where the log of `id`'s failed install is, the home written `~` (lot G-08b).
    pub(crate) fn install_log_line(&self, id: &Id) -> Option<String> {
        let path = self.source(id)?.install_log(id)?;
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
        let shown = match home.as_deref().and_then(|h| path.strip_prefix(h).ok()) {
            Some(rest) => format!("~/{}", rest.display()),
            None => path.display().to_string(),
        };
        Some(sherlock_ui::t!("games-failed-log", path = shown))
    }

    /// The tool chosen for the game, the source's default otherwise.
    fn tool_short(&self, id: &Id) -> String {
        let chosen = self.source(id).and_then(|s| s.chosen_tool(id));
        chosen
            .and_then(|name| {
                self.full
                    .tools
                    .iter()
                    .find(|t| t.name == name)
                    .map(|t| t.display.clone())
                    .or(Some(name))
            })
            .unwrap_or_else(|| t::PROTON_DEFAULT.get().to_owned())
    }

    /// The sheet in the middle of the window, on its veil. On its way in (lot UX-11) the veil
    /// fades in and the sheet grows into place with it, as every sheet of the desktop
    /// (`motion::Appear::SHEET`); at rest it is the veil and the sheet.
    fn sheet_layer(&self, id: &Id, sheet: Sheet) -> Part<'_> {
        let pose = self.motion.sheet_pose();
        if pose.is_rest() {
            return container(self.sheet(id, sheet))
                .center(Length::Fill)
                .style(look::scrim)
                .into();
        }
        let veil =
            container(Space::new().width(Length::Fill).height(Length::Fill)).style(look::scrim);
        iced::widget::stack![
            sherlock_ui::animated::reveal(veil).opacity(pose.opacity),
            container(sherlock_ui::animated::reveal(self.sheet(id, sheet)).pose(pose))
                .center(Length::Fill),
        ]
        .into()
    }

    fn sheet(&self, id: &Id, sheet: Sheet) -> Part<'_> {
        let name = self.game(id).map(|g| g.name.as_str()).unwrap_or_default();
        let (heading, line): (String, Option<String>) = match sheet {
            Sheet::Uninstall => (
                sherlock_ui::t!("games-uninstall-title", game = name),
                Some(self.uninstall_line(id)),
            ),
            Sheet::Sherlock => return self.sherlock_sheet(name),
            Sheet::Install => return self.install_sheet(id, name),
        };
        let mut parts =
            column![title(heading, look::section_title_size())].spacing(look::TIGHT + 4.0);
        if let Some(line) = line {
            parts = parts.push(muted(line, look::body_size()));
        }
        for line in self.targets() {
            for target in line {
                parts = parts.push(self.sheet_choice(target));
            }
        }
        container(parts)
            .padding(look::SHEET_PADDING)
            .width(look::SHEET_WIDTH)
            .style(look::sheet)
            .into()
    }

    /// « Installer » (issue #897): the size, the libraries with their free space, and what
    /// happens next; then « Installer », or « Continuer dans Steam » when Steam's dialog
    /// has to show.
    fn install_sheet<'a>(&'a self, id: &Id, name: &str) -> Part<'a> {
        use crate::app::install::Choice;
        let needed = self.game(id).and_then(|g| g.size);
        let mut parts = column![title(
            sherlock_ui::t!("games-install-title", game = name),
            look::section_title_size()
        )]
        .spacing(look::TIGHT + 4.0);
        if let Some(size) = needed {
            parts = parts.push(muted(
                sherlock_ui::t!("games-install-size", size = look::bytes(size)),
                look::body_size(),
            ));
        }
        for index in 0..self.full.libraries.len() {
            if let Some((card, _)) = self.library_card(index, needed) {
                parts = parts.push(
                    container(card)
                        .padding(look::CHOICE_PADDING)
                        .width(Length::Fill)
                        .style(look::field),
                );
            }
        }
        let next = match self.install_choice(id) {
            Choice::Unseen => t::INSTALL_LINE,
            Choice::Libraries => t::INSTALL_CHOOSE,
            Choice::NoRoom => t::INSTALL_NO_ROOM,
        };
        parts = parts.push(muted(next.get(), look::body_size()));
        for line in self.targets() {
            for target in line {
                parts = parts.push(self.sheet_choice(target));
            }
        }
        container(parts)
            .padding(look::SHEET_PADDING)
            .width(look::SHEET_WIDTH)
            .style(look::sheet)
            .into()
    }

    /// A library's name, its free space, whether `needed` fits, and how full it is; whether it
    /// fits.
    fn library_card<'a>(
        &self,
        index: usize,
        needed: Option<u64>,
    ) -> Option<(iced::widget::Column<'a, Message>, bool)> {
        let library = self.full.libraries.get(index)?;
        let path = library.path.display().to_string();
        let name = library.label.clone().unwrap_or(path);
        let mut words = column![label(name, look::body_size()).font(typography::ui_semibold())];
        let mut room = true;
        if let Some(space) = library.space {
            words = words.push(muted(
                sherlock_ui::t!(
                    "games-free",
                    free = look::bytes(space.free),
                    total = look::bytes(space.total)
                ),
                look::meta_size(),
            ));
            if let Some(needed) = needed
                && needed > space.free
            {
                room = false;
                words = words.push(label(
                    sherlock_ui::t!(
                        "games-not-enough",
                        needed = look::bytes(needed),
                        free = look::bytes(space.free)
                    ),
                    look::meta_size(),
                ));
            }
            let used = 1.0 - space.free as f32 / space.total.max(1) as f32;
            words = words.push(sherlock_ui::component::progress_bar(used));
        }
        Some((words.spacing(6), room))
    }

    fn sheet_choice<'a>(&self, target: Target) -> Part<'a> {
        let focused = self.is_focused(&target);
        let content: Part<'a> = match &target {
            Target::Confirm if self.sheet == Some(Sheet::Uninstall) => {
                return self.held_confirm(Some(target.clone()), focused, t::HOLD_UNINSTALL);
            }
            Target::ConfirmAll => {
                return self.held_confirm(Some(target.clone()), focused, t::HOLD_UNINSTALL_ALL);
            }
            Target::Confirm if self.sheet == Some(Sheet::Install) => {
                let unseen = matches!(&self.screen, Screen::Game(id)
                    if self.install_choice(id) == crate::app::install::Choice::Unseen);
                let words = if unseen {
                    t::INSTALL
                } else {
                    t::INSTALL_IN_STEAM
                };
                label(words.get(), look::body_size())
                    .font(typography::ui_semibold())
                    .into()
            }
            Target::Confirm => label(t::UNINSTALL_CONFIRM.get(), look::body_size())
                .font(typography::ui_semibold())
                .into(),
            Target::Back => label(t::CANCEL.get(), look::body_size()).into(),
            _ => match self.words(&target) {
                Some(words) => label(words, look::body_size()).into(),
                None => Space::new().into(),
            },
        };
        let style: Style = match target {
            Target::Confirm if self.sheet == Some(Sheet::Uninstall) => {
                Box::new(look::danger(focused))
            }
            Target::Confirm => Box::new(look::play(focused)),
            Target::Back => Box::new(look::action(focused)),
            _ => Box::new(look::choice(false, focused)),
        };
        pressing(
            self.shows_press(&target),
            button(content)
                .padding(look::CHOICE_PADDING)
                .width(Length::Fill)
                .on_press(Message::Activate(target)),
            style,
        )
    }

    /// A screen of one message (lot J-40, design 6.12): its icon, its title, its sentences,
    /// its buttons side by side, the first one the main one.
    fn message_screen<'a>(
        &self,
        heading: impl text::IntoFragment<'a>,
        line: impl text::IntoFragment<'a>,
        actions: Vec<(Target, String)>,
    ) -> Part<'a> {
        let mut parts = column![
            sherlock_ui::component::icon(
                sherlock_ui::icon::Icon::Warning,
                look::MESSAGE_ICON,
                sherlock_ui::color::palette().amber_text,
            ),
            title(heading, look::message_title_size()).align_x(Alignment::Center),
            muted(line, look::body_size()).align_x(Alignment::Center)
        ]
        .spacing(look::MESSAGE_GAP)
        .max_width(look::MESSAGE_WIDTH)
        .align_x(Alignment::Center);
        let shown = !actions.is_empty();
        let mut buttons = row![].spacing(look::MESSAGE_BUTTON_GAP);
        for (i, (target, words)) in actions.into_iter().enumerate() {
            let focused = self.is_focused(&target);
            let style: Style = if i == 0 {
                Box::new(look::play(focused))
            } else {
                Box::new(look::action(focused))
            };
            buttons = buttons.push(pressing(
                self.shows_press(&target),
                button(label(words, look::play_size()).font(typography::ui_semibold()))
                    .height(look::PLAY_HEIGHT)
                    .padding(look::PLAY_PADDING)
                    .on_press(Message::Activate(target)),
                style,
            ));
        }
        if shown {
            parts = parts.push(container(buttons).padding(Padding {
                top: look::MESSAGE_BUTTONS_LIFT,
                ..Padding::ZERO
            }));
        }
        container(parts).center(Length::Fill).into()
    }

    /// The background launcher crashed twice in a row or hung (issues #863, #886): what
    /// happened and what to do, « Relancer Steam » first; « Revenir au bureau » to read its
    /// journal when it crashed.
    fn launcher_down(&self) -> Part<'_> {
        let (name, health) = self.trouble().unwrap_or(("Steam", Health::Crashing));
        let relaunch = (
            Target::Retry,
            sherlock_ui::t!("games-relaunch", name = name),
        );
        let later = (Target::Later, t::LATER.get().to_owned());
        let (heading, line, actions) = if health == Health::Stalled {
            (
                sherlock_ui::t!("games-launcher-stalled", name = name),
                sherlock_ui::t!("games-launcher-stalled-line", name = name),
                vec![relaunch, later],
            )
        } else {
            (
                sherlock_ui::t!("games-launcher-crashed", name = name),
                sherlock_ui::t!("games-launcher-crashed-line", name = name),
                vec![
                    relaunch,
                    later,
                    (Target::Desktop, t::BACK_TO_DESKTOP.get().to_owned()),
                ],
            )
        };
        self.message_screen(heading, line, actions)
    }

    /// The mark of `button` for the input used last.
    fn mark<'a>(&self, button: look::Button) -> Part<'a> {
        self.mark_of(button, false)
    }

    /// The mark of `button` for the input used last: a controller's letters or shape, or the
    /// cap of the key that does the same (lot J-35); cream for the main hint. The marks of the
    /// input before cross-fade out over `input::FADE`.
    fn mark_of<'a>(&self, button: look::Button, main: bool) -> Part<'a> {
        let used = self.input;
        let fade = used.fade(self.motion.now);
        if fade >= 1.0 || used.before.marks() == used.now.marks() {
            return self.mark_in(used.now, button, main, 1.0);
        }
        // The new mark first: it gives the size.
        stack![
            self.mark_in(used.now, button, main, fade),
            self.mark_in(used.before, button, main, 1.0 - fade)
        ]
        .into()
    }

    fn mark_in<'a>(
        &self,
        input: crate::input::Input,
        button: look::Button,
        main: bool,
        opacity: f32,
    ) -> Part<'a> {
        if !input.marks() {
            return container(
                label(look::key_cap(button).get(), look::glyph_size())
                    .font(typography::ui_semibold())
                    .wrapping(text::Wrapping::None),
            )
            .center_y(look::BUTTON_GLYPH)
            .padding([0.0, look::GLYPH_PADDING])
            .style(look::mark(main, true, opacity))
            .into();
        }
        let face = look::face(family(self.kind), button);
        let inner: Part<'a> = match (face, look::shape_svg(face)) {
            (_, Some(drawing)) => {
                let ink = look::mark_ink(main, opacity);
                iced::widget::svg(iced::widget::svg::Handle::from_memory(drawing.as_bytes()))
                    .width(look::GLYPH_SHAPE)
                    .height(look::GLYPH_SHAPE)
                    .style(move |_, _| iced::widget::svg::Style {
                        color: Some(ink.into()),
                    })
                    .into()
            }
            (look::Face::Letters(letters), None) => label(letters, look::glyph_size())
                .font(typography::ui_semibold())
                .wrapping(text::Wrapping::None)
                .into(),
            _ => Space::new().into(),
        };
        container(inner)
            .center_y(look::BUTTON_GLYPH)
            .padding([0.0, look::GLYPH_PADDING])
            .style(look::mark(main, false, opacity))
            .into()
    }

    /// A hint bar: each button's mark and what it does, the first one the main one.
    fn hint_bar<'a>(
        &self,
        hints: impl IntoIterator<Item = (look::Button, &'a str)>,
    ) -> iced::widget::Row<'a, Message> {
        hints.into_iter().enumerate().fold(
            row![].spacing(look::HINT_GAP).align_y(Alignment::Center),
            |bar, (i, (button, words))| {
                bar.push(
                    row![
                        self.mark_of(button, i == 0),
                        muted(words, look::hint_size())
                    ]
                    .spacing(look::TIGHT)
                    .align_y(Alignment::Center),
                )
            },
        )
    }

    /// What the buttons do on the focused part, in the marks of the input used last.
    fn footer(&self) -> Part<'_> {
        // A panel open carries its own.
        let hints = self.hint_bar(
            self.hints()
                .into_iter()
                .filter(|_| {
                    // Sherlock's sheet draws its own (lot J-51).
                    self.account_menu.is_none()
                        && self.options.is_none()
                        && self.sheet != Some(Sheet::Sherlock)
                })
                .map(|h| (h.button, h.words.get())),
        );
        let mut line = row![hints]
            .align_y(Alignment::Center)
            .height(look::FOOTER_HEIGHT);
        if let (Screen::Tab(_), Some(busy)) = (&self.screen, &self.busy) {
            line = line.push(Space::new().width(Length::Fill));
            line = line.push(self.busy_line(busy));
        }
        line.into()
    }

    /// A destructive confirmation: held with the controller, the keyboard or the pointer, its
    /// frame filling as it is held.
    /// `target`, when given, is the choice of a sheet that may hold two: only the one held fills
    /// (lot G-08b).
    fn held_confirm<'a>(
        &self,
        target: Option<Target>,
        focused: bool,
        words: sherlock_ui::i18n::Tr,
    ) -> Part<'a> {
        let held = match &target {
            Some(target) if self.focused().as_ref() != Some(target) => 0.0,
            _ => self.held(),
        };
        let fill: Part<'a> = if held > 0.0 {
            let share = (held * 1000.0) as u16;
            row![
                container(Space::new().width(Length::Fill).height(Length::Fill))
                    .width(Length::FillPortion(share.max(1)))
                    .style(look::hold_fill),
                Space::new()
                    .width(Length::FillPortion(1000 - share.min(999)))
                    .height(Length::Fill),
            ]
            .into()
        } else {
            Space::new().width(Length::Fill).height(Length::Fill).into()
        };
        let content = stack![
            fill,
            container(
                row![
                    self.mark(look::Button::South),
                    label(words.get(), look::body_size()).font(typography::ui_semibold())
                ]
                .spacing(look::TIGHT + 2.0)
                .align_y(Alignment::Center)
            )
            .padding(look::CHOICE_PADDING)
            .width(Length::Fill)
        ];
        iced::widget::mouse_area(
            container(content)
                .width(Length::Fill)
                .height(look::PLAY_HEIGHT)
                .padding(look::RING)
                .clip(true)
                .style(look::held(focused)),
        )
        .on_press(if target == Some(Target::ConfirmAll) {
            Message::Activate(Target::ConfirmAll)
        } else {
            Message::HoldStart
        })
        .on_release(Message::HoldEnd)
        .into()
    }

    /// A keyboard: its field with `icon`, its keys. The search's has no field: the header's
    /// holds its text (lot J-39).
    fn keys<'a>(
        &self,
        keyboard: &'a crate::osk::Keyboard,
        icon: Option<sherlock_ui::icon::Icon>,
    ) -> Part<'a> {
        let field = icon.map(|icon| {
            container(
                row![
                    sherlock_ui::component::icon(
                        icon,
                        20.0,
                        sherlock_ui::color::palette().text_secondary,
                    ),
                    label(keyboard.shown(), look::key_size()),
                    container(Space::new().width(2.0).height(look::key_size() + 4.0))
                        .style(look::caret),
                ]
                .spacing(look::TIGHT + 2.0)
                .align_y(Alignment::Center),
            )
            .padding([0.0, look::SMALL_GAP])
            .height(look::FIELD_HEIGHT)
            .width(Length::Fill)
            .align_y(Alignment::Center)
            .style(look::field)
        });
        let key_height = if self.logical().height < look::PANEL_SHORT {
            look::KEY_HEIGHT_SHORT
        } else {
            look::KEY_HEIGHT
        };
        let rows = crate::osk::LAYOUT.iter().enumerate().map(|(r, keys)| {
            let cells = keys.iter().enumerate().map(|(c, key)| {
                let target = Target::Key(r, c);
                let focused = keyboard.focus == crate::focus::Focus::at(r, c);
                let (words, portion): (String, u16) = match key {
                    crate::osk::Key::Char(ch) if keyboard.symbols && r < 4 => {
                        (crate::osk::symbol(*ch).to_string(), 1)
                    }
                    crate::osk::Key::Char(ch) if keyboard.upper => {
                        (ch.to_uppercase().to_string(), 1)
                    }
                    crate::osk::Key::Char(ch) => (ch.to_string(), 1),
                    crate::osk::Key::Shift if keyboard.symbols => ("#+=".to_owned(), 1),
                    crate::osk::Key::Shift => ("⇧".to_owned(), 1),
                    crate::osk::Key::Backspace => ("⌫".to_owned(), 1),
                    crate::osk::Key::Space => (t::KEY_SPACE.get().to_owned(), 4),
                    crate::osk::Key::Done => (t::KEY_DONE.get().to_owned(), 2),
                };
                let style: Style = match key {
                    crate::osk::Key::Done => Box::new(look::play(focused)),
                    crate::osk::Key::Shift if keyboard.upper || keyboard.symbols => {
                        Box::new(look::tab(true, focused))
                    }
                    _ => Box::new(look::key(focused)),
                };
                pressing(
                    self.shows_press(&target),
                    button(
                        container(label(words, look::key_size()).font(typography::ui_medium()))
                            .center(Length::Fill),
                    )
                    .width(Length::FillPortion(portion))
                    .height(key_height)
                    .padding(0)
                    .on_press(Message::Activate(target)),
                    style,
                )
            });
            row(cells).spacing(look::TIGHT).into()
        });
        let mut keys = column![].spacing(look::SMALL_GAP);
        if let Some(field) = field {
            keys = keys.push(field);
        }
        container(keys.push(column(rows).spacing(look::TIGHT)))
            .padding(look::SHEET_PADDING)
            .width(look::KEYBOARD_WIDTH)
            .style(look::sheet)
            .into()
    }
}

/// The focused cover or tile grown by `scale` over its neighbours, with its glow (lot G-13).
/// Grown about its centre, it would be cut by the edges of the line or the grid it sits in: it
/// is moved in just enough to show whole, by its growth at most (`moved_in`).
fn grown<'a>(tile: impl Into<Part<'a>>, scale: f32) -> Part<'a> {
    iced::widget::float(tile)
        .scale(scale)
        .translate(move |bounds, viewport| moved_in(bounds, viewport, scale))
        .style(look::glow)
        .into()
}

/// How far a tile of `bounds` grown by `scale` is moved in to show whole in `viewport`.
///
/// Its edge on the view's, by its growth; nearer the middle, by what would be cut. Past the
/// view's edge, less and less (lot J-58): a tile the wheel or the touchpad scrolls away goes on
/// with its line, cut as its neighbours are, instead of staying pinned at the edge while the
/// rest moves. Never more than its growth.
pub(crate) fn moved_in(
    bounds: iced::Rectangle,
    viewport: iced::Rectangle,
    scale: f32,
) -> iced::Vector {
    let (dx, dy) = (
        bounds.width * (scale - 1.0) / 2.0,
        bounds.height * (scale - 1.0) / 2.0,
    );
    // How far its start is before the view's, its end after the view's: the growth less
    // that distance either way, or nothing.
    let inside = |start: f32, length: f32, from: f32, size: f32, d: f32| {
        let at_start = (d - (from - start).abs()).max(0.0);
        let at_end = (d - ((start + length) - (from + size)).abs()).max(0.0);
        if at_start > 0.0 { at_start } else { -at_end }
    };
    iced::Vector::new(
        inside(bounds.x, bounds.width, viewport.x, viewport.width, dx),
        inside(bounds.y, bounds.height, viewport.y, viewport.height, dy),
    )
}

/// The family of marks of a controller.
fn family(kind: crate::pad::Kind) -> look::Family {
    match kind {
        crate::pad::Kind::Xbox => look::Family::Xbox,
        crate::pad::Kind::PlayStation => look::Family::PlayStation,
        crate::pad::Kind::Nintendo => look::Family::Nintendo,
    }
}

fn back_icon<'a>() -> Part<'a> {
    sherlock_ui::component::icon(
        sherlock_ui::icon::Icon::Back,
        18.0,
        sherlock_ui::color::palette().text_primary,
    )
    .into()
}

/// The share of a download done.
/// Why an install failed, in plain words (lot G-08b).
pub(crate) fn fault_words(fault: games::source::Fault) -> sherlock_ui::i18n::Tr {
    use games::source::Fault;
    match fault {
        Fault::Space => t::FAILED_SPACE,
        Fault::Download => t::FAILED_DOWNLOAD,
        Fault::Checksum => t::FAILED_CHECKSUM,
        Fault::Prepare => t::FAILED_PREPARE,
        Fault::Installer => t::FAILED_INSTALLER,
        Fault::Missing => t::FAILED_MISSING,
        Fault::Busy => t::FAILED_BUSY,
        Fault::Interrupted => t::FAILED_INTERRUPTED,
        Fault::Other => t::FAILED_OTHER,
    }
}

fn fraction(progress: games::source::Progress) -> Option<f32> {
    (progress.total > 0).then(|| progress.done as f32 / progress.total as f32)
}

/// « Aujourd'hui », « Hier », « Il y a 3 jours », or the date.
fn when(seconds: u64) -> String {
    let now = appearance_config::epoch_now();
    let days = (now.saturating_sub(i64::try_from(seconds).unwrap_or(0))) / 86_400;
    match days {
        0 => t::TODAY.get().to_owned(),
        1 => t::YESTERDAY.get().to_owned(),
        2..=30 => sherlock_ui::t!("games-days-ago", days = days),
        _ => match appearance_config::local(i64::try_from(seconds).unwrap_or(0)) {
            Ok(tm) => format!(
                "{:02}/{:02}/{}",
                tm.tm_mday,
                tm.tm_mon + 1,
                tm.tm_year + 1900
            ),
            Err(_) => String::new(),
        },
    }
}

/// The time in the header, « 21:46 ».
pub(crate) fn clock() -> String {
    match appearance_config::local(appearance_config::epoch_now()) {
        Ok(tm) => format!("{:02}:{:02}", tm.tm_hour, tm.tm_min),
        Err(_) => String::new(),
    }
}

/// The size a game's logo is drawn at: as tall as `LOGO_SIZE` allows, its own proportions kept,
/// narrower when it would be too wide. Its box is the logo itself, so it starts on the left
/// edge of the words under it instead of being centred in a wider box.
pub(crate) fn logo_size(width: u32, height: u32) -> (f32, f32) {
    let (most_wide, most_tall) = look::LOGO_SIZE;
    let ratio = width.max(1) as f32 / height.max(1) as f32;
    if most_tall * ratio <= most_wide {
        (most_tall * ratio, most_tall)
    } else {
        (most_wide, most_wide / ratio)
    }
}

#[cfg(test)]
mod logo_tests {
    use super::logo_size;
    use sherlock_ui::games as look;

    #[test]
    fn a_logo_is_drawn_in_a_box_of_its_own_shape_so_it_starts_on_the_left_edge() {
        // Detroit's logo is about 2.7 times as wide as tall: drawn as tall as allowed, its box
        // is exactly its width, with no empty part on its left.
        let (width, height) = logo_size(640, 236);
        assert_eq!(height, look::LOGO_SIZE.1);
        assert!(
            (width / height - 640.0 / 236.0).abs() < 0.01,
            "{width} × {height}"
        );
        assert!(width < look::LOGO_SIZE.0);
    }

    #[test]
    fn a_very_wide_logo_is_narrowed_to_the_most_allowed_and_keeps_its_shape() {
        let (width, height) = logo_size(1000, 100);
        assert_eq!(width, look::LOGO_SIZE.0);
        assert!((width / height - 10.0).abs() < 0.01);
    }

    #[test]
    fn the_logo_is_half_again_as_big_as_before() {
        assert!(look::LOGO_SIZE.1 >= 180.0);
        assert!(look::LOGO_PIXELS as f32 >= look::LOGO_SIZE.1 * 2.0);
    }
}
