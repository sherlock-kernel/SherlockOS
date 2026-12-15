//! The preview decoded by the program itself, `sherlockos-share --preview`, as the agent does.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::path::Path;

    use share_agent::preview::{SIDE, decode_with};

    fn program() -> &'static Path {
        Path::new(env!("CARGO_BIN_EXE_sherlockos-share"))
    }

    #[test]
    fn the_decoder_process_gives_the_pixels() {
        let bytes = include_bytes!("fixtures/preview.jp2");
        let picture = decode_with(program(), bytes).unwrap();
        assert_eq!((picture.width, picture.height), (64, 48));
        assert!(picture.width <= SIDE);
    }

    #[test]
    fn what_does_not_decode_is_none_from_the_process_too() {
        assert_eq!(decode_with(program(), b"\x00\x00\x00\x0cjP  garbage"), None);
        assert_eq!(decode_with(program(), &[]), None);
        assert_eq!(decode_with(Path::new("/nonexistent/program"), b"x"), None);
    }
}
