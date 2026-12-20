//! Visual library of the desktop.
//!
//! The only place where colors, sizes and interface texts are written. The tokens (`color`,
//! `cursor`, `metrics`, `motion`, `strings`, `texts`, `typography`, `icon`, `app_icon`, `logo`,
//! `window`, `decorations`, `mission_control`, `click`, `osd`, `evidence`, `lock`, `greeter`,
//! `screen_off`, `control_room`, `blur`) depend on nothing, and neither does `gpu`, the choice
//! of the renderer. The theme and the iced components sit behind the `iced` feature, on by
//! default (among them `scroll`, the one scroll area), the `glass` that asks for the blur behind
//! the `layer-shell` feature; `panels`, `launcher` and `apps` hold both, their components behind
//! that feature. `photo`, behind its own feature, turns photos the right way up for every
//! program that draws one. The gallery lives in `examples/gallery`. See
//! `docs/sherlock-ui.md`.

pub mod access;
pub mod android;
pub mod app_icon;
pub mod apps;
pub mod ask;
pub mod auth;
pub mod blur;
pub mod caps_lock;
pub mod categories;
pub mod click;
pub mod clipboard;
pub mod color;
pub mod consent;
pub mod consent_steps;
pub mod control_room;
pub mod corner;
pub mod cursor;
pub mod decorations;
pub mod desktop;
pub mod dock;
pub mod drag;
pub mod dynamic_lock;
pub mod earbuds;
pub mod evidence;
pub mod games;
pub mod games_compat;
pub mod games_notice;
pub mod games_settings;
pub mod gpu;
pub mod greeter;
pub mod i18n;
pub mod icloud;
pub mod icon;
pub mod installer;
pub mod lab;
pub mod launcher;
pub mod light;
pub mod lock;
pub mod logo;
pub mod memory;
pub mod metrics;
pub mod mission_control;
pub mod mode_switch;
pub mod modules;
pub mod motion;
pub mod notifications;
pub mod optical;
pub mod osd;
pub mod panels;
pub mod phone;
pub mod phone_settings;
pub mod pictograms;
pub mod presence;
pub mod program;
pub mod projection;
pub mod said;
pub mod screen_off;
pub mod screen_share;
pub mod screenshot;
pub mod screenshot_tool;
pub mod share;
pub mod sherlock;
pub mod sherlock_app;
pub mod store;
pub mod strings;
pub mod terminal;
pub mod texts;
pub mod tray;
pub mod typography;
pub mod unresponsive;
pub mod wallpapers;
pub mod window;
pub mod window_previews;

#[cfg(feature = "photo")]
pub mod photo;

#[cfg(feature = "iced")]
pub mod animated;
#[cfg(feature = "iced")]
pub mod component;
#[cfg(feature = "iced")]
pub mod confirm;
#[cfg(feature = "iced")]
pub mod controls;
#[cfg(feature = "iced")]
pub mod ellipsis;
#[cfg(feature = "iced")]
pub mod focus;
#[cfg(feature = "iced")]
pub mod folder;
#[cfg(feature = "layer-shell")]
pub mod glass;
#[cfg(feature = "iced")]
pub mod glass_motion;
#[cfg(feature = "iced")]
pub mod list_button;
#[cfg(feature = "iced")]
pub mod picture;
#[cfg(feature = "iced")]
pub mod pointer;
#[cfg(feature = "iced")]
pub mod primary;
#[cfg(feature = "probe")]
pub mod probe;
#[cfg(feature = "iced")]
pub mod raster;
#[cfg(feature = "iced")]
pub mod rows;
#[cfg(feature = "iced")]
pub mod scroll;
#[cfg(feature = "iced")]
pub mod surface;
#[cfg(feature = "layer-shell")]
pub mod text_clipboard;
#[cfg(feature = "iced")]
pub mod theme;
