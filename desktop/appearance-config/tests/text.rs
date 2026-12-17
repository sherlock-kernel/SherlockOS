//! Lot PZ-06: the text's size and fonts of the file applied to the whole process, before the
//! first frame (`theme_now`) and live (`follow`). A process of its own: the typography is the
//! process's.

use std::sync::mpsc;
use std::time::Duration;

use appearance_config::{Event, Text, TextSize};
use sherlock_ui::typography;

#[test]
fn the_text_of_the_file_is_applied_at_start_and_live() {
    let dir = std::env::temp_dir().join(format!("appearance-text-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("appearance.conf");
    std::fs::write(
        &file,
        "[Appearance]\nTextSize=125\nInterfaceFont=Cantarell\n",
    )
    .unwrap();
    let _ = appearance_config::theme_now(&file);
    assert_eq!(typography::scale(), 1.25);
    assert_eq!(typography::ui_size(), typography::UI_SIZE * 1.25);
    assert_eq!(typography::interface_family(), "Cantarell");
    assert_eq!(typography::title_family(), "Cantarell");
    assert_eq!(typography::code_family(), typography::CODE_FAMILY);

    let (send, receive) = mpsc::channel();
    appearance_config::follow(file.clone(), move |event| match event {
        Event::Text(text) => send.send(text).is_ok(),
        _ => true,
    })
    .unwrap();
    let next = || {
        receive
            .recv_timeout(Duration::from_secs(10))
            .expect("a text")
    };
    assert_eq!(next().size, TextSize::new(125).unwrap());
    std::fs::write(
        &file,
        "[Appearance]\nTextSize=150\nMonospaceFont=Fira Code\n",
    )
    .unwrap();
    let text = next();
    assert_eq!(text.monospace_font.as_deref(), Some("Fira Code"));
    // Applied before it is told.
    assert_eq!(typography::title_size(), typography::TITLE_SIZE * 1.5);
    assert_eq!(typography::interface_family(), typography::UI_FAMILY);
    assert_eq!(typography::title_family(), typography::TITLE_FAMILY);
    assert_eq!(typography::code_family(), "Fira Code");
    std::fs::remove_file(&file).unwrap();
    assert_eq!(next(), Text::default());
    assert_eq!(typography::scale(), 1.0);
    assert_eq!(typography::code_family(), typography::CODE_FAMILY);
    let _ = std::fs::remove_dir_all(&dir);
}
