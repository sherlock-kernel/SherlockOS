//! Real desktop files (lot D-74): Claude Desktop's three AUR packagings, Heroic's and Discord's
//! Flatpak exports, Steam's, VS Code's, a Chromium web app's; and a fake `/proc`.

use super::*;
use crate::testing::TempDir;

/// `com.anthropic.Claude.desktop` of the AUR's `claude-desktop-bin` since 1.22209.
const CLAUDE: &str = "[Desktop Entry]\nName=Claude\nComment=Desktop application for Claude.ai\n\
GenericName=AI Assistant\nExec=claude-desktop %U\nIcon=claude-desktop\nType=Application\n\
StartupNotify=true\nStartupWMClass=com.anthropic.Claude\nSingleMainWindow=true\n\
Categories=Utility;Development;\nMimeType=x-scheme-handler/claude;\nActions=NewChat;NewCode;\n";
/// `claude-desktop.desktop` of the same package in 1.19367 and 1.20186.
const CLAUDE_DESKTOP: &str = "[Desktop Entry]\nName=Claude\nExec=claude-desktop %U\n\
Icon=claude-desktop\nType=Application\nStartupWMClass=claude-desktop\nSingleMainWindow=true\n\
Categories=Utility;Development;\n";
/// `claude.desktop` of the same package in 1.14271.
const CLAUDE_OLD: &str = "[Desktop Entry]\nName=Claude\nComment=Claude AI Desktop Application\n\
Exec=claude-desktop %u\nIcon=claude-desktop\nType=Application\nTerminal=false\n\
Categories=Office;Utility;Chat;\nMimeType=x-scheme-handler/claude;\nStartupWMClass=claude\n";
/// Flatpak's export of `com.heroicgameslauncher.hgl.desktop`.
const HEROIC: &str = "[Desktop Entry]\nName=Heroic Games Launcher\n\
Exec=/usr/bin/flatpak run --branch=stable --arch=x86_64 --command=heroic-run --file-forwarding com.heroicgameslauncher.hgl @@u %u @@\n\
Terminal=false\nSingleMainWindow=true\nType=Application\nIcon=com.heroicgameslauncher.hgl\n\
StartupWMClass=heroic\nMimeType=x-scheme-handler/heroic;\nCategories=Game;PackageManager;\n\
X-Flatpak=com.heroicgameslauncher.hgl\n";
/// Flatpak's export of `com.discordapp.Discord.desktop`.
const DISCORD: &str = "[Desktop Entry]\nName=Discord\nStartupWMClass=discord\n\
Exec=/usr/bin/flatpak run --branch=stable --arch=x86_64 --command=com.discordapp.Discord --file-forwarding com.discordapp.Discord @@u %U @@\n\
Icon=com.discordapp.Discord\nType=Application\nCategories=Network;InstantMessaging;\n\
X-Flatpak=com.discordapp.Discord\n";
/// Valve's `steam.desktop`.
const STEAM: &str = "[Desktop Entry]\nName=Steam\nExec=/usr/bin/steam %U\nIcon=steam\n\
Terminal=false\nType=Application\nCategories=Network;FileTransfer;Game;\n\
MimeType=x-scheme-handler/steam;x-scheme-handler/steamlink;\nPrefersNonDefaultGPU=true\n";
/// VS Code's `code.desktop` and `code-url-handler.desktop`, as Microsoft's package fills them.
const CODE: &str = "[Desktop Entry]\nName=Visual Studio Code\nExec=/usr/share/code/code %F\n\
Icon=vscode\nType=Application\nStartupNotify=false\nStartupWMClass=Code\n\
Categories=TextEditor;Development;IDE;\nActions=new-empty-window;\n";
const CODE_URL: &str = "[Desktop Entry]\nName=Visual Studio Code - URL Handler\n\
Exec=/usr/share/code/code --open-url %U\nIcon=vscode\nType=Application\nNoDisplay=true\n\
StartupWMClass=Code\nMimeType=x-scheme-handler/vscode;\n";
/// A web app Chromium installed (`~/.local/share/applications`).
const PWA_HASH: &str = "agimnkijcaahngcdmfeangaknmldooml";
fn pwa() -> String {
    format!(
        "[Desktop Entry]\nVersion=1.0\nTerminal=false\nType=Application\nName=YouTube\n\
Exec=/usr/bin/chromium --profile-directory=Default --app-id={PWA_HASH}\n\
Icon=chrome-{PWA_HASH}-Default\nStartupWMClass=crx_{PWA_HASH}\n"
    )
}
/// Chromium itself.
const CHROMIUM: &str = "[Desktop Entry]\nName=Chromium\nExec=/usr/bin/chromium %U\n\
Icon=chromium\nType=Application\nStartupWMClass=chromium\n";
/// An entry AppImageLauncher writes for an AppImage it integrated.
const APPIMAGE: &str = "[Desktop Entry]\nName=Obsidian\n\
Exec=/home/u/Applications/Obsidian-1.6.7_a1b2c3.AppImage --no-sandbox %U\n\
Icon=appimagekit_a1b2c3_obsidian\nType=Application\nX-AppImage-Version=1.6.7\n";
/// Konsole, for the scope of a terminal.
const KONSOLE: &str = "[Desktop Entry]\nName=Konsole\nExec=konsole\nIcon=utilities-terminal\n\
Type=Application\n";
/// Firefox.
const FIREFOX: &str = "[Desktop Entry]\nName=Firefox\nExec=/usr/lib/firefox/firefox %u\n\
Icon=firefox\nType=Application\nStartupWMClass=firefox\n";

