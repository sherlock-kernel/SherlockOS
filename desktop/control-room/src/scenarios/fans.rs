//! « Ventilateurs » (lot Q-242) with a folder standing for `/sys/class/hwmon` (an ASUS laptop's
//! `asus` chip with two fans, a chip without any, the custom curve chip) and a stand-in for
//! `asusctl`: the page is hidden until something is found, then in the sidebar; a mode chosen
//! reaches `asusctl profile set`. Captures: `fans-<size>-<theme>`, `fans-en-wide-light`.

use super::*;
use crate::fans::{self, Msg, Roots};

/// A stand-in that logs its arguments in `<name>.log` and answers the lines of `answers`
/// (`arguments=answer`, the answer ending the line with `|` for a new line).
fn stand_in(path: &Path, answers: &[(&str, &str)]) {
    use std::os::unix::fs::PermissionsExt;
    let mut cases = String::new();
    for (asked, said) in answers {
        cases.push_str(&format!("  '{asked}') printf '{said}' ;;\n"));
    }
    let script = format!(
        "#!/bin/sh\nprintf '%s\\n' \"$*\" >>'{0}.log'\n[ -f '{0}.code' ] && exit \"$(cat '{0}.code')\"\ncase \"$*\" in\n{cases}esac\nexit 0\n",
        path.display()
    );
    fs::write(path, script).expect("stand-in");
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("executable");
}

fn chip(hwmon: &Path, name: &str, files: &[(&str, &str)]) {
    let dir = hwmon.join(name);
    fs::create_dir_all(&dir).expect("chip");
    for (file, text) in files {
        fs::write(dir.join(file), text).expect("sensor");
    }
}

fn sidebar_pages(app: &App) -> Vec<Page> {
    app.sections().into_iter().flat_map(|(_, p)| p).collect()
}

fn read_into(app: &mut App) {
    let task = app.fans.update(Msg::Tick).map(Message::Fans);
    super::users::drain(app, task);
}

