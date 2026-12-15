//! What the line of a tool means (lot UX-08), for the programs that say a failure in their
//! own words instead of showing that line.
//!
//! A tool's line is written for who made the tool, in English whatever the session speaks:
//! « Failed to mount Windows share: No route to host », « Bind for 0.0.0.0:8080 failed: port
//! is already allocated ». Each function here reads such a line and names what happened, when
//! it is one of the things a program has a sentence for; the program keeps the line for
//! « Détails » (`component::failure`) or for its journal, and says a plain sentence of its own
//! when the line is none of them.
//!
//! The lines are matched by their stable words, lowercased: the tools are run with
//! `LC_ALL=C`, and their messages differ in detail from one version to the next.

/// Writes the line of a failure to the journal, for a program that says the failure in its
/// own words and has no room to show the line under « Détails » (Evidence's status bar).
pub fn keep(line: &str) {
    tracing::warn!(line, "the line of a failure said in our words");
}

fn says(line: &str, words: &[&str]) -> bool {
    let line = line.to_lowercase();
    words.iter().any(|word| line.contains(word))
}

/// Why a server was not reached, as `gio mount` (gvfs) says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Network {
    /// Nothing answers at that address.
    Unreachable,
    /// The machine answers, and refuses the connection: no such service on it.
    Refused,
    /// No machine of that name.
    UnknownHost,
    /// It did not answer in time.
    TimedOut,
    /// The server refuses this folder to this account.
    Denied,
    /// No such share or folder on the server.
    NoShare,
    /// No gvfs backend for this kind of server on the machine.
    Unsupported,
}

pub fn network(line: &str) -> Option<Network> {
    let says = |words: &[&str]| says(line, words);
    if says(&[
        "name or service not known",
        "temporary failure in name resolution",
        "could not resolve",
        "error resolving",
        "no address associated",
        "unknown host",
    ]) {
        Some(Network::UnknownHost)
    } else if says(&[
        "no route to host",
        "host is down",
        "network is unreachable",
        "host unreachable",
    ]) {
        Some(Network::Unreachable)
    } else if says(&["connection refused"]) {
        Some(Network::Refused)
    } else if says(&["timed out", "timeout"]) {
        Some(Network::TimedOut)
    } else if says(&["permission denied", "access denied", "not permitted"]) {
        Some(Network::Denied)
    } else if says(&[
        "no such file or directory",
        "bad network name",
        "not found",
        "does not exist",
    ]) {
        Some(Network::NoShare)
    } else if says(&[
        "not mountable",
        "not supported",
        "doesn't implement mount",
        "unable to find supported",
    ]) {
        Some(Network::Unsupported)
    } else {
        None
    }
}

/// Why an archive was not read or not written, as `bsdtar` (libarchive) says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Archive {
    /// Not an archive, or not one libarchive knows.
    Format,
    /// Cut short or damaged.
    Damaged,
    /// A method libarchive cannot read: a compression, an encryption.
    Unsupported,
    /// No room left where it is extracted.
    Full,
    /// The folder refuses to be written to.
    Denied,
}

pub fn archive(line: &str) -> Option<Archive> {
    let says = |words: &[&str]| says(line, words);
    if says(&["no space left on device", "disk quota exceeded"]) {
        Some(Archive::Full)
    } else if says(&["permission denied", "read-only file system"]) {
        Some(Archive::Denied)
    } else if says(&[
        "unrecognized archive format",
        "not a valid",
        "unknown format",
    ]) {
        Some(Archive::Format)
    } else if says(&["unsupported", "not supported"]) {
        Some(Archive::Unsupported)
    } else if says(&[
        "truncated",
        "damaged",
        "corrupt",
        "crc",
        "checksum",
        "unexpected end",
        "premature end",
        "invalid central directory",
    ]) {
        Some(Archive::Damaged)
    } else {
        None
    }
}

/// Why the system refused an operation on a file, from the text of an `std::io::Error`
/// (« Input/output error (os error 5) »): the number, which does not depend on the words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum System {
    /// The disk answered a read or a write with an error.
    Disk,
    /// Something else uses the file or the disk.
    Busy,
    /// The name is longer than the disk allows.
    NameTooLong,
    /// The folder is not empty.
    NotEmpty,
    /// The disk or the server behind the folder is no longer there.
    Gone,
    /// The disk cannot do this: a link on FAT, a file with a colon in its name.
    Unsupported,
    /// The file is larger than the disk's format allows.
    TooBig,
}