/// Entries as the dock reads them: the keys of `[Desktop Entry]` the rules use.
struct Entries(Vec<(String, Option<String>, Option<String>, bool)>);

impl Entries {
    fn new(files: &[(&str, &str)]) -> Self {
        let parsed = files
            .iter()
            .map(|(id, text)| {
                let get = |key: &str| {
                    text.lines()
                        .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
                        .map(str::to_owned)
                };
                let id = id.strip_suffix(".desktop").unwrap_or(id).to_owned();
                (
                    id,
                    get("StartupWMClass"),
                    get("Exec"),
                    get("NoDisplay").as_deref() == Some("true"),
                )
            })
            .collect();
        Self(parsed)
    }

    fn candidates(&self) -> Vec<Candidate<'_>> {
        self.0
            .iter()
            .map(|(id, wm_class, exec, no_display)| Candidate {
                id,
                wm_class: wm_class.as_deref(),
                exec: exec.as_deref(),
                no_display: *no_display,
            })
            .collect()
    }
}

/// Every entry of these tests.
fn all() -> Entries {
    Entries::new(&[
        ("com.anthropic.Claude.desktop", CLAUDE),
        ("com.heroicgameslauncher.hgl.desktop", HEROIC),
        ("com.discordapp.Discord.desktop", DISCORD),
        ("steam.desktop", STEAM),
        ("code-url-handler.desktop", CODE_URL),
        ("code.desktop", CODE),
        ("chromium.desktop", CHROMIUM),
        (&format!("chrome-{PWA_HASH}-Default.desktop"), &pwa()),
        ("appimagekit_a1b2c3-Obsidian.desktop", APPIMAGE),
        ("org.kde.konsole.desktop", KONSOLE),
        ("firefox.desktop", FIREFOX),
    ])
}

/// A fake `/proc`.
struct FakeProc {
    dir: TempDir,
}

/// A process of the fake `/proc`.
#[derive(Default)]
struct Fake<'a> {
    parent: u32,
    cgroup: &'a str,
    exe: &'a str,
    args: &'a [&'a str],
    environ: &'a [&'a str],
    flatpak: Option<&'a str>,
}

impl FakeProc {
    fn new(name: &str) -> Self {
        Self {
            dir: TempDir::new(name),
        }
    }

    fn add(&self, pid: u32, fake: &Fake) {
        let dir = self.dir.path().join(pid.to_string());
        std::fs::create_dir_all(dir.join("root")).unwrap();
        std::fs::write(
            dir.join("stat"),
            format!("{pid} (a (b) c) S {} 1 1 0 -1", fake.parent),
        )
        .unwrap();
        let cgroup = format!(
            "0::/user.slice/user-1000.slice/user@1000.service/app.slice/{}\n",
            fake.cgroup
        );
        std::fs::write(dir.join("cgroup"), cgroup).unwrap();
        let nul = |parts: &[&str]| {
            parts
                .iter()
                .flat_map(|p| [p.as_bytes(), b"\0"].concat())
                .collect::<Vec<u8>>()
        };
        std::fs::write(dir.join("cmdline"), nul(fake.args)).unwrap();
        std::fs::write(dir.join("environ"), nul(fake.environ)).unwrap();
        if !fake.exe.is_empty() {
            std::os::unix::fs::symlink(fake.exe, dir.join("exe")).unwrap();
        }
        if let Some(app) = fake.flatpak {
            std::fs::write(
                dir.join("root/.flatpak-info"),
                format!("[Application]\nname={app}\nruntime=runtime/org.freedesktop.Platform/x86_64/24.08\n"),
            )
            .unwrap();
        }
    }

