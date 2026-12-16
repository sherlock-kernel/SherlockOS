//! A program the launcher starts gets the user's environment, not the launcher's renderer
//! choice (lot Q-294): its own process, without libtest's harness, as `apply` needs.

use launcher::source::Command;
use sherlock_ui::gpu::children_test;

fn main() {
    // SAFETY: no harness, so no other thread exists yet.
    unsafe { children_test::run("gpu_children", test) };
}

/// The starts, from the process given the choice.
fn test(dir: &std::path::Path) {
    let program = children_test::recorder(dir, "application");
    let command = Command {
        program: program.clone().into_os_string(),
        args: Vec::new(),
        dir: None,
        app: Some(String::from("application")),
    };
    launcher::launch::spawn(&command).unwrap_or_else(|error| panic!("{error}"));
    children_test::assert_unpinned(&program, "the launcher");
}
