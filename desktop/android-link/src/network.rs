//! Which networks the service shows itself on (ADR 0079), and where its hellos go.
//!
//! The image has no firewall and so no zone: the service decides. A network is **private** when
//! NetworkManager has a wired connection up, or a Wi-Fi protected by a password (WPA, WPA2,
//! WPA3, enterprise). On a private network the service announces itself, answers hellos and
//! accepts phones not paired yet. Otherwise (an open Wi-Fi, an Enhanced Open one, no network,
//! NetworkManager not answering) it stays silent and accepts paired phones only, which prove
//! themselves by their certificate.
//!
//! The hellos go to the limited broadcast address and to each interface's own broadcast
//! address (`getifaddrs`), the loopback left out.

use std::collections::BTreeSet;
use std::ffi::CStr;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};

use system_services::network::Security;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::OwnedObjectPath;

const NM: &str = "org.freedesktop.NetworkManager";
const NM_PATH: &str = "/org/freedesktop/NetworkManager";
const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
const WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const ACCESS_POINT: &str = "org.freedesktop.NetworkManager.AccessPoint";

/// What a connection up is, for the decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Up {
    Wired,
    Wifi(Security),
    /// A VPN, a bridge, a mobile connection: says nothing of the local network.
    Other,
}

/// Whether the connections up make the local network private.
pub fn private(up: &[Up]) -> bool {
    up.iter().any(|up| match up {
        Up::Wired => true,
        Up::Wifi(security) => *security != Security::Open,
        Up::Other => false,
    })
}

/// The connections NetworkManager has up, on the system bus.
pub fn connections_up(bus: &Connection) -> zbus::Result<Vec<Up>> {
    let manager = Proxy::new(bus, NM, NM_PATH, NM)?;
    let active: Vec<OwnedObjectPath> = manager.get_property("ActiveConnections")?;
    let mut up = Vec::new();
    for path in active.into_iter().take(16) {
        let connection = Proxy::new(bus, NM, path.as_str(), ACTIVE)?;
        let kind: String = connection.get_property("Type")?;
        up.push(match kind.as_str() {
            "802-3-ethernet" => Up::Wired,
            "802-11-wireless" => {
                let devices: Vec<OwnedObjectPath> = connection.get_property("Devices")?;
                match devices.first() {
                    Some(device) => Up::Wifi(wifi_security(bus, device)?),
                    None => Up::Other,
                }
            }
            _ => Up::Other,
        });
    }
    Ok(up)
}

fn wifi_security(bus: &Connection, device: &OwnedObjectPath) -> zbus::Result<Security> {
    let device = Proxy::new(bus, NM, device.as_str(), WIRELESS)?;
    let point: OwnedObjectPath = device.get_property("ActiveAccessPoint")?;
    if point.as_str() == "/" {
        return Ok(Security::Open);
    }
    let point = Proxy::new(bus, NM, point.as_str(), ACCESS_POINT)?;
    let flags: u32 = point.get_property("Flags")?;
    let wpa: u32 = point.get_property("WpaFlags")?;
    let rsn: u32 = point.get_property("RsnFlags")?;
    Ok(system_services::network::security(flags, wpa, rsn))
}

/// Whether the local network is private now; `false` when NetworkManager does not answer.
pub fn private_now(bus: Option<&Connection>) -> bool {
    match bus.map(connections_up) {
        Some(Ok(up)) => private(&up),
        Some(Err(error)) => {
            tracing::debug!(%error, "NetworkManager does not say the network");
            false
        }
        None => false,
    }
}

/// Where the hellos go: the limited broadcast and every interface's broadcast address, on `port`.
pub fn broadcast_targets(port: u16) -> Vec<SocketAddr> {
    let mut addresses = BTreeSet::from([Ipv4Addr::BROADCAST]);
    addresses.extend(interface_broadcasts());
    addresses
        .into_iter()
        .map(|ip| SocketAddr::V4(SocketAddrV4::new(ip, port)))
        .collect()
}

/// The IPv4 broadcast addresses of the interfaces up, the loopback left out.
fn interface_broadcasts() -> Vec<Ipv4Addr> {
    let mut found = Vec::new();
    let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: getifaddrs fills `list` with a list freed below by freeifaddrs.
    if unsafe { libc::getifaddrs(&mut list) } != 0 {
        return found;
    }
    let mut next = list;
    while !next.is_null() {
        // SAFETY: `next` is an element of the list getifaddrs gave, not freed yet.
        let entry = unsafe { &*next };
        next = entry.ifa_next;
        let flags = entry.ifa_flags;
        let wanted = flags & libc::IFF_UP as u32 != 0
            && flags & libc::IFF_BROADCAST as u32 != 0
            && flags & libc::IFF_LOOPBACK as u32 == 0;
        if !wanted || entry.ifa_addr.is_null() || entry.ifa_ifu.is_null() {
            continue;
        }
        // SAFETY: both point to socket addresses of the entry; the family is read first.
        let family = unsafe { (*entry.ifa_addr).sa_family };
        if i32::from(family) != libc::AF_INET {
            continue;
        }
        // SAFETY: an AF_INET entry's broadcast address is a sockaddr_in.
        let broadcast = unsafe { &*entry.ifa_ifu.cast::<libc::sockaddr_in>() };
        let ip = Ipv4Addr::from(u32::from_be(broadcast.sin_addr.s_addr));
        if !ip.is_unspecified() {
            found.push(ip);
        }
    }
    // SAFETY: `list` came from getifaddrs and is freed once.
    unsafe { libc::freeifaddrs(list) };
    found
}

/// The computer's name, as the phones show it.
pub fn computer_name() -> String {
    let mut buffer = [0u8; 256];
    // SAFETY: the buffer is valid for its length; gethostname writes at most that.
    let done = unsafe { libc::gethostname(buffer.as_mut_ptr().cast(), buffer.len()) };
    let name = CStr::from_bytes_until_nul(&buffer)
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let name = kdeconnect::identity::clean_name(&name);
    match done == 0 && !name.is_empty() {
        true => name,
        false => "SherlockOS".to_owned(),
    }
}

/// A laptop when the computer has a battery.
pub fn device_type() -> kdeconnect::DeviceType {
    let laptop = std::fs::read_dir("/sys/class/power_supply")
        .map(|entries| {
            entries
                .flatten()
                .any(|entry| entry.file_name().to_string_lossy().starts_with("BAT"))
        })
        .unwrap_or(false);
    match laptop {
        true => kdeconnect::DeviceType::Laptop,
        false => kdeconnect::DeviceType::Desktop,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_network_is_private_when_wired_or_with_a_password() {
        assert!(private(&[Up::Wired]));
        assert!(private(&[Up::Wifi(Security::Psk)]));
        assert!(private(&[Up::Wifi(Security::Sae)]));
        assert!(private(&[Up::Wifi(Security::Other)]));
        assert!(!private(&[Up::Wifi(Security::Open)]));
        assert!(!private(&[Up::Other, Up::Wifi(Security::Open)]));
        assert!(!private(&[]));
        assert!(private(&[Up::Wifi(Security::Open), Up::Wired]));
    }

    #[test]
    fn hellos_go_to_the_broadcast_addresses() {
        let targets = broadcast_targets(1716);
        assert!(targets.contains(&"255.255.255.255:1716".parse().unwrap()));
        assert!(targets.iter().all(|t| !t.ip().is_loopback()));
        assert!(!computer_name().is_empty());
    }
}