    fn proc(&self) -> Proc {
        Proc::new(self.dir.path())
    }
}

/// The entry `owner` gives.
fn owner_of(
    entries: &Entries,
    keys: WindowKeys,
    process: Option<&Process>,
    path: &[PathBuf],
) -> Option<String> {
    let candidates = entries.candidates();
    owner(&keys, process, &candidates, path).map(|i| candidates[i].id.to_owned())
}

fn named<'a>(app_id: &'a str, instance: &'a str) -> WindowKeys<'a> {
    WindowKeys {
        app_id,
        instance,
        pid: None,
    }
}

#[test]
fn the_names_find_claude_steam_vs_code_and_discord() {
    let entries = all();
    let is = |app_id: &str, instance: &str, id: &str| {
        assert_eq!(
            owner_of(&entries, named(app_id, instance), None, &[]).as_deref(),
            Some(id),
            "{app_id} / {instance}"
        );
    };
    // Claude on Wayland: its desktop id. Under XWayland, Electron's class.
    is("com.anthropic.Claude", "", "com.anthropic.Claude");
    is("Claude", "claude", "com.anthropic.Claude");
    // Steam's X11 class and instance.
    is("Steam", "steam", "steam");
    // VS Code: its class, and the entry that shows rather than the URL handler.
    is("Code", "code", "code");
    is("code", "", "code");
    // Discord's Flatpak, by `StartupWMClass` without a process.
    is("discord", "discord", "com.discordapp.Discord");
    // Heroic by its `StartupWMClass`, whatever the case.
    is("Heroic", "heroic", "com.heroicgameslauncher.hgl");
    // A web app: its X11 instance (whose class is Chromium's), its Wayland app_id.
    let pwa = format!("chrome-{PWA_HASH}-Default");
    is("Chromium", &format!("crx_{PWA_HASH}"), &pwa);
    is(&pwa, "", &pwa);
    is("chromium", "chromium", "chromium");
    // A short name and a reverse-DNS one (lot D-21d).
    is("konsole", "", "org.kde.konsole");
    // Nothing.
    assert_eq!(
        owner_of(&entries, named("Electron", "electron"), None, &[]),
        None
    );
    assert_eq!(owner_of(&entries, named("", ""), None, &[]), None);
}

#[test]
fn each_packaging_of_claude_desktop_is_found() {
    // The 1.19367 packaging: `claude-desktop.desktop`, a class that is not the window's under
    // XWayland. The scope the dock started it in names it.
    let entries = Entries::new(&[
        ("claude-desktop.desktop", CLAUDE_DESKTOP),
        ("org.kde.konsole.desktop", KONSOLE),
    ]);
    assert_eq!(
        owner_of(&entries, named("claude-desktop", ""), None, &[]).as_deref(),
        Some("claude-desktop")
    );
    let fake = FakeProc::new("claude-scope");
    // The launcher script, then Electron renamed `claude`, which it started without `exec`.
    let scope = r"app-sherlockos-claude\x2ddesktop-1a2b3c4d.scope";
    fake.add(
        100,
        &Fake {
            cgroup: "app.slice",
            ..Fake::default()
        },
    );
    fake.add(
        200,
        &Fake {
            parent: 100,
            cgroup: scope,
            exe: "/usr/bin/bash",
            args: &["/bin/bash", "/usr/bin/claude-desktop"],
            ..Fake::default()
        },
    );
    fake.add(
        300,
        &Fake {
            parent: 200,
            cgroup: scope,
            exe: "/usr/lib/claude-desktop-bin/claude",
            args: &[
                "/usr/lib/claude-desktop-bin/claude",
                "--enable-features=UseOzonePlatform",
            ],
            ..Fake::default()
        },
    );
    let process = fake.proc().process(300);
    assert_eq!(process.scope.as_deref(), Some("claude-desktop"));
    assert_eq!(
        owner_of(&entries, named("Claude", "claude"), Some(&process), &[]).as_deref(),
        Some("claude-desktop")
    );
    // The 1.14271 packaging, `claude.desktop`: its class.
    let entries = Entries::new(&[("claude.desktop", CLAUDE_OLD)]);
    assert_eq!(
        owner_of(&entries, named("Claude", "claude"), None, &[]).as_deref(),
        Some("claude")
    );
}

