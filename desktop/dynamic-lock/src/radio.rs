//! The phone's link and its signal, as an ordinary user (ADR 0074):
//!
//! - `Channel`: an L2CAP channel to the phone's SDP (PSM 1), which every phone serves without an
//!   application. Held, it keeps the link up. Its security level is « medium »: the kernel
//!   authenticates and encrypts the link with the bond's key, so a device that only takes the
//!   phone's address cannot hold it.
//! - `signal`: HCI « Read RSSI » on a raw HCI socket bound to the adapter. The kernel's
//!   `hci_sec_filter` lets an ordinary user send this command and read its answer, and the ioctl
//!   `HCIGETCONNINFO` gives the connection's handle. Nothing else is sent on that socket.
//!
//! The byte layouts are the kernel's (`<net/bluetooth/hci.h>`, `hci_sock.h`, `l2cap.h`,
//! `bluetooth.h`); the commands and events, the Bluetooth Core specification's (Vol 4, Part E).
//! Neither was run against a phone in this lot: the tests check the bytes.

use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::time::Duration;

use desktop_config::dynamic_lock::Address;

/// How long opening the channel may take: the page timeout (about 5 s) and the authentication.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// How long the answer to « Read RSSI » may take.
const SIGNAL_TIMEOUT: Duration = Duration::from_secs(1);

const BTPROTO_L2CAP: libc::c_int = 0;
const BTPROTO_HCI: libc::c_int = 1;
/// SDP's PSM.
const PSM_SDP: u16 = 1;
const SOL_BLUETOOTH: libc::c_int = 274;
const BT_SECURITY: libc::c_int = 4;
const BT_SECURITY_MEDIUM: u8 = 2;
const SOL_HCI: libc::c_int = 0;
const HCI_FILTER: libc::c_int = 2;
const HCI_CHANNEL_RAW: u16 = 0;
const HCI_COMMAND_PKT: u8 = 0x01;
const HCI_EVENT_PKT: u8 = 0x04;
const EVT_CMD_COMPLETE: u8 = 0x0E;
const EVT_CMD_STATUS: u8 = 0x0F;
/// « Read RSSI »: OGF 0x05 (status parameters), OCF 0x0005.
const READ_RSSI: u16 = 0x05 << 10 | 0x0005;
/// `ACL_LINK`: a classic connection.
const ACL_LINK: u8 = 0x01;
/// `HCIGETCONNINFO`, `_IOR('H', 213, int)`.
const HCIGETCONNINFO: libc::c_ulong = 0x8004_48D5;

/// The kernel's `bdaddr_t`: the address, least significant byte first.
fn bdaddr(address: Address) -> [u8; 6] {
    let mut bytes = address.0;
    bytes.reverse();
    bytes
}

/// `struct sockaddr_l2`.
#[repr(C)]
struct SockaddrL2 {
    family: libc::sa_family_t,
    /// Little endian.
    psm: u16,
    bdaddr: [u8; 6],
    cid: u16,
    /// `BDADDR_BREDR`.
    bdaddr_type: u8,
}

/// `struct sockaddr_hci`.
#[repr(C)]
struct SockaddrHci {
    family: libc::sa_family_t,
    dev: u16,
    channel: u16,
}

/// `struct hci_filter`.
#[repr(C)]
struct HciFilter {
    type_mask: u32,
    event_mask: [u32; 2],
    opcode: u16,
}

/// `struct hci_conn_info_req` followed by one `struct hci_conn_info`: the address and the kind
/// of link asked (8 bytes with the padding), then the handle the kernel writes, at byte 8.
#[repr(C)]
struct ConnInfoRequest {
    bdaddr: [u8; 6],
    kind: u8,
    padding: u8,
    handle: u16,
    rest: [u8; 14],
}

/// What ended the channel, for the service.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// The phone did not answer, or the link went: out of range, its Bluetooth off.
    Away,
    /// The authentication failed: the phone no longer knows this computer (`EACCES` for
    /// « Authentication Failure », `EBADE` for « PIN or Key Missing », by the kernel's
    /// `bt_to_errno`).
    Forgotten,
    /// The computer's Bluetooth is off or missing.
    NoAdapter,
}

impl Failure {
    pub fn of(error: &io::Error) -> Self {
        match error.raw_os_error() {
            Some(libc::EACCES | libc::EBADE) => Self::Forgotten,
            Some(libc::ENETDOWN | libc::ENODEV | libc::EAFNOSUPPORT) => Self::NoAdapter,
            _ => Self::Away,
        }
    }
}

