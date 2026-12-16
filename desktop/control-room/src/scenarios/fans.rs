//! « Ventilateurs » (lot Q-242) with folders standing for `/sys/class/hwmon` and the kernel's
//! `platform_profile` (an ASUS G713IM's layout: the `asus` chip with two fans, the
//! `asus_custom_fan_curve` chip with the curve points): the page is hidden until a fan is found,
//! then in the sidebar; it shows the speeds, the profile with a way to « Énergie », and the
//! curves, and changes nothing. Captures: `fans-<size>-<theme>`, `fans-en-wide-light`.

use super::*;
use crate::fans::{self, Msg, Roots};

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

/// The points of the curve of the G713IM, as read: (temperature, pwm 0 to 255).
const CURVE: [(u32, u32); 8] = [
    (54, 45),
    (58, 61),
    (63, 76),
    (67, 91),
    (71, 107),
    (75, 140),
    (78, 150),
    (98, 255),
];

fn curve_files() -> Vec<(String, String)> {
    let mut files = vec![
        ("name".to_owned(), "asus_custom_fan_curve\n".to_owned()),
        ("pwm1_enable".to_owned(), "2\n".to_owned()),
    ];
    for (i, (temp, pwm)) in CURVE.iter().enumerate() {
        files.push((
            format!("pwm1_auto_point{}_temp", i + 1),
            format!("{temp}\n"),
        ));
        files.push((format!("pwm1_auto_point{}_pwm", i + 1), format!("{pwm}\n")));
    }
    files
}

#[test]
fn the_fan_page_shows_only_with_a_fan_and_changes_nothing() {
    let (tmp, mut app) = bench("fans", Vec::new());
    let hwmon = tmp.0.join("hwmon");
    let profile = tmp.0.join("platform_profile");
    app.fans.roots = Roots {
        hwmon: hwmon.clone(),
        platform_profile: profile.clone(),
    };

    // A machine without a fan in its sensors: not in the sidebar, nothing found by the search,
    // and the page says so when opened by its name. A profile alone does not show it.
    chip(
        &hwmon,
        "hwmon0",
        &[("name", "acpitz\n"), ("temp1_input", "41000\n")],
    );
    fs::write(&profile, "balanced\n").expect("profile");
    read_into(&mut app);
    assert!(!app.fans.found());
    let without: Vec<Page> = Page::ALL
        .into_iter()
        .filter(|page| !matches!(page, Page::KeyLight | Page::Fans | Page::Apple))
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

    // What an ASUS G713IM shows.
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
    let files = curve_files();
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    chip(&hwmon, "hwmon7", &files);
    fs::write(&profile, "performance\n").expect("profile");
    let (found, curves) = fans::chips(&hwmon);
    assert_eq!(found.len(), 2);
    assert_eq!((found[0].label.as_str(), found[0].rpm), ("cpu_fan", 2300));
    assert_eq!((found[1].number, found[1].rpm), (2, 2500));
    // The chip with the points has a curve and no fan; its points in percent, the firmware's.
    assert_eq!(curves.len(), 1);
    assert_eq!(curves[0].points[0], (54, 18));
    assert_eq!(curves[0].points[7], (98, 100));
    assert!(!curves[0].custom);

    read_into(&mut app);
    assert!(app.fans.found());
    assert_eq!(
        app.fans.read.as_ref().expect("read").profile.as_deref(),
        Some("performance")
    );
    let all_but_light: Vec<Page> = Page::ALL
        .into_iter()
        .filter(|page| !matches!(page, Page::KeyLight | Page::Apple))
        .collect();
    assert_eq!(
        sidebar_pages(&app),
        all_but_light,
        "the page is in the sidebar"
    );

    // The page: the speeds, the profile and its way to « Énergie », the curve.
    let _ = app.update(Message::Go(Page::Fans));
    app.settle();
    {
        let mut ui = simulator(&app, SIZES[0].0);
        ui.find(t::fan_rpm(2300)).expect("the first fan's speed");
        ui.find(t::FAN_CPU.get()).expect("the processor fan");
        ui.find(t::FAN_GPU.get()).expect("the graphics fan");
        ui.find(t::PROFILE_PERFORMANCE.get()).expect("the profile");
        let points: Vec<String> = curves[0]
            .points
            .iter()
            .map(|(temp, percent)| t::fan_point(*temp, *percent))
            .collect();
        ui.find(points.join("  ")).expect("the curve");
        ui.click(t::FAN_PROFILE_OPEN.get())
            .expect("the way to Energy");
        let opened: Vec<Message> = ui.into_messages().collect();
        assert!(
            opened
                .iter()
                .any(|m| matches!(m, Message::Go(Page::Energy))),
            "{opened:?}"
        );
    }
    // Nothing was written: the files are as they were.
    assert_eq!(
        fs::read_to_string(&profile).expect("profile"),
        "performance\n"
    );
    assert_eq!(
        fs::read_to_string(hwmon.join("hwmon7/pwm1_enable")).expect("enable"),
        "2\n"
    );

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