#[test]
fn a_flatpak_is_found_by_its_sandbox() {
    let fake = FakeProc::new("flatpak");
    // Heroic in its sandbox, `.flatpak-info` in its root; a window with an `app_id` of its own.
    fake.add(
        400,
        &Fake {
            parent: 1,
            cgroup: "app-flatpak-com.heroicgameslauncher.hgl-12345.scope",
            exe: "/app/bin/heroic/heroic",
            args: &["/app/bin/heroic/heroic", "--ozone-platform-hint=auto"],
            flatpak: Some("com.heroicgameslauncher.hgl"),
            ..Fake::default()
        },
    );
    let process = fake.proc().process(400);
    assert_eq!(
        process.flatpak.as_deref(),
        Some("com.heroicgameslauncher.hgl")
    );
    // An AUR Heroic installed too: the sandbox says which of the two the window is.
    let entries = Entries::new(&[
        (
            "heroic.desktop",
            "[Desktop Entry]\nName=Heroic\nExec=/opt/Heroic/heroic %U\nType=Application\n",
        ),
        ("com.heroicgameslauncher.hgl.desktop", HEROIC),
    ]);
    let keys = WindowKeys {
        pid: Some(400),
        ..named("heroic", "heroic")
    };
    assert_eq!(
        owner_of(&entries, keys, Some(&process), &[]).as_deref(),
        Some("com.heroicgameslauncher.hgl")
    );
    // A name no entry has: the sandbox's main entry.
    let keys = WindowKeys {
        pid: Some(400),
        ..named("Electron", "")
    };
    assert_eq!(
        owner_of(&entries, keys, Some(&process), &[]).as_deref(),
        Some("com.heroicgameslauncher.hgl")
    );
    // Without `.flatpak-info` (unreadable root), the cgroup.
    fake.add(
        401,
        &Fake {
            parent: 1,
            cgroup: "app-flatpak-com.discordapp.Discord-777.scope",
            ..Fake::default()
        },
    );
    assert_eq!(
        fake.proc().process(401).flatpak.as_deref(),
        Some("com.discordapp.Discord")
    );
}

#[test]
fn a_snap_is_found_by_its_cgroup() {
    assert_eq!(
        snap("snap.firefox.firefox-3a1d7d4e-8f2b-4c6a-9e0f-1b2c3d4e5f60.scope"),
        Some((String::from("firefox"), String::from("firefox")))
    );
    assert_eq!(
        snap("snap.code.code.2b3c4d5e-6f70-4182-93a4-b5c6d7e8f901.scope"),
        Some((String::from("code"), String::from("code")))
    );
    assert_eq!(snap("app-flatpak-a.b-1.scope"), None);
    let entries = Entries::new(&[
        ("firefox.desktop", FIREFOX),
        (
            "firefox_firefox.desktop",
            "[Desktop Entry]\nName=Firefox\nExec=env BAMF_DESKTOP_FILE_HINT=/var/lib/snapd/desktop/applications/firefox_firefox.desktop /snap/bin/firefox %u\nType=Application\n",
        ),
    ]);
    let process = Process {
        pid: 9,
        snap: Some((String::from("firefox"), String::from("firefox"))),
        ..Process::default()
    };
    let keys = WindowKeys {
        pid: Some(9),
        ..named("firefox", "")
    };
    assert_eq!(
        owner_of(&entries, keys, Some(&process), &[]).as_deref(),
        Some("firefox_firefox")
    );
}

#[test]
fn a_program_started_from_a_terminal_is_not_the_terminal() {
    let entries = all();
    let fake = FakeProc::new("terminal");
    let scope = "app-sherlockos-org.kde.konsole-0000beef.scope";
    fake.add(
        10,
        &Fake {
            cgroup: "app.slice",
            ..Fake::default()
        },
    );
    fake.add(
        11,
        &Fake {
            parent: 10,
            cgroup: scope,
            exe: "/usr/bin/konsole",
            args: &["konsole"],
            ..Fake::default()
        },
    );
    fake.add(
        12,
        &Fake {
            parent: 11,
            cgroup: scope,
            exe: "/usr/bin/zsh",
            args: &["/bin/zsh"],
            ..Fake::default()
        },
    );
    fake.add(
        13,
        &Fake {
            parent: 12,
            cgroup: scope,
            exe: "/usr/local/bin/mystery",
            args: &["mystery"],
            ..Fake::default()
        },
    );
    let proc = fake.proc();
    // Konsole is the scope's own; a program its shell started is not.
    assert_eq!(proc.process(11).scope.as_deref(), Some("org.kde.konsole"));
    assert_eq!(proc.process(13).scope, None);
    let keys = WindowKeys {
        pid: Some(13),
        ..named("mystery", "")
    };
    assert_eq!(owner_of(&entries, keys, Some(&proc.process(13)), &[]), None);
}

