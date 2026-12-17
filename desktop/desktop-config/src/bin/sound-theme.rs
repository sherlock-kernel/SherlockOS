//! `sound-theme <dir>`: writes SherlockOS's sound theme in `<dir>/sherlockos` (lot PZ-12,
//! `desktop_config::sounds::synth`). The package build runs it; `just sounds` too.

use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let dir = std::env::args_os()
        .nth(1)
        .ok_or("usage: sound-theme <dir>")?;
    desktop_config::sounds::synth::write_theme(std::path::Path::new(&dir))?;
    Ok(())
}
