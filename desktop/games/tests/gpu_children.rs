//! Steam's client, started by the Games interface of the game mode, gets the user's environment,
//! not the interface's renderer choice (lot Q-294), nor MangoHud's variables, nor a card's but
//! the ones its runner gives (lot Q-321): its own process, without libtest's harness, as
//! `apply` needs.

use games::client::{Address, Client};
use games::steam::Steam;
use sherlock_ui::gpu::children_test;

fn main() {
    // SAFETY: no harness, so no other thread exists yet.
    unsafe { children_test::run("gpu_children", test) };
}

/// The client started as the interface starts it, on a machine with one card (no runner).
fn test(dir: &std::path::Path) {
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap_or_else(|error| panic!("{error}"));
    let program = children_test::recorder(&bin, "steam");
    let steam = Steam {
        root: dir.join("Steam"),
        dot_steam: dir.join(".steam"),
        flatpak: false,
    };
    let mut client = Client::new(steam, Vec::new());
    client.path = vec![bin];
    client.proc = dir.join("proc");
    client.prepare = sherlock_ui::gpu::for_child;
    client
        .open(Address::Run(1_222_140))
        .unwrap_or_else(|error| panic!("{error}"));
    children_test::assert_unpinned(&program, "Steam's client");
    let env = std::fs::read_to_string(format!("{}.env", program.display()))
        .unwrap_or_else(|error| panic!("{error}"));
    for name in [
        "MANGOHUD",
        "MANGOHUD_CONFIGFILE",
        "__NV_PRIME_RENDER_OFFLOAD",
        "__VK_LAYER_NV_optimus",
        "DXVK_FILTER_DEVICE_NAME",
    ] {
        assert!(
            !env.lines().any(|l| l.starts_with(&format!("{name}="))),
            "{name} given to Steam's client:\n{env}"
        );
    }
}