#[test]
fn an_appimage_and_a_program_are_found_by_their_file() {
    let entries = all();
    let fake = FakeProc::new("appimage");
    // The AppImage's program runs from its mount; its environment names the AppImage.
    fake.add(
        20,
        &Fake {
            parent: 1,
            cgroup: "app.slice",
            exe: "/tmp/.mount_ObsidiXyZ/obsidian",
            args: &["/tmp/.mount_ObsidiXyZ/obsidian"],
            environ: &[
                "HOME=/home/u",
                "APPIMAGE=/home/u/Applications/Obsidian-1.6.7_a1b2c3.AppImage",
            ],
            ..Fake::default()
        },
    );
    let process = fake.proc().process(20);
    let keys = WindowKeys {
        pid: Some(20),
        ..named("obsidian", "obsidian")
    };
    assert_eq!(
        owner_of(&entries, keys, Some(&process), &[]).as_deref(),
        Some("appimagekit_a1b2c3-Obsidian")
    );
    // Firefox under a name of its own: its program's path is the entry's.
    fake.add(
        21,
        &Fake {
            parent: 1,
            cgroup: "app.slice",
            exe: "/usr/lib/firefox/firefox",
            args: &["/usr/lib/firefox/firefox"],
            ..Fake::default()
        },
    );
    let keys = WindowKeys {
        pid: Some(21),
        ..named("Navigator", "")
    };
    assert_eq!(
        owner_of(&entries, keys, Some(&fake.proc().process(21)), &[]).as_deref(),
        Some("firefox")
    );
    // A program by its name in `PATH`, a link to a file of another name.
    let bin = TempDir::new("identity-path");
    bin.write("real/actual", "#!/bin/sh\n");
    std::fs::create_dir_all(bin.path().join("bin")).unwrap();
    std::os::unix::fs::symlink(bin.path().join("real/actual"), bin.path().join("bin/toolx"))
        .unwrap();
    let entries = Entries::new(&[
        ("steam.desktop", STEAM),
        (
            "tool.desktop",
            "[Desktop Entry]\nName=Tool\nExec=toolx --x\nType=Application\n",
        ),
    ]);
    let actual = bin.path().join("real/actual");
    let actual = actual.to_str().unwrap();
    fake.add(
        22,
        &Fake {
            parent: 1,
            cgroup: "app.slice",
            exe: actual,
            args: &[actual],
            ..Fake::default()
        },
    );
    let keys = WindowKeys {
        pid: Some(22),
        ..named("main", "")
    };
    let path = [bin.path().join("bin")];
    assert_eq!(
        owner_of(&entries, keys, Some(&fake.proc().process(22)), &path).as_deref(),
        Some("tool")
    );
    assert_eq!(
        owner_of(&entries, keys, Some(&fake.proc().process(22)), &[]),
        None,
        "not by its name"
    );
    // An interpreter's name says nothing: a Python window is the script's.
    let entries = Entries::new(&[
        (
            "python.desktop",
            "[Desktop Entry]\nName=Python\nExec=python3\nType=Application\n",
        ),
        (
            "picker.desktop",
            "[Desktop Entry]\nName=Picker\nExec=picker\nType=Application\n",
        ),
    ]);
    fake.add(
        23,
        &Fake {
            parent: 1,
            cgroup: "app.slice",
            exe: "/usr/bin/python3.13",
            args: &["/usr/bin/python3", "/usr/bin/picker"],
            ..Fake::default()
        },
    );
    let keys = WindowKeys {
        pid: Some(23),
        ..named("tk", "")
    };
    assert_eq!(
        owner_of(&entries, keys, Some(&fake.proc().process(23)), &[]).as_deref(),
        Some("picker")
    );
}