#[test]
fn the_fan_page_shows_only_with_a_fan_or_a_mode_and_sets_the_mode() {
    let (tmp, mut app) = bench("fans", Vec::new());
    let hwmon = tmp.0.join("hwmon");
    let bin = tmp.0.join("bin");
    fs::create_dir_all(&bin).expect("bin");
    let asusctl = bin.join("asusctl");
    app.fans.roots = Roots {
        hwmon: hwmon.clone(),
        asusctl: bin.join("none").into_os_string(),
    };

    // A machine without fans in its sensors and without asusd: not in the sidebar, nothing
    // found by the search, and the page says so when opened by its name.
    chip(
        &hwmon,
        "hwmon0",
        &[("name", "acpitz\n"), ("temp1_input", "41000\n")],
    );
    read_into(&mut app);
    assert!(!app.fans.found());
    let without: Vec<Page> = Page::ALL
        .into_iter()
        .filter(|page| !matches!(page, Page::KeyLight | Page::Fans))
        .collect();
    assert_eq!(sidebar_pages(&app), without);
    let _ = app.update(Message::Search(String::from("ventilateur")));
    assert!(app.hits.iter().all(|h| h.setting.page() != Page::Fans));
    let _ = app.update(Message::Search(String::new()));
    let _ = app.update(Message::Go(Page::Fans));
    app.settle();
    {
        let mut ui = simulator(&app, SIZES[0].0);
        ui.find(t::FANS_NONE.get()).expect("nothing found said");
    }
    let _ = app.update(Message::Go(Page::Displays));

    // What an ASUS G713IM shows: the `asus` chip with two fans, the custom curve chip with
    // none of the fans' files.
    chip(
        &hwmon,
        "hwmon6",
        &[
            ("name", "asus\n"),
            ("fan1_input", "2300\n"),
            ("fan1_label", "cpu_fan\n"),
            ("fan2_input", "2500\n"),
            ("fan2_label", "gpu_fan\n"),
            ("pwm1_enable", "2\n"),
        ],
    );
    chip(
        &hwmon,
        "hwmon7",
        &[("name", "asus_custom_fan_curve\n"), ("pwm1_enable", "1\n")],
    );
    let found = fans::fans(&hwmon);
    assert_eq!(found.len(), 2);
    assert_eq!((found[0].label.as_str(), found[0].rpm), ("cpu_fan", 2300));
    assert_eq!((found[1].number, found[1].rpm), (2, 2500));

    // asusd answers.
    stand_in(
        &asusctl,
        &[
            ("profile list", "Quiet\\nBalanced\\nPerformance\\n"),
            ("profile get", "Active profile: Balanced\\n"),
        ],
    );
    app.fans.roots.asusctl = asusctl.clone().into_os_string();
    read_into(&mut app);
    assert!(app.fans.found());
    let read = app.fans.read.clone().expect("read");
    assert_eq!(read.modes, ["Quiet", "Balanced", "Performance"]);
    assert_eq!(read.active, Some(1));
    let all_but_light: Vec<Page> = Page::ALL
        .into_iter()
        .filter(|page| *page != Page::KeyLight)
        .collect();
    assert_eq!(
        sidebar_pages(&app),
        all_but_light,
        "the page is in the sidebar"
    );

    // The page, then a mode: asusctl is asked for it, and only for it.
    let _ = app.update(Message::Go(Page::Fans));
    app.settle();
    {
        let mut ui = simulator(&app, SIZES[0].0);
        ui.find(t::fan_rpm(2300)).expect("the first fan's speed");
        ui.find(t::FAN_CPU.get()).expect("the processor fan");
        ui.find(t::FAN_GPU.get()).expect("the graphics fan");
        ui.find(t::FAN_QUIET.get()).expect("the modes");
    }
    let task = app.fans.update(Msg::Mode(0)).map(Message::Fans);
    super::users::drain(&mut app, task);
    let asked = fs::read_to_string(bin.join("asusctl.log")).expect("asusctl ran");
    assert!(asked.contains("profile set Quiet\n"), "{asked}");
    assert!(!asked.contains("profile set Performance"), "{asked}");
    assert!(!app.fans.refused);

    // A refusal is said, and the mode shown goes back to the firmware's.
    fs::write(bin.join("asusctl.code"), "1").expect("code");
    let task = app.fans.update(Msg::Mode(2)).map(Message::Fans);
    super::users::drain(&mut app, task);
    assert!(app.fans.refused);
    assert_eq!(app.fans.read.as_ref().expect("read").active, Some(0));
    app.settle();
    {
        let mut ui = simulator(&app, SIZES[0].0);
        ui.find(t::FAN_REFUSED.get()).expect("the refusal said");
    }
    let _ = fs::remove_file(bin.join("asusctl.code"));
    // The next change, taken, clears it.
    let task = app.fans.update(Msg::Mode(1)).map(Message::Fans);
    super::users::drain(&mut app, task);
    assert!(!app.fans.refused);

    // Fans without asusd (a desktop): the speeds, no mode to choose.
    app.fans.roots.asusctl = bin.join("none").into_os_string();
    read_into(&mut app);
    let read = app.fans.read.clone().expect("read");
    assert!(read.modes.is_empty() && read.fans.len() == 2);
    stand_in(
        &asusctl,
        &[
            ("profile list", "Quiet\\nBalanced\\nPerformance\\n"),
            ("profile get", "Active profile: Balanced\\n"),
        ],
    );
    app.fans.roots.asusctl = asusctl.into_os_string();
    read_into(&mut app);

    for (which, theme_name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        let _theme = in_theme(which);
        app.settle();
        for &(size, size_name) in &SIZES {
            let path = capture(&app, &format!("fans-{size_name}-{theme_name}"), size);
            assert!(path.exists(), "{}", path.display());
        }
    }
    use sherlock_ui::i18n::{Language, set_thread_language};
    let _theme = in_theme(Theme::Light);
    set_thread_language(Some(Language::English));
    capture(&app, "fans-en-wide-light", SIZES[0].0);
    set_thread_language(None);
}
