//! The portal backend of the SherlockOS session (lot D-28d, ADR 0028): screen sharing for the
//! applications that ask `xdg-desktop-portal` (Discord, Chrome, Firefox), and their open and
//! save dialogs through Evidence's picker (lot D-75), and what an application is allowed (the
//! microphone, the camera, the position) in the access sheet (lot UX-07a), where who the user is
//! (lot UX-07b) and « Ouvrir avec » (lot UX-07c) are asked too; and the remote desktop of
//! AnyDesk or RustDesk, the screen seen and the pointer and the keyboard driven (lot RD-01).
//! See `docs/portal.md`.

pub mod access;
pub mod account;
pub mod asker;
pub mod capture;
pub mod chooser;
pub mod files;
pub mod opener;
pub mod owner;
pub mod persist;
pub mod picker;
pub mod pipewire;
pub mod pod;
pub mod remote;
pub mod screencast;

/// The name of the backend on the session bus, given in `sherlockos.portal`.
pub const BUS_NAME: &str = "org.freedesktop.impl.portal.desktop.sherlockos";
/// Where the frontend looks for the backend's interfaces.
pub const OBJECT_PATH: &str = "/org/freedesktop/portal/desktop";
