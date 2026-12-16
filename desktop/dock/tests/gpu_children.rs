//! What the dock starts gets the user's environment, not the dock's renderer choice (lot
//! Q-294): Evidence on a folder, and a file of the stack with its application. Its own process,
//! without libtest's harness, as `apply` needs.

use sherlock_ui::gpu::children_test;

fn main() {
    // SAFETY: no harness, so no other thread exists yet.
    unsafe { children_test::run("gpu_children", test) };
}

/// The starts, from the process given the choice.
fn test(dir: &std::path::Path) {
    let evidence = children_test::recorder(dir, "evidence");
    // The applications of a home of the test's own: one that opens text.
    let opener = children_test::recorder(dir, "opener");
    let applications = dir.join("data/applications");
    std::fs::create_dir_all(&applications).unwrap_or_else(|error| panic!("{error}"));
    std::fs::write(
        applications.join("opener.desktop"),
        format!(
            "[Desktop Entry]\nType=Application\nName=Opener\nExec={} %f\n\
             MimeType=text/plain;\n",
            opener.display()
        ),
    )
    .unwrap_or_else(|error| panic!("{error}"));
    // Its own glob of the type, without the machine's shared-mime-info.
    std::fs::create_dir_all(dir.join("data/mime")).unwrap_or_else(|error| panic!("{error}"));
    std::fs::write(dir.join("data/mime/globs2"), "50:text/plain:*.txt\n")
        .unwrap_or_else(|error| panic!("{error}"));
    std::fs::create_dir_all(dir.join("config")).unwrap_or_else(|error| panic!("{error}"));
    std::fs::write(
        dir.join("config/mimeapps.list"),
        "[Default Applications]\ntext/plain=opener.desktop\n",
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let file = dir.join("notes.txt");
    std::fs::write(&file, "notes\n").unwrap_or_else(|error| panic!("{error}"));
    // SAFETY: nothing else runs yet (the test runs without harness): the dock's threads start below.
    unsafe {
        std::env::set_var("SHERLOCKOS_BIN", dir);
        std::env::set_var("HOME", dir);
        std::env::set_var("XDG_DATA_HOME", dir.join("data"));
        std::env::set_var("XDG_DATA_DIRS", dir.join("none"));
        std::env::set_var("XDG_CONFIG_HOME", dir.join("config"));
        std::env::set_var("XDG_CONFIG_DIRS", dir.join("none"));
    }

    dock::launch::open_in_evidence(&dir.to_string_lossy())
        .unwrap_or_else(|error| panic!("{error}"));
    children_test::assert_unpinned(&evidence, "the dock, Evidence");
    dock::stack::open(file, false);
    children_test::assert_unpinned(&opener, "the dock's stack");
}