/// Waits until `fd` is ready for `events`, `timeout` at most: what it got, 0 past it.
fn wait(fd: &OwnedFd, events: libc::c_short, timeout: Duration) -> io::Result<libc::c_short> {
    let mut poll = libc::pollfd {
        fd: fd.as_raw_fd(),
        events,
        revents: 0,
    };
    let millis = libc::c_int::try_from(timeout.as_millis()).unwrap_or(libc::c_int::MAX);
    loop {
        // SAFETY: `poll` is one valid `pollfd`, and its count is 1.
        let ready = unsafe { libc::poll(&mut poll, 1, millis) };
        if ready >= 0 {
            return Ok(if ready > 0 { poll.revents } else { 0 });
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
}

/// A Bluetooth socket of `kind` and `protocol`, non-blocking.
fn socket(kind: libc::c_int, protocol: libc::c_int) -> io::Result<OwnedFd> {
    // SAFETY: plain system call; the descriptor it returns is checked, then owned.
    let raw = unsafe {
        libc::socket(
            libc::AF_BLUETOOTH,
            kind | libc::SOCK_NONBLOCK | libc::SOCK_CLOEXEC,
            protocol,
        )
    };
    if raw < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `raw` is a descriptor just opened, owned by nobody else.
    Ok(unsafe { OwnedFd::from_raw_fd(raw) })
}

/// Sets the socket option `name` of `level` to `value`.
fn set<T>(fd: &OwnedFd, level: libc::c_int, name: libc::c_int, value: &T) -> io::Result<()> {
    // SAFETY: `value` is valid for its size, which is given.
    let done = unsafe {
        libc::setsockopt(
            fd.as_raw_fd(),
            level,
            name,
            (value as *const T).cast(),
            std::mem::size_of::<T>() as libc::socklen_t,
        )
    };
    match done {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

/// The error a socket holds (`SO_ERROR`).
fn pending_error(fd: &OwnedFd) -> io::Result<()> {
    let mut error: libc::c_int = 0;
    let mut size = std::mem::size_of::<libc::c_int>() as libc::socklen_t;
    // SAFETY: `error` and `size` are valid for `SO_ERROR`'s int.
    let read = unsafe {
        libc::getsockopt(
            fd.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_ERROR,
            (&raw mut error).cast(),
            &mut size,
        )
    };
    match (read, error) {
        (r, _) if r < 0 => Err(io::Error::last_os_error()),
        (_, 0) => Ok(()),
        (_, e) => Err(io::Error::from_raw_os_error(e)),
    }
}

/// The channel to the phone's SDP, held while it lives; closed when dropped.
#[derive(Debug)]
pub struct Channel {
    fd: OwnedFd,
}

impl Channel {
    /// Opens it, within `CONNECT_TIMEOUT`.
    pub fn open(phone: Address) -> io::Result<Self> {
        let fd = socket(libc::SOCK_SEQPACKET, BTPROTO_L2CAP)?;
        set(&fd, SOL_BLUETOOTH, BT_SECURITY, &[BT_SECURITY_MEDIUM, 0u8])?;
        let address = SockaddrL2 {
            family: libc::AF_BLUETOOTH as libc::sa_family_t,
            psm: PSM_SDP.to_le(),
            bdaddr: bdaddr(phone),
            cid: 0,
            bdaddr_type: 0,
        };
        // SAFETY: `address` is a `sockaddr_l2` as the kernel defines it, and its size is given.
        let done = unsafe {
            libc::connect(
                fd.as_raw_fd(),
                (&raw const address).cast(),
                std::mem::size_of::<SockaddrL2>() as libc::socklen_t,
            )
        };
        if done < 0 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(libc::EINPROGRESS) {
                return Err(error);
            }
            if wait(&fd, libc::POLLOUT, CONNECT_TIMEOUT)? == 0 {
                return Err(io::Error::from_raw_os_error(libc::ETIMEDOUT));
            }
            pending_error(&fd)?;
        }
        Ok(Self { fd })
    }

    /// Waits `timeout` at most for the channel to end: `Ok(true)` while it holds, `Ok(false)`
    /// once the phone closed it (the link may still be up), the error once the link failed.
    /// SDP's server never speaks first; what it might send is read and dropped.
    pub fn hold(&self, timeout: Duration) -> io::Result<bool> {
        let events = wait(&self.fd, libc::POLLIN, timeout)?;
        if events == 0 {
            return Ok(true);
        }
        pending_error(&self.fd)?;
        if events & (libc::POLLHUP | libc::POLLERR) != 0 {
            return Ok(false);
        }
        let mut buffer = [0u8; 64];
        // SAFETY: `buffer` is valid for its length.
        let read = unsafe {
            libc::recv(
                self.fd.as_raw_fd(),
                buffer.as_mut_ptr().cast(),
                buffer.len(),
                libc::MSG_DONTWAIT,
            )
        };
        // Zero: the phone closed the channel, the link may still be up.
        Ok(
            read > 0
                || (read < 0 && io::Error::last_os_error().kind() == io::ErrorKind::WouldBlock),
        )
    }
}

/// The « Read RSSI » command for the connection `handle`, as written on a raw HCI socket.
pub fn read_rssi_command(handle: u16) -> [u8; 6] {
    let [op_lo, op_hi] = READ_RSSI.to_le_bytes();
    let [lo, hi] = handle.to_le_bytes();
    [HCI_COMMAND_PKT, op_lo, op_hi, 2, lo, hi]
}

/// What a packet read on the raw HCI socket says of the « Read RSSI » sent for `handle`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reply {
    /// The signal, in dB from the golden receive power range.
    Signal(i8),
    /// The controller refused the command, or reported a failure.
    Failed,
    /// Not the answer to this command.
    Other,
}

/// Reads `packet`, an HCI event, bounded: anything shorter than its fields, or for another
/// command or connection, is `Other`.
pub fn reply(packet: &[u8], handle: u16) -> Reply {
    let opcode = READ_RSSI.to_le_bytes();
    match packet {
        [
            HCI_EVENT_PKT,
            EVT_CMD_COMPLETE,
            _len,
            _ncmd,
            lo,
            hi,
            status,
            rest @ ..,
        ] if [*lo, *hi] == opcode => {
            match (status, rest) {
                (0, [h_lo, h_hi, rssi, ..]) if u16::from_le_bytes([*h_lo, *h_hi]) == handle => {
                    Reply::Signal(rssi.cast_signed())
                }
                // Refused for this connection, or too short to say which: a failure.
                (1.., [h_lo, h_hi, ..]) if u16::from_le_bytes([*h_lo, *h_hi]) == handle => {
                    Reply::Failed
                }
                (1.., [] | [_]) => Reply::Failed,
                _ => Reply::Other,
            }
        }
        [
            HCI_EVENT_PKT,
            EVT_CMD_STATUS,
            _len,
            status,
            _ncmd,
            lo,
            hi,
            ..,
        ] if [*lo, *hi] == opcode && *status != 0 => Reply::Failed,
        _ => Reply::Other,
    }
}

/// The adapter's index from its BlueZ path (`/org/bluez/hci0` is 0).
pub fn adapter_index(path: &str) -> Option<u16> {
    path.rsplit_once("/hci")?.1.parse().ok()
}

/// Reads the signal of the classic link to `phone` on the adapter `index`, once. `Ok(None)`
/// without a link or without an answer within a second.
pub fn signal(index: u16, phone: Address) -> io::Result<Option<i8>> {
    let fd = socket(libc::SOCK_RAW, BTPROTO_HCI)?;
    let address = SockaddrHci {
        family: libc::AF_BLUETOOTH as libc::sa_family_t,
        dev: index,
        channel: HCI_CHANNEL_RAW,
    };
    // SAFETY: `address` is a `sockaddr_hci` as the kernel defines it, and its size is given.
    let bound = unsafe {
        libc::bind(
            fd.as_raw_fd(),
            (&raw const address).cast(),
            std::mem::size_of::<SockaddrHci>() as libc::socklen_t,
        )
    };
    if bound < 0 {
        return Err(io::Error::last_os_error());
    }
    let mut request = ConnInfoRequest {
        bdaddr: bdaddr(phone),
        kind: ACL_LINK,
        padding: 0,
        handle: 0,
        rest: [0; 14],
    };
    // SAFETY: `request` is a `hci_conn_info_req` with room for the one `hci_conn_info` the
    // kernel writes after it.
    let found = unsafe { libc::ioctl(fd.as_raw_fd(), HCIGETCONNINFO, &raw mut request) };
    if found < 0 {
        // No classic link to the phone.
        return Ok(None);
    }
    let handle = request.handle;
    // Only the answers to this command; the kernel narrows it to what it lets a user read.
    let filter = HciFilter {
        type_mask: 1 << HCI_EVENT_PKT,
        event_mask: [1 << EVT_CMD_COMPLETE | 1 << EVT_CMD_STATUS, 0],
        opcode: READ_RSSI,
    };
    set(&fd, SOL_HCI, HCI_FILTER, &filter)?;
    let command = read_rssi_command(handle);
    // SAFETY: `command` is valid for its length.
    let sent = unsafe { libc::write(fd.as_raw_fd(), command.as_ptr().cast(), command.len()) };
    if sent < 0 {
        return Err(io::Error::last_os_error());
    }
    let mut buffer = [0u8; 260];
    for _ in 0..4 {
        if wait(&fd, libc::POLLIN, SIGNAL_TIMEOUT)? == 0 {
            return Ok(None);
        }
        // SAFETY: `buffer` is valid for its length.
        let read = unsafe { libc::read(fd.as_raw_fd(), buffer.as_mut_ptr().cast(), buffer.len()) };
        let Ok(read) = usize::try_from(read) else {
            return Err(io::Error::last_os_error());
        };
        match reply(&buffer[..read.min(buffer.len())], handle) {
            Reply::Signal(signal) => return Ok(Some(signal)),
            Reply::Failed => return Ok(None),
            Reply::Other => {}
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_layouts_are_the_kernels() {
        assert_eq!(std::mem::size_of::<SockaddrL2>(), 14);
        assert_eq!(std::mem::size_of::<SockaddrHci>(), 6);
        assert_eq!(std::mem::size_of::<HciFilter>(), 16);
        assert_eq!(std::mem::size_of::<ConnInfoRequest>(), 24);
        assert_eq!(std::mem::offset_of!(ConnInfoRequest, handle), 8);
        assert_eq!(
            bdaddr(Address([0x00, 0x11, 0x22, 0xAA, 0xBB, 0xCC])),
            [0xCC, 0xBB, 0xAA, 0x22, 0x11, 0x00]
        );
    }

    #[test]
    fn read_rssi_is_written_as_the_specification_says() {
        assert_eq!(
            read_rssi_command(0x002A),
            [0x01, 0x05, 0x14, 0x02, 0x2A, 0x00]
        );
    }

    #[test]
    fn the_answer_is_read_with_bounds() {
        let answer = [0x04, 0x0E, 0x07, 0x01, 0x05, 0x14, 0x00, 0x2A, 0x00, 0xF6];
        assert_eq!(reply(&answer, 0x2A), Reply::Signal(-10));
        let zero = [0x04, 0x0E, 0x07, 0x01, 0x05, 0x14, 0x00, 0x2A, 0x00, 0x00];
        assert_eq!(reply(&zero, 0x2A), Reply::Signal(0));
        // Another connection, another command, a refusal, a status, cut short.
        assert_eq!(reply(&answer, 0x2B), Reply::Other);
        let other = [0x04, 0x0E, 0x07, 0x01, 0x09, 0x10, 0x00, 0x2A, 0x00, 0xF6];
        assert_eq!(reply(&other, 0x2A), Reply::Other);
        let refused = [0x04, 0x0E, 0x07, 0x01, 0x05, 0x14, 0x02, 0x2A, 0x00, 0x00];
        assert_eq!(reply(&refused, 0x2A), Reply::Failed);
        let status = [0x04, 0x0F, 0x04, 0x0C, 0x01, 0x05, 0x14];
        assert_eq!(reply(&status, 0x2A), Reply::Failed);
        for cut in 0..answer.len() - 1 {
            assert_ne!(reply(&answer[..cut], 0x2A), Reply::Signal(-10), "{cut}");
        }
        assert_eq!(reply(&[], 0x2A), Reply::Other);
    }

    #[test]
    fn the_failures_are_sorted_by_the_kernels_errors() {
        let of = |errno| Failure::of(&io::Error::from_raw_os_error(errno));
        assert_eq!(of(libc::EACCES), Failure::Forgotten);
        assert_eq!(of(libc::EBADE), Failure::Forgotten);
        assert_eq!(of(libc::EHOSTDOWN), Failure::Away);
        assert_eq!(of(libc::ETIMEDOUT), Failure::Away);
        assert_eq!(of(libc::ECONNRESET), Failure::Away);
        assert_eq!(of(libc::ENETDOWN), Failure::NoAdapter);
    }

    #[test]
    fn the_adapters_index_comes_from_its_path() {
        assert_eq!(adapter_index("/org/bluez/hci0"), Some(0));
        assert_eq!(adapter_index("/org/bluez/hci12"), Some(12));
        assert_eq!(adapter_index("/org/bluez"), None);
        assert_eq!(adapter_index("/org/bluez/hcix"), None);
    }
}
