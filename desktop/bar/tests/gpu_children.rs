//! A program the bar starts gets the user's environment, not the bar's renderer choice (lot
//! Q-294): its own process, without libtest's harness, as `apply` needs.

use bar::programs::{Spawn, Start as _};
use sherlock_ui::gpu::children_test;

fn main() {
    // SAFETY: no harness, so no other thread exists yet.
    unsafe { children_test::run("gpu_children", test) };
}

/// The starts, from the process given the choice.
fn test(dir: &std::path::Path) {
    let program = children_test::recorder(dir, "settings");
    // SAFETY: nothing else runs yet (the test runs without harness).
    unsafe { std::env::set_var("SHERLOCKOS_BIN", dir) };
    Spawn
        .start("settings")
        .unwrap_or_else(|error| panic!("{error}"));
    children_test::assert_unpinned(&program, "the bar");
}
