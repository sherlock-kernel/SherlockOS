//! `sherlockos-sandbox-guest`: given read only to each sandbox at `/.sherlockos/guest` and made
//! its entrypoint (ADR 0069).
//!
//! ```text
//! sherlockos-sandbox-guest agent [-- <the image's command>…]
//! sherlockos-sandbox-guest proxy <domain>[,<domain>…]
//! ```

use std::net::{Ipv4Addr, TcpListener};
use std::process::ExitCode;

use sandbox_guest::{agent, proxy, wire};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("agent") => {
            let Some(key) = std::env::var_os(wire::KEY_VAR).filter(|k| !k.is_empty()) else {
                agent::log("no key given: nothing served");
                return ExitCode::from(2);
            };
            let listener = match TcpListener::bind((Ipv4Addr::UNSPECIFIED, wire::PORT)) {
                Ok(listener) => listener,
                Err(e) => {
                    agent::log(&format!("port {}: {e}", wire::PORT));
                    return ExitCode::from(1);
                }
            };
            if std::env::var_os(wire::FIXED_MOUNTS_VAR).is_some_and(|v| v == "1") {
                match agent::fix_mounts() {
                    Ok(()) => agent::log("mounts fixed: CAP_SYS_ADMIN dropped"),
                    Err(e) if agent::holds_sys_admin() => {
                        // Better no sandbox than a `.git` a command could unmount.
                        agent::log(&format!("mounts not fixed: {e}"));
                        return ExitCode::from(1);
                    }
                    Err(_) => agent::log("mounts fixed: CAP_SYS_ADMIN was not held"),
                }
            }
            let waits = agent::Waits::reaper();
            let service: Vec<String> = match args.iter().position(|a| a == "--") {
                Some(at) => args[at + 1..].to_vec(),
                None => Vec::new(),
            };
            if let Err(e) = agent::run_service(&service, &waits) {
                agent::log(&format!("the image's command: {e}"));
            }
            agent::log("ready");
            agent::serve(
                listener,
                std::os::unix::ffi::OsStrExt::as_bytes(key.as_os_str()).to_vec(),
                waits,
            );
            ExitCode::SUCCESS
        }
        Some("proxy") => {
            let allow = proxy::Allow::parse(&args[1..].join(","));
            let listener = match TcpListener::bind((Ipv4Addr::UNSPECIFIED, wire::PROXY_PORT)) {
                Ok(listener) => listener,
                Err(e) => {
                    agent::log(&format!("port {}: {e}", wire::PROXY_PORT));
                    return ExitCode::from(1);
                }
            };
            agent::log(&format!("proxy for {}", allow.domains().join(", ")));
            proxy::serve(listener, allow, &proxy::PORTS, agent::log);
            ExitCode::SUCCESS
        }
        _ => {
            agent::log("usage: sherlockos-sandbox-guest agent [-- command…] | proxy <domains>");
            ExitCode::from(2)
        }
    }
}
