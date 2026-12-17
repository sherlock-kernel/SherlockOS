//! The text size and fonts of the moment (lot PZ-06): a process of its own, so that no other
//! test sees them change.

use sherlock_ui::typography::*;

/// One test: the state is the process's.
#[test]
fn the_text_size_and_fonts_follow_what_is_set_and_give_the_tokens_by_default() {
    // As designed: the tokens, bit for bit.
    assert_eq!(scale(), 1.0);
    assert_eq!(ui_size().to_bits(), UI_SIZE.to_bits());
    assert_eq!(title_large_size().to_bits(), TITLE_LARGE_SIZE.to_bits());
    assert_eq!(code_line_height().to_bits(), CODE_LINE_HEIGHT.to_bits());
    assert_eq!(interface_family(), UI_FAMILY);
    assert_eq!(title_family(), TITLE_FAMILY);
    assert_eq!(code_family(), CODE_FAMILY);

    let before = generation();
    set_scale(1.5);
    assert_eq!(ui_size(), 19.5);
    assert_eq!(title_size(), 39.0);
    assert_eq!(scaled(10.0), 15.0);
    assert!(generation() > before);
    let after = generation();
    set_scale(1.5);
    assert_eq!(generation(), after, "the same size is no change");
    set_scale(9.0);
    assert_eq!(scale(), 2.0);
    set_scale(0.1);
    assert_eq!(scale(), 0.75);
    set_scale(f32::NAN);
    assert_eq!(scale(), 1.0);

    set_interface_family(Some(" Cantarell "));
    assert_eq!(interface_family(), "Cantarell");
    assert_eq!(
        title_family(),
        "Cantarell",
        "titles take the interface font"
    );
    assert_eq!(chosen_interface_family(), Some("Cantarell"));
    let name = interface_family();
    set_interface_family(Some("Noto Sans"));
    set_interface_family(Some("Cantarell"));
    assert!(
        std::ptr::eq(name, interface_family()),
        "a name is kept once"
    );
    set_monospace_family(Some("Fira Code"));
    assert_eq!(code_family(), "Fira Code");
    // The house names, or nothing, give the house fonts back.
    set_interface_family(Some(UI_FAMILY));
    set_monospace_family(Some(""));
    assert_eq!(chosen_interface_family(), None);
    assert_eq!(title_family(), TITLE_FAMILY);
    assert_eq!(code_family(), CODE_FAMILY);
    set_interface_family(None);
    set_monospace_family(None);
    assert_eq!(scale(), 1.0);
}

/// The families offered on « Apparence »: sorted, each once, without the house fonts nor the
/// fonts of icons.
#[test]
fn the_installed_families_are_offered_sorted_without_the_house_ones() {
    let faces = [
        ("Noto Sans", false),
        ("Inter Variable", false),
        ("cantarell", false),
        ("Noto Sans", false),
        ("Noto Color Emoji", false),
        ("Fira Code", true),
        ("JetBrains Mono", true),
        ("Material Icons", false),
        ("DejaVu Sans Mono", true),
    ]
    .map(|(f, m)| (f.to_owned(), m))
    .to_vec();
    let (proportional, monospaced) = families_of(faces);
    assert_eq!(proportional, ["cantarell", "Noto Sans"]);
    assert_eq!(monospaced, ["DejaVu Sans Mono", "Fira Code"]);
}

/// A monospace family is measured: the bundled JetBrains Mono, loaded, gives its own 0.6, the
/// advance `code_advance` gives for the house font (not called here, where the other test
/// changes the families).
#[test]
fn the_advance_of_the_monospace_font_is_measured() {
    iced_renderer::graphics::text::font_system()
        .write()
        .unwrap()
        .load_font(std::borrow::Cow::Borrowed(FONTS[2]));
    let measured = advance_of(CODE_FAMILY).expect("a measure");
    assert!((measured - 0.6).abs() < 0.01, "{measured}");
}
