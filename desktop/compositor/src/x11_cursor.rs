//! The pointer's size and theme for the X11 applications (lot PZ-09): `Xcursor.size` and
//! `Xcursor.theme` in the resources of XWayland's root window (`RESOURCE_MANAGER`), which libXcursor
//! reads before `XCURSOR_SIZE` and `XCURSOR_THEME`. Written as an X11 client of XWayland, in a
//! thread of its own, when XWayland is ready and whenever the size or the theme changes (the
//! desktop's theme for the house cursors, `pointer.conf` for the chosen ones): an X11
//! application started after a change draws the new pointer; one already running keeps the
//! cursors it loaded.

use x11rb::{
    connection::Connection as _,
    protocol::xproto::{AtomEnum, ConnectionExt as _, PropMode},
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

/// Longest resources read and written back, in 4-byte units: what xrdb leaves is far less.
const MAX_WORDS: u32 = 1 << 20;

/// `resources` with `Xcursor.size` and `Xcursor.theme` set to `size` and `theme`: their lines
/// replaced, or added at the end; every other line kept as it is.
pub fn merged(resources: &str, size: u32, theme: &str) -> String {
    let mut out: String = resources
        .lines()
        .filter(|line| {
            let key = line.split(':').next().unwrap_or_default().trim();
            key != "Xcursor.size" && key != "Xcursor.theme"
        })
        .map(|line| format!("{line}\n"))
        .collect();
    out.push_str(&format!("Xcursor.size:\t{size}\nXcursor.theme:\t{theme}\n"));
    out
}

/// Writes the pointer's `size` and `theme` into the resources of XWayland's display `number`,
/// in a thread of its own; a failure is logged.
pub fn publish(number: u32, size: u32, theme: String) {
    let spawned = std::thread::Builder::new()
        .name(String::from("x11-cursor"))
        .spawn(move || {
            if let Err(error) = write(number, size, &theme) {
                tracing::warn!(x11 = number, %error, "cannot give the pointer to the X11 applications");
            } else {
                tracing::info!(x11 = number, size, theme, "pointer given to the X11 applications");
            }
        });
    if let Err(error) = spawned {
        tracing::warn!(%error, "cannot start the thread of the X11 pointer");
    }
}

fn write(display: u32, size: u32, theme: &str) -> Result<(), Box<dyn std::error::Error>> {
    let (conn, screen) = RustConnection::connect(Some(&format!(":{display}")))?;
    let root = conn.setup().roots[screen].root;
    let reply = conn
        .get_property(
            false,
            root,
            AtomEnum::RESOURCE_MANAGER,
            AtomEnum::STRING,
            0,
            MAX_WORDS,
        )?
        .reply()?;
    let before = String::from_utf8_lossy(&reply.value);
    let after = merged(&before, size, theme);
    conn.change_property8(
        PropMode::REPLACE,
        root,
        AtomEnum::RESOURCE_MANAGER,
        AtomEnum::STRING,
        after.as_bytes(),
    )?;
    conn.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cursor_lines_are_set_and_the_others_kept() {
        assert_eq!(
            merged("", 24, "sherlockos"),
            "Xcursor.size:\t24\nXcursor.theme:\tsherlockos\n"
        );
        let before = "Xft.dpi:\t96\nXcursor.size:\t24\n*background:\tblack\nXcursor.theme: old\n";
        assert_eq!(
            merged(before, 48, "Adwaita"),
            "Xft.dpi:\t96\n*background:\tblack\nXcursor.size:\t48\nXcursor.theme:\tAdwaita\n"
        );
    }
}
