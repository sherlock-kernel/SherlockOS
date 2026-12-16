//! The channel to a pair of earbuds: a socket of sequential packets, one frame per packet. For
//! AirPods it is L2CAP on PSM `0x1001` (`l2cap`), opened as the user, without any privilege; the
//! tests give a pair of Unix sockets of the same kind instead (`Link::pair`).
//!
//! Every read is bounded: a packet above `aap::MAX_FRAME` is reported as `Received::Oversized`
//! with its real length (`MSG_TRUNC`), its bytes dropped.

use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::time::Duration;

use crate::aap::MAX_FRAME;

/// How long opening the channel may take.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// What a read gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Received {
    Frame(Vec<u8>),
    /// Nothing within the time given.
    Nothing,
    /// The other side closed the channel.
    Closed,
    /// A packet longer than `MAX_FRAME`: its length, its bytes dropped.
    Oversized(usize),
}

/// Whether `error`, from a send or a read, says the other side closed the channel: earbuds that
/// leave or are put away may do it between two frames the computer sends.
pub fn closed(error: &io::Error) -> bool {
    matches!(
        error.raw_os_error(),
        Some(libc::ECONNRESET | libc::ENOTCONN | libc::EPIPE)
    )
}

/// One channel, owned: closed when dropped.
#[derive(Debug)]
pub struct Link {
    fd: OwnedFd,
}

/// `struct sockaddr_l2` of the kernel's `<bluetooth/l2cap.h>`.
#[repr(C)]
struct SockaddrL2 {
    family: libc::sa_family_t,
    /// Little endian.
    psm: u16,
    /// The address, least significant byte first.
    bdaddr: [u8; 6],
    cid: u16,
    /// `BDADDR_BREDR`: a classic device.
    bdaddr_type: u8,
}

const BTPROTO_L2CAP: libc::c_int = 0;

/// The six bytes of an address written `AA:BB:CC:DD:EE:FF`, least significant first, as the
/// kernel takes them.
pub fn bdaddr(address: &str) -> Option<[u8; 6]> {
    let mut bytes = [0u8; 6];
    let mut parts = address.split(':');
    for byte in bytes.iter_mut().rev() {
        let part = parts.next()?;
        if part.len() != 2 {
            return None;
        }
        *byte = u8::from_str_radix(part, 16).ok()?;
    }
    parts.next().is_none().then_some(bytes)
}

/// Waits until `fd` is ready for `events`, `timeout` at most. `Ok(false)` past it.
fn wait(fd: &OwnedFd, events: libc::c_short, timeout: Duration) -> io::Result<bool> {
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
            return Ok(ready > 0);
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
}

/// Opens an L2CAP channel to `address` on `psm`, within `CONNECT_TIMEOUT`.
pub fn l2cap(address: &str, psm: u16) -> io::Result<Link> {
    let bdaddr = bdaddr(address)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "not a Bluetooth address"))?;
    // SAFETY: plain system call; the descriptor it returns is checked, then owned.
    let raw = unsafe {
        libc::socket(
            libc::AF_BLUETOOTH,
            libc::SOCK_SEQPACKET | libc::SOCK_NONBLOCK | libc::SOCK_CLOEXEC,
            BTPROTO_L2CAP,
        )
    };
    if raw < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `raw` is a descriptor just opened, owned by nobody else.
    let fd = unsafe { OwnedFd::from_raw_fd(raw) };
    let address = SockaddrL2 {
        family: libc::AF_BLUETOOTH as libc::sa_family_t,
        psm: psm.to_le(),
        bdaddr,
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
        if !wait(&fd, libc::POLLOUT, CONNECT_TIMEOUT)? {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "no answer"));
        }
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
        if read < 0 {
            return Err(io::Error::last_os_error());
        }
        if error != 0 {
            return Err(io::Error::from_raw_os_error(error));
        }
    }
    Ok(Link { fd })
}