#[test]
fn electron_class_names_the_window() {
    let entries = Entries::new(&[(
        "slack.desktop",
        "[Desktop Entry]\nName=Slack\nExec=/usr/bin/slack -s %U\nType=Application\nStartupWMClass=Slack\n",
    )]);
    let process = Process {
        pid: 5,
        exe: Some(PathBuf::from("/usr/lib/electron33/electron")),
        args: vec![
            String::from("electron33"),
            String::from("--class=Slack"),
            String::from("/usr/lib/slack/app.asar"),
        ],
        ..Process::default()
    };
    let keys = WindowKeys {
        pid: Some(5),
        ..named("electron", "")
    };
    assert_eq!(
        owner_of(&entries, keys, Some(&process), &[]).as_deref(),
        Some("slack")
    );
    assert_eq!(
        electron_class(&[
            String::from("x"),
            String::from("--class"),
            String::from("A")
        ]),
        Some("A")
    );
}

#[test]
fn the_scope_names_are_read_back() {
    assert_eq!(
        scope_id(r"app-sherlockos-code\x2doss-0badf00d.scope").as_deref(),
        Some("code-oss")
    );
    assert_eq!(
        scope_id("app-sherlockos-org.kde.konsole-12345678.scope").as_deref(),
        Some("org.kde.konsole")
    );
    assert_eq!(scope_id("app-gnome-firefox-123.scope"), None);
    assert_eq!(scope_id("app-sherlockos-x-notahex.scope"), None);
    // The scope `launch::unit` names reads back to its id.
    let unit = crate::launch::unit("my-app_2.0", 0xdead_beef);
    assert_eq!(
        scope_id(&format!("{unit}.scope")).as_deref(),
        Some("my-app_2.0")
    );
}

#[test]
fn the_resolver_remembers_and_forgets() {
    let entries = all();
    let candidates = entries.candidates();
    let mut resolver = Resolver::new(Proc::new("/nonexistent-proc"), Vec::new());
    let keys = named("Steam", "steam");
    assert_eq!(
        resolver.resolve(&keys, &candidates).as_deref(),
        Some("steam")
    );
    // Remembered: asked again without the entries, the same answer.
    assert_eq!(resolver.resolve(&keys, &[]).as_deref(), Some("steam"));
    resolver.forget();
    assert_eq!(resolver.resolve(&keys, &[]), None);
}

#[test]
fn a_window_without_entry_gets_one() {
    let process = Process {
        pid: 30,
        exe: Some(PathBuf::from("/tmp/.mount_Toolxx/tool")),
        args: vec![
            String::from("/tmp/.mount_Toolxx/tool"),
            String::from("--flag"),
            String::from("a b%"),
        ],
        appimage: Some(PathBuf::from("/home/u/Tool \"v2\".AppImage")),
        ..Process::default()
    };
    let text = entry_for_window("Tool", "tool-class", Some("tool"), &process).expect("entry");
    assert_eq!(
        text,
        "[Desktop Entry]\nType=Application\nName=Tool\n\
Exec=\"/home/u/Tool \\\"v2\\\".AppImage\" --flag \"a b%%\"\nIcon=tool\nStartupWMClass=tool-class\n\
NoDisplay=true\nX-SherlockOS-Pinned=true\n"
    );
    // Read back, the same command.
    let entry =
        crate::entry::parse("x.desktop", Path::new("x.desktop"), &text, &[]).expect("parsed");
    let (program, args) = entry.command(&[]).expect("command");
    assert_eq!(program, "/home/u/Tool \"v2\".AppImage");
    assert_eq!(args, ["--flag", "a b%"]);
    // And its window is its own.
    let candidates = [Candidate {
        id: "sherlockos-pinned-tool",
        wm_class: Some("tool-class"),
        exec: Some(&entry.exec),
        no_display: true,
    }];
    assert_eq!(
        owner(&named("tool-class", ""), None, &candidates, &[]),
        Some(0)
    );
    assert_eq!(pinned_id("Mon Outil 2!"), "sherlockos-pinned-mon-outil-2");
    assert_eq!(pinned_id("¡¡"), "sherlockos-pinned-app");
    assert_eq!(entry_for_window("X", "", None, &Process::default()), None);
}

#[test]
fn the_program_of_an_exec_line() {
    assert_eq!(
        exec_program("env A=1 B=2 /usr/bin/app %U").as_deref(),
        Some("/usr/bin/app")
    );
    assert_eq!(
        exec_program("sherlockos-gpu-run steam %U").as_deref(),
        Some("steam")
    );
    assert_eq!(
        exec_program("\"/opt/My App/app\" --x").as_deref(),
        Some("/opt/My App/app")
    );
    assert_eq!(exec_program(""), None);
}
