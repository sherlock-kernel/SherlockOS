//! A program Control Room starts (the browser on the release notes) gets the user's
//! environment, not Control Room's renderer choice (lot Q-294): its own process, without
//! libtest's harness, as `apply` needs.

use sherlock_ui::gpu::children_test;

fn main() {
    // SAFETY: no harness, so no other thread exists yet.
    unsafe { children_test::run("gpu_children", test) };
}

/// The starts, from the process given the choice.
fn test(dir: &std::path::Path) {
    let program = children_test::recorder(dir, "browser");
    control_room::about::launch(program.clone().into_os_string(), Vec::new());
    children_test::assert_unpinned(&program, "Control Room");
}
