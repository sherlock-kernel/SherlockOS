//! `apply`, then `for_child`, end to end. `apply` changes the environment of the process,
//! which needs a single thread: this test runs without libtest's harness (`harness = false`),
//! in its own process, on the main thread only. It starts itself again, without `for_child`,
//! as a shell program started by another (lot Q-294).

use std::ffi::OsStr;
use std::path::PathBuf;
use std::process::Command;

use sherlock_ui::gpu::{self, Choice};

fn main() {
    // A test runner that lists the tests first (`cargo nextest`, the CI: lot Q-18b) gets this
    // binary's one test, as libtest would name it, and nothing runs then.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--list") {
        if !args.iter().any(|a| a == "--ignored") {
            use std::io::Write as _;
            let _ = writeln!(std::io::stdout().lock(), "gpu_apply: test");
        }
        return;
    }
    if std::env::var_os(CHILD).is_some() {
        child();
        return;
    }
    // SAFETY: no harness, so no other thread exists.
    unsafe {
        // Whatever the shell that runs the test was given (an older Inquiry gave its own).
        for name in gpu::PINNED.iter().chain([&gpu::MARKER]) {
            std::env::remove_var(name);
        }
        std::env::set_var("DRI_PRIME", "1");
        std::env::set_var("__NV_PRIME_RENDER_OFFLOAD", "1");
        std::env::set_var("VK_ADD_DRIVER_FILES", "/added.json");
        std::env::set_var("VK_DRIVER_FILES", "/before.json");
        std::env::remove_var("ICED_BACKEND");
    }
    let radv = "/usr/share/vulkan/icd.d/radeon_icd.json";
    let choice = Choice::Vulkan {
        manifests: vec![PathBuf::from(radv)],
        user_backend: false,
        software: None,
    };
    // SAFETY: as above.
    unsafe { choice.apply() };

    // The process renders with Vulkan on RADV only, with no other GPU brought back in.
    assert_eq!(
        std::env::var("ICED_BACKEND").as_deref(),
        Ok("wgpu,tiny-skia")
    );
    assert_eq!(std::env::var("VK_DRIVER_FILES").as_deref(), Ok(radv));
    for name in [
        "DRI_PRIME",
        "__NV_PRIME_RENDER_OFFLOAD",
        "VK_ADD_DRIVER_FILES",
    ] {
        assert_eq!(std::env::var_os(name), None, "{name}");
    }

    // A program it starts gets the environment the process was started with.
    let mut command = Command::new("true");
    gpu::for_child(&mut command);
    let envs: Vec<_> = command.get_envs().collect();
    assert!(envs.contains(&(OsStr::new("DRI_PRIME"), Some(OsStr::new("1")))));
    assert!(envs.contains(&(
        OsStr::new("__NV_PRIME_RENDER_OFFLOAD"),
        Some(OsStr::new("1"))
    )));
    assert!(envs.contains(&(
        OsStr::new("VK_ADD_DRIVER_FILES"),
        Some(OsStr::new("/added.json"))
    )));
    assert!(envs.contains(&(
        OsStr::new("VK_DRIVER_FILES"),
        Some(OsStr::new("/before.json"))
    )));
    assert!(envs.contains(&(OsStr::new("ICED_BACKEND"), None)));
    assert!(envs.contains(&(OsStr::new("WGPU_BACKEND"), None)));
    assert!(envs.contains(&(OsStr::new(gpu::MARKER), None)));

    // The choice is written beside the variables: what they were before.
    assert!(std::env::var_os(gpu::MARKER).is_some());

    // Another shell program started without `for_child`: it inherits the choice, undoes it in
    // its own `apply`, and what it starts gets the user's environment back, not this one's.
    let output = Command::new(std::env::current_exe().unwrap_or_default())
        .env(CHILD, "1")
        .output();
    let output = output.unwrap_or_else(|error| panic!("the child: {error}"));
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{said}");
    let lines: Vec<&str> = said.lines().collect();
    for expected in [
        "DRI_PRIME=Some(\"1\")",
        "__NV_PRIME_RENDER_OFFLOAD=Some(\"1\")",
        "VK_ADD_DRIVER_FILES=Some(\"/added.json\")",
        "VK_DRIVER_FILES=Some(\"/before.json\")",
        "ICED_BACKEND=None",
        "WGPU_BACKEND=None",
        "vk_wsi_force_bgra8_unorm_first=None",
        "SHERLOCKOS_SHELL_GPU=None",
    ] {
        assert!(lines.contains(&expected), "{expected} in {lines:?}");
    }
}

/// Set for the copy of this test that plays the second shell program.
const CHILD: &str = "SHERLOCK_UI_GPU_APPLY_CHILD";

/// The second shell program: a software choice over the inherited one, then what a program it
/// starts would get, a variable a line.
fn child() {
    // It inherited the first program's choice.
    assert!(std::env::var_os("VK_DRIVER_FILES").is_some_and(|v| v != "/before.json"));
    // SAFETY: no harness, so no other thread exists.
    unsafe { Choice::Software(gpu::Reason::NoScreenChip).apply() };
    // Its own choice only: the first one's is undone.
    assert_eq!(
        std::env::var("VK_DRIVER_FILES").as_deref(),
        Ok("/before.json")
    );
    assert_eq!(std::env::var("ICED_BACKEND").as_deref(), Ok("tiny-skia"));
    let mut command = Command::new("true");
    gpu::for_child(&mut command);
    let mut given: std::collections::BTreeMap<String, Option<String>> = gpu::PINNED
        .iter()
        .map(|name| {
            let value = std::env::var(name).ok();
            ((*name).to_owned(), value)
        })
        .collect();
    given.insert(gpu::MARKER.to_owned(), std::env::var(gpu::MARKER).ok());
    for (name, value) in command.get_envs() {
        given.insert(
            name.to_string_lossy().into_owned(),
            value.map(|v| v.to_string_lossy().into_owned()),
        );
    }
    use std::io::Write as _;
    let mut out = std::io::stdout().lock();
    for (name, value) in given {
        let _ = writeln!(out, "{name}={value:?}");
    }
}
