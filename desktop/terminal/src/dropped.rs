//! What a drop on Inquiry types (lot T-03): files as their paths, quoted for the shell and
//! separated by spaces, text as it is. No Wayland here: the types an offer is read in, the
//! `text/uri-list` it gives and the words it becomes, tested on their own (`dnd.rs` reads them).

use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
use std::path::{Component, Path, PathBuf};

/// The list of files a file manager drags (RFC 2483).
pub const URI_LIST: &str = "text/uri-list";
/// A picture without a file: the screenshot's thumbnail when the capture was not saved.
pub const PNG: &str = "image/png";
/// The text types, the preferred first.
pub const TEXTS: [&str; 4] = [
    "text/plain;charset=utf-8",
    "UTF8_STRING",
    "text/plain",
    "STRING",
];

/// The document portal's key for the files a Flatpak application drags (lot T-14): its own
/// paths mean nothing outside its sandbox, the portal gives the ones that do.
pub const PORTAL: &str = "application/vnd.portal.filetransfer";
/// The name the key had before.
pub const PORTAL_OLD: &str = "application/vnd.portal.files";

/// The portal's type among `types`, if the source offers one.
pub fn portal_type(types: &[String]) -> Option<&'static str> {
    [PORTAL, PORTAL_OLD]
        .into_iter()
        .find(|wanted| types.iter().any(|t| t == wanted))
}

/// The key in the bytes of the portal's type: text, maybe ended by a NUL.
pub fn portal_key(bytes: &[u8]) -> Option<String> {
    let key = std::str::from_utf8(bytes).ok()?;
    let key = key.trim_end_matches('\0').trim();
    (!key.is_empty() && !key.contains('\0')).then(|| key.to_owned())
}

/// Most files taken from one drop.
pub const MAX_FILES: usize = 10_000;

/// What was dropped, once read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dropped {
    /// Local files and folders, in the order of the list.
    Paths(Vec<PathBuf>),
    /// Text: a selection dragged out of a browser or an editor, or addresses that are not
    /// local files (`https://…`).
    Text(String),
}

/// The type a drop is read in among `types`: the list of files first (Evidence offers it with
/// its text), then text, then a picture alone, then the portal's key alone (`dnd.rs` asks for
/// it with the others when it is there). `None`: nothing Inquiry can type.
pub fn chosen(types: &[String]) -> Option<&'static str> {
    std::iter::once(URI_LIST)
        .chain(TEXTS)
        .chain([PNG, PORTAL, PORTAL_OLD])
        .find(|wanted| types.iter().any(|t| t == wanted))
}

/// The bytes of `mime` as what they mean: a `text/uri-list`'s local files (its other
/// addresses as text, one a line), or the text. A picture is saved by the reader, not here.
pub fn read(mime: &str, bytes: &[u8]) -> Option<Dropped> {
    let text = String::from_utf8_lossy(bytes);
    if mime != URI_LIST {
        let text = text.trim_end_matches('\0');
        return (!text.is_empty()).then(|| Dropped::Text(text.to_owned()));
    }
    let lines: Vec<&str> = text
        .split(['\r', '\n'])
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .take(MAX_FILES)
        .collect();
    let paths: Option<Vec<PathBuf>> = lines.iter().map(|l| local_path(l)).collect();
    match paths {
        Some(paths) if !paths.is_empty() => Some(Dropped::Paths(paths)),
        // An address that is not a local file: the list goes as text, as typed by hand.
        _ if !lines.is_empty() => Some(Dropped::Text(lines.join(" "))),
        _ => None,
    }
}

/// The path of a local `file://` address: no other host than this one, absolute, decoded,
/// without `..`.
pub fn local_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let path = if rest.starts_with('/') {
        rest
    } else {
        // `file://localhost/…`, or this machine's name.
        let slash = rest.find('/')?;
        let host = &rest[..slash];
        let here = host.eq_ignore_ascii_case("localhost")
            || std::fs::read_to_string("/etc/hostname").is_ok_and(|h| h.trim() == host);
        if !here {
            return None;
        }
        &rest[slash..]
    };
    // A fragment or a query is not part of a file's path.
    let path = path.split(['?', '#']).next().unwrap_or(path);
    let path = PathBuf::from(OsString::from_vec(decoded(path)?));
    let clean = path.is_absolute()
        && path
            .components()
            .all(|c| !matches!(c, Component::ParentDir | Component::CurDir));
    clean.then_some(path)
}

/// `text` with its `%XX` turned back into bytes.
fn decoded(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    (!out.contains(&0)).then_some(out)
}

/// What the drop types: each path quoted for the shell, separated by spaces, with a space
/// after the last so that the next word or drop follows; text as it is.
pub fn typed(dropped: &Dropped) -> String {
    match dropped {
        Dropped::Paths(paths) => {
            let mut out = paths
                .iter()
                .map(|p| quoted(p))
                .collect::<Vec<_>>()
                .join(" ");
            out.push(' ');
            out
        }
        Dropped::Text(text) => text.clone(),
    }
}

