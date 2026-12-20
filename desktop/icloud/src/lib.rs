//! A client of iCloud.com's web services (ADR 0077, `docs/icloud.md`): the sign-in with SRP and
//! the second factor, the session the service keeps in the keyring, and the errors the user must
//! hear about. iCloud Drive's calls (`drive`, lot IC-03) and iCloud Photos' (`photos`, lot IC-08):
//! the library by pages, the albums, the originals, the Live Photos' videos and the renderings.
//! Calendars over CalDAV (`dav`, `caldav`, `ical`, `rrule`, lot IC-11) and contacts over CardDAV
//! (`carddav`, `vcard`, lot IC-12), with an app-specific password. Advanced Data Protection's
//! approval on a trusted device (`pcs`, lot IC-10).
//!
//! No interface and no thread of its own: every call blocks, and the service runs it off its
//! bus's thread. Everything Apple sends is untrusted (`docs/icloud-threat-model.md`).

mod auth;
pub mod caldav;
pub mod carddav;
pub mod clean;
pub mod dav;
pub mod drive;
mod error;
#[cfg(any(test, feature = "fake"))]
pub mod fake;
#[cfg(any(test, feature = "fake"))]
pub mod fake_dav;
#[cfg(any(test, feature = "fake"))]
pub mod fake_drive;
#[cfg(any(test, feature = "fake"))]
pub mod fake_photos;
mod http;
pub mod ical;
mod pcs;
pub mod photos;
pub mod rrule;
mod session;
pub mod srp;
pub mod vcard;
mod web;

pub use auth::{Account, Challenge, Client, MAX_APPLE_ID, MAX_PASSWORD, Phone, Step};
pub use caldav::Calendar;
pub use carddav::AddressBook;
pub use dav::{Dav, MAX_APP_PASSWORD, app_password};
pub use drive::{Item, Kind, Listing};
pub use error::{Error, Unexpected};
pub use http::{Endpoints, Jar, Scope};
pub use pcs::{APPS as PCS_APPS, Approval};
pub use photos::{Album, AlbumKind, Page, Photo, PhotoKind, Resource};
pub use session::{MAX_DOCUMENT, SessionData};
pub use vcard::Contact;
