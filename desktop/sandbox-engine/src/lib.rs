//! SherlockOS's sandboxes (ADR 0069, `docs/sandboxes.md`): microVMs made from any OCI image by
//! rootless Podman with the `krun` runtime, a container of `crun` when the machine has no KVM
//! (said). One engine for the Lab, the desktop and Sherlock, and its command,
//! `sherlockos-sandbox`.

pub mod archive;
pub mod build;
pub mod engine;
pub mod files;
pub mod logs;
pub mod models;
pub mod places;
pub mod podman;
pub mod probe;
pub mod spec;
pub mod text;

pub use engine::{Engine, Fallback, Isolation, Readiness, Sandbox, Snapshot, State, Step, Usage};
pub use podman::{Failure, Podman};
pub use probe::ProbeFailure;
pub use sandbox_guest::client::{Event, Input, Output, Session};
pub use sandbox_guest::wire::{Request, Status};
pub use spec::{Folder, Invalid, Network, Owner, PRESETS, Preset, PresetNetwork, Spec};

#[cfg(test)]
mod tests;
