//! SherlockOS's sandboxes from inside (ADR 0069): the guest program that runs in each
//! sandbox's microVM, the frames it speaks with the host, the host's side of them, and the
//! allow-list proxy. See `docs/sandboxes.md`.

pub mod agent;
pub mod client;
pub mod dns;
pub mod proxy;
pub mod wire;

#[cfg(test)]
mod tests;
