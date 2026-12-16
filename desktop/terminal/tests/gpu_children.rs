//! The shell of Inquiry's pseudo-terminal, and a program it runs (`-e`), get the user's
//! environment, not Inquiry's renderer choice (lot Q-294): `vulkaninfo` in a terminal sees every
//! card. Its own process, without libtest's harness, as `apply` needs.

use iced::futures::channel::mpsc;
use sherlock_ui::gpu::children_test;
use terminal::pane::{GridSize, Launch, Pane};

fn main() {
    // SAFETY: no harness, so no other thread exists yet.
    unsafe { children_test::run("gpu_children", test) };
}

/// The starts, from the process given the choice.
fn test(dir: &std::path::Path) {
    let shell = children_test::recorder(dir, "shell");
    let program = children_test::recorder(dir, "program");
    // SAFETY: nothing else runs yet (the test runs without harness): the panes' threads start below.
    unsafe {
        std::env::set_var("SHELL", &shell);
        std::env::set_var("INQUIRY_SHELL_INTEGRATION", "0");
    }
    let size = GridSize {
        columns: 80,
        lines: 25,
    };
    let (sender, _receiver) = mpsc::unbounded();
    let launch = |command: Vec<String>| Launch {
        command,
        directory: Some(dir.to_owned()),
        inside: None,
        read_back: false,
    };
    let user_shell = Pane::spawn(1, &launch(Vec::new()), size, (8.0, 18.0), sender.clone());
    let user_shell = user_shell.unwrap_or_else(|error| panic!("{error}"));
    children_test::assert_unpinned(&shell, "Inquiry, the user's shell");
    let command = vec![program.to_string_lossy().into_owned()];
    let run = Pane::spawn(2, &launch(command), size, (8.0, 18.0), sender)
        .unwrap_or_else(|error| panic!("{error}"));
    children_test::assert_unpinned(&program, "Inquiry, -e");
    drop((user_shell, run));
}