impl Link {
    /// Two ends of a channel of the same kind, for the tests: what one sends, the other receives
    /// as one packet.
    pub fn pair() -> io::Result<(Link, Link)> {
        let mut fds = [0; 2];
        // SAFETY: `fds` holds the two descriptors the call writes.
        let done = unsafe {
            libc::socketpair(
                libc::AF_UNIX,
                libc::SOCK_SEQPACKET | libc::SOCK_NONBLOCK | libc::SOCK_CLOEXEC,
                0,
                fds.as_mut_ptr(),
            )
        };
        if done < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: both descriptors were just opened, owned by nobody else.
        let (a, b) = unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
        Ok((Link { fd: a }, Link { fd: b }))
    }

    /// Sends one frame, as one packet.
    pub fn send(&self, frame: &[u8]) -> io::Result<()> {
        if !wait(&self.fd, libc::POLLOUT, CONNECT_TIMEOUT)? {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "the channel is full",
            ));
        }
        // SAFETY: `frame` is valid for its length.
        let sent = unsafe {
            libc::send(
                self.fd.as_raw_fd(),
                frame.as_ptr().cast(),
                frame.len(),
                libc::MSG_NOSIGNAL,
            )
        };
        match usize::try_from(sent) {
            Ok(n) if n == frame.len() => Ok(()),
            Ok(_) => Err(io::Error::new(io::ErrorKind::WriteZero, "frame cut")),
            Err(_) => Err(io::Error::last_os_error()),
        }
    }

    /// Receives one frame, waiting `timeout` at most.
    pub fn receive(&self, timeout: Duration) -> io::Result<Received> {
        if !wait(&self.fd, libc::POLLIN, timeout)? {
            return Ok(Received::Nothing);
        }
        let mut buffer = vec![0u8; MAX_FRAME + 1];
        // SAFETY: `buffer` is valid for its length; `MSG_TRUNC` makes the call return the real
        // length of a longer packet, never write past the buffer.
        let read = unsafe {
            libc::recv(
                self.fd.as_raw_fd(),
                buffer.as_mut_ptr().cast(),
                buffer.len(),
                libc::MSG_TRUNC,
            )
        };
        let Ok(read) = usize::try_from(read) else {
            let error = io::Error::last_os_error();
            return match error.raw_os_error() {
                Some(libc::EAGAIN | libc::EINTR) => Ok(Received::Nothing),
                _ if closed(&error) => Ok(Received::Closed),
                _ => Err(error),
            };
        };
        if read == 0 {
            return Ok(Received::Closed);
        }
        if read > MAX_FRAME {
            return Ok(Received::Oversized(read));
        }
        buffer.truncate(read);
        Ok(Received::Frame(buffer))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_reversed_for_the_kernel() {
        assert_eq!(
            bdaddr("A0:B1:C2:D3:E4:F5"),
            Some([0xF5, 0xE4, 0xD3, 0xC2, 0xB1, 0xA0])
        );
        assert_eq!(bdaddr("A0:B1:C2:D3:E4"), None);
        assert_eq!(bdaddr("A0:B1:C2:D3:E4:F5:00"), None);
        assert_eq!(bdaddr("A0:B1:C2:D3:E4:G5"), None);
        assert_eq!(bdaddr("A0:B1:C2:D3:E4:F"), None);
        assert_eq!(std::mem::size_of::<SockaddrL2>(), 14);
    }

    #[test]
    fn a_frame_goes_through_whole_and_a_long_one_is_dropped() {
        let (computer, earbuds) = Link::pair().unwrap();
        computer.send(&[1, 2, 3]).unwrap();
        assert_eq!(
            earbuds.receive(Duration::from_secs(1)).unwrap(),
            Received::Frame(vec![1, 2, 3])
        );
        assert_eq!(
            earbuds.receive(Duration::from_millis(10)).unwrap(),
            Received::Nothing
        );
        computer.send(&vec![7u8; MAX_FRAME + 500]).unwrap();
        assert_eq!(
            earbuds.receive(Duration::from_secs(1)).unwrap(),
            Received::Oversized(MAX_FRAME + 500)
        );
        drop(computer);
        assert_eq!(
            earbuds.receive(Duration::from_secs(1)).unwrap(),
            Received::Closed
        );
    }
}