pub fn system(text: &str) -> Option<System> {
    let number = text
        .rsplit_once("(os error ")?
        .1
        .trim_end_matches(')')
        .parse::<i32>()
        .ok()?;
    // The numbers of `errno(3)` on Linux.
    Some(match number {
        5 => System::Disk,
        16 | 26 => System::Busy,
        36 => System::NameTooLong,
        39 => System::NotEmpty,
        6 | 19 | 100 | 101 | 103 | 104 | 107 | 110 | 112 | 113 | 116 | 123 => System::Gone,
        22 | 38 | 95 => System::Unsupported,
        27 => System::TooBig,
        _ => return None,
    })
}

/// Why Docker refused an action on a container, as its daemon says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Docker {
    /// A port the container publishes is taken.
    PortTaken,
    /// Another container has that name.
    NameTaken,
    /// The container's image is not on the machine nor on its registry.
    NoImage,
    /// No room left for Docker.
    Full,
    /// The container runs: it is stopped first.
    Running,
    /// The account may not talk to Docker.
    Denied,
    /// The registry or the network was not reached.
    Network,
}

pub fn docker(line: &str) -> Option<Docker> {
    let says = |words: &[&str]| says(line, words);
    if says(&["port is already allocated", "address already in use"]) {
        Some(Docker::PortTaken)
    } else if says(&["is already in use by container"]) {
        Some(Docker::NameTaken)
    } else if says(&["no space left on device"]) {
        Some(Docker::Full)
    } else if says(&[
        "cannot remove a running container",
        "stop the container before",
    ]) {
        Some(Docker::Running)
    } else if says(&["permission denied", "access denied for"]) && !says(&["pull access denied"]) {
        Some(Docker::Denied)
    } else if says(&[
        "no such image",
        "pull access denied",
        "manifest unknown",
        "repository does not exist",
    ]) {
        Some(Docker::NoImage)
    } else if says(&[
        "no such host",
        "i/o timeout",
        "tls handshake timeout",
        "context deadline exceeded",
        "network is unreachable",
        "connection refused",
        "temporary failure in name resolution",
    ]) {
        Some(Docker::Network)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lines as gvfs 1.5x writes them, `gio mount` run with `LC_ALL=C`.
    #[test]
    fn a_server_that_is_not_reached_is_known_by_gio_s_line() {
        for (line, why) in [
            (
                "gio: smb://nas/: Failed to mount Windows share: No route to host",
                Network::Unreachable,
            ),
            (
                "gio: smb://nas/: Failed to mount Windows share: Connection refused",
                Network::Refused,
            ),
            (
                "gio: sftp://nas/: Error resolving “nas”: Name or service not known",
                Network::UnknownHost,
            ),
            (
                "gio: smb://nas/: Failed to retrieve share list from server: Connection timed out",
                Network::TimedOut,
            ),
            (
                "gio: smb://nas/photos/: Failed to mount Windows share: Permission denied",
                Network::Denied,
            ),
            (
                "gio: smb://nas/nope/: Failed to mount Windows share: No such file or directory",
                Network::NoShare,
            ),
            (
                "gio: ftps://nas/: Location is not mountable",
                Network::Unsupported,
            ),
            (
                "gio: dav://nas/: The specified location is not supported",
                Network::Unsupported,
            ),
        ] {
            assert_eq!(network(line), Some(why), "{line}");
        }
        assert_eq!(network("gio: smb://nas/: Invalid argument"), None);
    }

    /// Lines of bsdtar 3.x, « bsdtar: » taken off as Evidence does.
    #[test]
    fn an_archive_that_is_not_read_is_known_by_bsdtar_s_line() {
        for (line, why) in [
            (
                "Error opening archive: Unrecognized archive format",
                Archive::Format,
            ),
            (
                "Truncated input file (needed 4096 bytes, only 12 available)",
                Archive::Damaged,
            ),
            (
                "photos/a.jpg: ZIP bad CRC: 0x1 should be 0x2",
                Archive::Damaged,
            ),
            (
                "a.bin: Unsupported ZIP compression method (99)",
                Archive::Unsupported,
            ),
            (
                "Can't create 'a.bin': No space left on device",
                Archive::Full,
            ),
            ("Can't create 'a.bin': Permission denied", Archive::Denied),
        ] {
            assert_eq!(archive(line), Some(why), "{line}");
        }
        assert_eq!(archive("Error exit delayed from previous errors."), None);
    }

    /// The text of an `io::Error` is read by its number: the same whatever the words.
    #[test]
    fn a_refusal_of_the_system_is_known_by_its_number() {
        let text = |errno| std::io::Error::from_raw_os_error(errno).to_string();
        assert_eq!(system(&text(5)), Some(System::Disk));
        assert_eq!(system(&text(16)), Some(System::Busy));
        assert_eq!(system(&text(36)), Some(System::NameTooLong));
        assert_eq!(system(&text(39)), Some(System::NotEmpty));
        assert_eq!(system(&text(107)), Some(System::Gone));
        assert_eq!(system(&text(95)), Some(System::Unsupported));
        assert_eq!(system(&text(27)), Some(System::TooBig));
        // Nothing to add to these: the sentence stays the plain one.
        assert_eq!(system(&text(40)), None);
        assert_eq!(system("failed"), None);
    }

    /// Lines of the Docker daemon, as `docker` prints them.
    #[test]
    fn a_refusal_of_docker_is_known_by_its_line() {
        for (line, why) in [
            (
                "Error response from daemon: driver failed programming external connectivity: \
                 Bind for 0.0.0.0:8080 failed: port is already allocated",
                Docker::PortTaken,
            ),
            (
                "Error response from daemon: Conflict. The container name \"/web\" is already \
                 in use by container \"3f2a\".",
                Docker::NameTaken,
            ),
            (
                "Error response from daemon: No such image: nginx:1.99",
                Docker::NoImage,
            ),
            (
                "Error response from daemon: pull access denied for acme/web, repository does \
                 not exist or may require 'docker login'",
                Docker::NoImage,
            ),
            (
                "write /var/lib/docker/tmp/x: no space left on device",
                Docker::Full,
            ),
            (
                "Error response from daemon: You cannot remove a running container 3f2a. Stop \
                 the container before attempting removal or force remove",
                Docker::Running,
            ),
            (
                "permission denied while trying to connect to the Docker daemon socket",
                Docker::Denied,
            ),
            (
                "Error response from daemon: Get \"https://registry-1.docker.io/v2/\": dial tcp: \
                 lookup registry-1.docker.io: no such host",
                Docker::Network,
            ),
        ] {
            assert_eq!(docker(line), Some(why), "{line}");
        }
        assert_eq!(
            docker("Error response from daemon: OCI runtime create failed"),
            None
        );
    }

    /// What Evidence and the Lab say of a failure holds nothing of the tool's line, known or
    /// not, in either language: the bug of the audit was the line shown as the sentence.
    #[test]
    fn no_sentence_carries_the_line_of_the_tool() {
        use crate::i18n::{self, Language};
        use crate::texts::evidence as texts;
        let lines = [
            "gio: smb://nas/: Failed to mount Windows share: No route to host",
            "gio: smb://nas/: Invalid argument",
            "Error opening archive: Unrecognized archive format",
            "Error exit delayed from previous errors.",
            "Input/output error (os error 5)",
            "Too many levels of symbolic links (os error 40)",
            "Bind for 0.0.0.0:8080 failed: port is already allocated",
            "OCI runtime create failed",
        ];
        for language in [Language::French, Language::English] {
            i18n::set_thread_language(Some(language));
            for line in lines {
                for said in [
                    texts::network_failed(line),
                    texts::archive_unreadable(line),
                    texts::system_error(line),
                    crate::lab::text::failed_refused(line),
                ] {
                    assert!(!said.is_empty() && !said.contains('{'), "{said}");
                    for word in ["gio", "os error", "Failed", "failed:", "0.0.0.0", "OCI"] {
                        assert!(!said.contains(word), "{language:?}: {said}");
                    }
                }
            }
            // A line that is known has its own sentence, not the plain one.
            assert_ne!(
                texts::network_failed(lines[0]),
                texts::network_failed(lines[1])
            );
            assert_ne!(
                texts::archive_unreadable(lines[2]),
                texts::archive_unreadable(lines[3])
            );
            assert_ne!(texts::system_error(lines[4]), texts::system_error(lines[5]));
            assert_ne!(
                crate::lab::text::failed_refused(lines[6]),
                crate::lab::text::failed_refused(lines[7])
            );
        }
        i18n::set_thread_language(None);
    }
}