/// Characters a shell word keeps as they are (bash, zsh, fish): no quoting needed.
fn plain(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"/._-+,:@%=".contains(&byte)
}

/// `path` as one word of bash, zsh or fish: as it is when it holds only plain characters,
/// else between single quotes (a quote in it as `'\''`). A name with a control character
/// (a line end would run the line halfway) or bytes that are not UTF-8 is written `$'…'`
/// with its bytes escaped, which bash and zsh read.
pub fn quoted(path: &Path) -> String {
    let bytes = path.as_os_str().as_bytes();
    if !bytes.is_empty() && bytes.iter().all(|&b| plain(b)) {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    match std::str::from_utf8(bytes) {
        Ok(text) if !text.chars().any(char::is_control) => {
            format!("'{}'", text.replace('\'', r"'\''"))
        }
        _ => {
            let mut out = String::from("$'");
            for chunk in bytes.utf8_chunks() {
                for c in chunk.valid().chars() {
                    match c {
                        '\'' => out.push_str(r"\'"),
                        '\\' => out.push_str(r"\\"),
                        c if c.is_control() => {
                            let mut buf = [0; 4];
                            for b in c.encode_utf8(&mut buf).bytes() {
                                out.push_str(&format!("\\x{b:02x}"));
                            }
                        }
                        c => out.push(c),
                    }
                }
                for b in chunk.invalid() {
                    out.push_str(&format!("\\x{b:02x}"));
                }
            }
            out.push('\'');
            out
        }
    }
}

/// Where a picture dropped without a file is saved: `$XDG_CACHE_HOME/inquiry/drops`, else
/// `~/.cache/inquiry/drops`.
pub fn drops_folder() -> Option<PathBuf> {
    let cache = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    Some(cache.join("inquiry").join("drops"))
}

/// Saves the PNG `bytes` in `folder` under a new name, its path then typed as a dropped file.
pub fn save_png(folder: &Path, bytes: &[u8]) -> std::io::Result<PathBuf> {
    use std::io::Write as _;
    std::fs::create_dir_all(folder)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    for n in 0..100u32 {
        let name = match n {
            0 => format!("capture-{stamp}.png"),
            n => format!("capture-{stamp}-{n}.png"),
        };
        let path = folder.join(name);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => {
                file.write_all(bytes)?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::other("no free name"))
}

/// Where an Alt+drop goes (lot T-07b): the one folder dropped, or the folder of the one file.
/// `None`: text, or more than one path.
pub fn cd_target(dropped: &Dropped) -> Option<PathBuf> {
    let Dropped::Paths(paths) = dropped else {
        return None;
    };
    let [path] = paths.as_slice() else {
        return None;
    };
    if path.is_dir() {
        Some(path.clone())
    } else {
        path.parent().map(Path::to_path_buf)
    }
}

/// The command an Alt+drop runs: `cd -- <folder>`, quoted as a drop types it.
pub fn cd_command(folder: &Path) -> String {
    format!("cd -- {}", quoted(folder))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_portal_s_key_is_read_and_preferred_to_the_sandbox_s_paths() {
        let types = |list: &[&str]| list.iter().map(|t| (*t).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            portal_type(&types(&[URI_LIST, PORTAL, "text/plain"])),
            Some(PORTAL)
        );
        assert_eq!(portal_type(&types(&[PORTAL_OLD])), Some(PORTAL_OLD));
        assert_eq!(portal_type(&types(&[URI_LIST])), None);
        assert_eq!(chosen(&types(&[PORTAL, URI_LIST])), Some(URI_LIST));
        assert_eq!(chosen(&types(&[PORTAL])), Some(PORTAL));
        assert_eq!(portal_key(b"1234567\0").as_deref(), Some("1234567"));
        assert_eq!(portal_key(b" \0"), None);
        assert_eq!(portal_key(b"12\x0034"), None);
        assert_eq!(portal_key(b"\xff\xfe"), None);
    }

    #[test]
    fn an_alt_drop_goes_to_the_folder_dropped_or_to_the_file_s() {
        let home = std::env::temp_dir().join(format!("inquiry-cd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join("Mes projets")).unwrap();
        std::fs::write(home.join("Mes projets/notes.txt"), "x").unwrap();
        let one = |p: PathBuf| Dropped::Paths(vec![p]);
        assert_eq!(
            cd_target(&one(home.join("Mes projets"))),
            Some(home.join("Mes projets"))
        );
        assert_eq!(
            cd_target(&one(home.join("Mes projets/notes.txt"))),
            Some(home.join("Mes projets"))
        );
        let two = Dropped::Paths(vec![home.clone(), home.join("Mes projets")]);
        assert_eq!(cd_target(&two), None);
        assert_eq!(cd_target(&Dropped::Text("ls".into())), None);
        assert_eq!(
            cd_command(&home.join("Mes projets")),
            format!("cd -- '{}/Mes projets'", home.display())
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    fn types(list: &[&str]) -> Vec<String> {
        list.iter().map(|t| (*t).to_owned()).collect()
    }

    #[test]
    fn the_list_of_files_is_read_before_its_text_and_a_picture_last() {
        // What Evidence offers: the list, GNOME's list, the portal's key, the text.
        let evidence = types(&[
            "x-special/gnome-copied-files",
            "text/uri-list",
            "application/vnd.portal.filetransfer",
            "text/plain;charset=utf-8",
        ]);
        assert_eq!(chosen(&evidence), Some(URI_LIST));
        // The screenshot's thumbnail: its picture, and its file when it was saved.
        assert_eq!(
            chosen(&types(&["image/png", "text/uri-list"])),
            Some(URI_LIST)
        );
        assert_eq!(chosen(&types(&["image/png"])), Some(PNG));
        // A browser's selection.
        assert_eq!(
            chosen(&types(&["text/html", "text/plain", "UTF8_STRING"])),
            Some("UTF8_STRING")
        );
        assert_eq!(chosen(&types(&["text/html", "application/x-moz"])), None);
    }

    #[test]
    fn a_list_of_files_gives_their_decoded_paths() {
        let list = b"# from Evidence\r\nfile:///home/lea/Mes%20documents/rapport%C3%A9.pdf\r\nfile://localhost/tmp/a\r\n";
        assert_eq!(
            read(URI_LIST, list),
            Some(Dropped::Paths(vec![
                PathBuf::from("/home/lea/Mes documents/rapporté.pdf"),
                PathBuf::from("/tmp/a"),
            ]))
        );
        // The compositor's thumbnail ends its single line with CR LF as well.
        assert_eq!(
            read(URI_LIST, b"file:///home/lea/Images/capture.png\r\n"),
            Some(Dropped::Paths(vec![PathBuf::from(
                "/home/lea/Images/capture.png"
            )]))
        );
    }

    #[test]
    fn addresses_that_are_not_local_files_are_typed_as_text() {
        assert_eq!(
            read(URI_LIST, b"https://sherlockos.org/\r\n"),
            Some(Dropped::Text("https://sherlockos.org/".into()))
        );
        assert_eq!(local_path("file://autre-machine/etc/passwd"), None);
        assert_eq!(local_path("file:///tmp/../etc/passwd"), None);
        assert_eq!(local_path("file:///tmp/a%00b"), None);
        assert_eq!(local_path("file:///tmp/%zz"), None);
        assert_eq!(read(URI_LIST, b"# rien\r\n"), None);
    }

    #[test]
    fn text_is_typed_as_it_is() {
        assert_eq!(
            read("text/plain", b"echo bonjour\n"),
            Some(Dropped::Text("echo bonjour\n".into()))
        );
        assert_eq!(read("text/plain", b""), None);
        assert_eq!(typed(&Dropped::Text("ls -l".into())), "ls -l");
    }

    #[test]
    fn paths_are_quoted_for_the_shell_and_separated_by_spaces() {
        let dropped = Dropped::Paths(vec![
            PathBuf::from("/home/lea/notes.txt"),
            PathBuf::from("/home/lea/Mes documents"),
            PathBuf::from("/home/lea/l'été $HOME `x` *.rs"),
        ]);
        assert_eq!(
            typed(&dropped),
            r"/home/lea/notes.txt '/home/lea/Mes documents' '/home/lea/l'\''été $HOME `x` *.rs' "
        );
    }

    #[test]
    fn a_name_with_a_line_end_or_foreign_bytes_cannot_run_the_line() {
        assert_eq!(
            quoted(Path::new("/tmp/a\nrm -rf ~")),
            r"$'/tmp/a\x0arm -rf ~'"
        );
        let foreign = PathBuf::from(OsString::from_vec(b"/tmp/caf\xe9'".to_vec()));
        assert_eq!(quoted(&foreign), r"$'/tmp/caf\xe9\''");
        // A tilde is not expanded inside quotes, and is quoted.
        assert_eq!(quoted(Path::new("/tmp/~x")), "'/tmp/~x'");
    }

    #[test]
    fn a_picture_without_a_file_is_saved_under_a_new_name() {
        let folder = std::env::temp_dir().join(format!("inquiry-drops-{}", std::process::id()));
        let first = save_png(&folder, b"\x89PNG").unwrap();
        let second = save_png(&folder, b"\x89PNG").unwrap();
        assert_ne!(first, second);
        assert_eq!(std::fs::read(&first).unwrap(), b"\x89PNG");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
