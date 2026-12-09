//! Lot A-32 / Q-241: the terminal is one of Sherlock's entries (`docs/sherlock-everywhere.md`).
//! It keeps its own panel, but its conversation is made in the shared service, drawn with the
//! shared view.

use std::fs;
use std::path::PathBuf;

fn read(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    fs::read_to_string(root.join(relative)).unwrap_or_else(|e| panic!("{relative}: {e}"))
}

#[test]
fn the_terminal_is_listed_among_the_entries_with_its_reason() {
    let doc = read("../../docs/sherlock-everywhere.md");
    let table: String = doc
        .lines()
        .filter(|l| l.starts_with('|'))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(table.contains("Inquiry"), "Inquiry is not in the table");
    assert!(
        doc.contains("## Inquiry (terminal)"),
        "the doc does not say how the terminal differs"
    );
}

#[test]
fn the_terminals_conversation_goes_through_the_shared_pieces() {
    let app = read("src/app.rs");
    let view = read("src/view.rs");
    // The conversation is made in the session's service as Sherlock's application makes it.
    assert!(app.contains("sherlock_app::conversations::with_service"));
    assert!(app.contains("c.create(Source::App, None)"));
    // And drawn as his application draws it: animated step lines.
    assert!(
        view.contains("sherlock_app::view::thread(&panel.thread, sherlock_ui::animated::clock())")
    );
}
