//! The conversations' service, started by a shell program that asks it (Sherlock's application,
//! Inquiry, the launcher), gets the user's environment, not that program's renderer choice: Claude
//! Code runs the user's commands from it (lot Q-294). Its own process, without libtest's
//! harness, as `apply` needs.

use sherlock_conversations::client::Client;
use sherlock_ui::gpu::children_test;

fn main() {
    // SAFETY: no harness, so no other thread exists yet.
    unsafe { children_test::run("gpu_children", test) };
}

/// The starts, from the process given the choice.
fn test(dir: &std::path::Path) {
    let program = children_test::recorder(dir, "sherlock-conversations");
    // SAFETY: nothing else runs yet (the test runs without harness).
    unsafe { std::env::set_var("SHERLOCKOS_BIN", dir) };
    // Nobody listens: the client starts the service, which only writes its environment.
    let client = Client::new(&dir.join("nobody.sock"));
    let answer = client.with_service(|c| c.call(&serde_json::json!({"op": "list"})));
    assert!(answer.is_err());
    children_test::assert_unpinned(&program, "the conversations' client");
}
