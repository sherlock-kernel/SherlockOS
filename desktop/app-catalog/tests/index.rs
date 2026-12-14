//! The catalogs merged into applications, the installed state and the cached index (ST-02),
//! against a temporary root laid out as a system: Arch's and Flathub's fixtures, one of our
//! metainfo files, pacman's local database and Flatpak deployments.

// Test module: clippy allows unwrap and expect there, as in unit tests.
#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};

    use app_catalog::{
        App, Bounds, Component, Installation, Installed, Locations, Source, load_catalog, merge,
    };

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name)
    }

    fn temp_dir(name: &str) -> PathBuf {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "app-catalog-index-{name}-{}-{n}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn gzip(from: &Path, to: &Path) {
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        let mut encoder = flate2::write::GzEncoder::new(
            std::fs::File::create(to).unwrap(),
            flate2::Compression::default(),
        );
        encoder.write_all(&std::fs::read(from).unwrap()).unwrap();
        encoder.finish().unwrap();
    }

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// A system with Arch's `extra` and Flathub's catalogs, our metainfo file and an Arch
    /// package's (not ours), GIMP installed by pacman and Spotify in the user's installation.
    fn system(name: &str) -> Locations {
        let dir = temp_dir(name);
        let root = dir.join("root");
        let home = dir.join("home");
        gzip(
            &fixture("arch-extra.xml"),
            &root.join("usr/share/swcatalog/xml/extra.xml.gz"),
        );
        gzip(
            &fixture("flathub.xml"),
            &root.join("var/lib/flatpak/appstream/flathub/x86_64/active/appstream.xml.gz"),
        );
        let metainfo = root.join("usr/share/metainfo");
        std::fs::create_dir_all(&metainfo).unwrap();
        std::fs::copy(
            fixture("org.sherlockos.Example.metainfo.xml"),
            metainfo.join("org.sherlockos.Example.metainfo.xml"),
        )
        .unwrap();
        write(
            &metainfo.join("org.kde.krita.appdata.xml"),
            "<component type=\"desktop-application\"><id>org.kde.krita</id><name>Krita</name></component>",
        );
        let local = root.join("var/lib/pacman/local");
        write(
            &local.join("gimp-3.0.6-1/desc"),
            "%NAME%\ngimp\n\n%VERSION%\n3.0.6-1\n",
        );
        write(&local.join("ALPM_DB_VERSION"), "9\n");
        write(&local.join("bad-1-1/desc"), "%NAME%\n../etc\n");
        std::fs::create_dir_all(
            home.join(".local/share/flatpak/app/com.spotify.Client/x86_64/stable/active"),
        )
        .unwrap();
        Locations {
            root,
            home: Some(home),
            arch: "x86_64".to_owned(),
            cache: Some(dir.join("cache/sherlockos/store")),
        }
    }

    fn find<'a>(apps: &'a [App], id: &str) -> &'a App {
        apps.iter()
            .find(|app| app.offers.iter().any(|offer| offer.component.id == id))
            .unwrap()
    }

    fn component(id: &str, desktop: Option<&str>, source: Source) -> Component {
        Component {
            id: id.to_owned(),
            name: id.to_owned(),
            desktop_id: desktop.map(str::to_owned),
            source,
            ..Component::default()
        }
    }

    fn arch() -> Source {
        Source::Arch {
            repo: "extra".to_owned(),
        }
    }

    #[test]
    fn one_application_one_sheet_arch_first() {
        let catalog = load_catalog(&system("merge"), &Bounds::default(), "fr_FR.UTF-8");
        assert!(catalog.errors.is_empty(), "{:?}", catalog.errors);
        assert!(!catalog.truncated);
        let ids: Vec<&str> = catalog.apps.iter().map(App::id).collect();
        // Sorted by name; our program, Arch's three, Flathub's two others (Flathub's GIMP is on
        // Arch's sheet; the nameless one is left out by the reader).
        assert_eq!(
            ids,
            [
                "acme.desktop",
                "org.gimp.GIMP",
                "org.sherlockos.Example",
                "org.kde.krita",
                "org.example.Retired",
                "com.spotify.Client",
            ],
            "{:?}",
            catalog
                .apps
                .iter()
                .map(|app| &app.main().name)
                .collect::<Vec<_>>()
        );
        let gimp = find(&catalog.apps, "org.gimp.GIMP");
        let sources: Vec<&Source> = gimp.offers.iter().map(|o| &o.component.source).collect();
        assert_eq!(sources, [&arch(), &Source::Flathub]);
        assert_eq!(gimp.main().pkgname.as_deref(), Some("gimp"));
        assert_eq!(
            gimp.offers.iter().map(App::target).collect::<Vec<_>>(),
            [
                Some("arch:gimp".to_owned()),
                Some("flathub:org.gimp.GIMP".to_owned())
            ]
        );
        // An Arch package's metainfo file is not ours: Krita has one source.
        assert_eq!(find(&catalog.apps, "org.kde.krita").offers.len(), 1);
        let ours = find(&catalog.apps, "org.sherlockos.Example");
        assert!(ours.is_sherlockos());
        assert_eq!(App::target(&ours.offers[0]), None);
        assert!(catalog.flathub_updated.is_some());
    }

    #[test]
    fn what_is_installed_and_where() {
        let catalog = load_catalog(&system("installed"), &Bounds::default(), "C");
        let gimp = find(&catalog.apps, "org.gimp.GIMP");
        assert_eq!(gimp.offers[0].installed, Some(Installation::System));
        assert_eq!(gimp.offers[1].installed, None);
        assert_eq!(gimp.installed().map(|o| &o.component.source), Some(&arch()));
        let spotify = find(&catalog.apps, "com.spotify.Client");
        assert_eq!(spotify.offers[0].installed, Some(Installation::User));
        assert_eq!(find(&catalog.apps, "org.kde.krita").installed(), None);
        assert_eq!(
            find(&catalog.apps, "org.sherlockos.Example").offers[0].installed,
            Some(Installation::System)
        );
    }

    #[test]
    fn pacman_names_are_read_from_desc_and_checked() {
        let locations = system("pacman");
        let installed = Installed::read(&locations.root, None);
        assert_eq!(installed.packages.len(), 1);
        assert!(installed.packages.contains("gimp"));
        assert_eq!(installed.flatpak_user, None);
        // No database at all: nothing installed, no error.
        assert!(
            Installed::read(Path::new("/nonexistent"), None)
                .packages
                .is_empty()
        );
    }

    #[test]
    fn a_system_flatpak_counts_before_the_users() {
        let locations = system("flatpak");
        std::fs::create_dir_all(
            locations
                .root
                .join("var/lib/flatpak/app/com.spotify.Client/x86_64/stable/active"),
        )
        .unwrap();
        let catalog = load_catalog(&locations, &Bounds::default(), "C");
        assert_eq!(
            find(&catalog.apps, "com.spotify.Client").offers[0].installed,
            Some(Installation::System)
        );
    }

    #[test]
    fn the_index_is_cached_and_read_again_when_a_catalog_changes() {
        let locations = system("cache");
        let first = load_catalog(&locations, &Bounds::default(), "C");
        assert!(!first.from_cache);
        assert!(
            locations
                .cache
                .as_ref()
                .unwrap()
                .join("index.json")
                .is_file()
        );

        let second = load_catalog(&locations, &Bounds::default(), "C");
        assert!(second.from_cache);
        assert_eq!(second.apps, first.apps);

        // Another locale, other bounds: read again.
        assert!(!load_catalog(&locations, &Bounds::default(), "fr_FR.UTF-8").from_cache);
        let bounds = Bounds {
            max_components: 2,
            ..Bounds::default()
        };
        let cut = load_catalog(&locations, &bounds, "fr_FR.UTF-8");
        assert!(!cut.from_cache);
        assert!(cut.truncated);

        // Flathub's catalog refreshed without GIMP: Arch's sheet alone.
        let flathub = locations
            .root
            .join("var/lib/flatpak/appstream/flathub/x86_64/active/appstream.xml.gz");
        let xml = std::fs::read_to_string(fixture("flathub.xml")).unwrap();
        let start = xml
            .find("<component type=\"desktop-application\">")
            .unwrap();
        let end = xml.find("</component>").unwrap() + "</component>".len();
        let without_gimp = format!("{}{}", &xml[..start], &xml[end..]);
        let plain = locations.root.join("flathub.xml");
        std::fs::write(&plain, without_gimp).unwrap();
        gzip(&plain, &flathub);
        let refreshed = load_catalog(&locations, &Bounds::default(), "C");
        assert!(!refreshed.from_cache);
        assert_eq!(find(&refreshed.apps, "org.gimp.GIMP").offers.len(), 1);

        // The installed state is never cached: GIMP removed, the cache still read.
        std::fs::remove_dir_all(locations.root.join("var/lib/pacman/local/gimp-3.0.6-1")).unwrap();
        let removed = load_catalog(&locations, &Bounds::default(), "C");
        assert!(removed.from_cache);
        assert_eq!(find(&removed.apps, "org.gimp.GIMP").installed(), None);
    }

    #[test]
    fn a_broken_index_is_rebuilt() {
        let locations = system("broken");
        let cache = locations.cache.clone().unwrap();
        std::fs::create_dir_all(&cache).unwrap();
        std::fs::write(cache.join("index.json"), "{ not json").unwrap();
        let catalog = load_catalog(&locations, &Bounds::default(), "C");
        assert!(!catalog.from_cache);
        assert_eq!(catalog.apps.len(), 6);
        assert!(load_catalog(&locations, &Bounds::default(), "C").from_cache);
        // Without a cache folder: read at each load.
        let uncached = Locations {
            cache: None,
            ..locations
        };
        assert!(!load_catalog(&uncached, &Bounds::default(), "C").from_cache);
    }

    #[test]
    fn missing_catalogs_are_not_errors_broken_ones_are() {
        let dir = temp_dir("missing");
        let locations = Locations {
            root: dir.join("root"),
            home: None,
            arch: "x86_64".to_owned(),
            cache: None,
        };
        let empty = load_catalog(&locations, &Bounds::default(), "C");
        assert!(empty.apps.is_empty());
        assert!(empty.errors.is_empty());
        assert_eq!(empty.flathub_updated, None);
        write(
            &locations.root.join("usr/share/swcatalog/xml/core.xml.gz"),
            "<components><component",
        );
        let broken = load_catalog(&locations, &Bounds::default(), "C");
        assert_eq!(broken.errors.len(), 1, "{:?}", broken.errors);
        assert!(broken.errors[0].contains("core.xml.gz"));
    }

    #[test]
    fn merged_by_id_then_by_desktop_id() {
        let apps = merge([
            component("krita.desktop", Some("krita.desktop"), arch()),
            component("org.kde.Krita", Some("krita.desktop"), Source::Flathub),
            component("org.example.Other", Some("other.desktop"), arch()),
            component("org.example.Other", None, arch()),
        ]);
        // Arch's legacy id joins Flathub's by the desktop id; the id is compared in lower case;
        // a second offer of the same source is left out.
        assert_eq!(apps.len(), 2, "{apps:#?}");
        let krita = apps.iter().find(|app| app.id() == "krita.desktop").unwrap();
        let ids: Vec<&str> = krita
            .offers
            .iter()
            .map(|o| o.component.id.as_str())
            .collect();
        assert_eq!(ids, ["krita.desktop", "org.kde.Krita"]);
        let other = apps
            .iter()
            .find(|app| app.id() == "org.example.Other")
            .unwrap();
        assert_eq!(other.offers.len(), 1);
        assert_eq!(other.main().desktop_id.as_deref(), Some("other.desktop"));
    }

    #[test]
    fn our_program_comes_first_on_its_sheet() {
        let apps = merge([
            component("org.sherlockos.Evidence", None, Source::Flathub),
            component("org.sherlockos.Evidence", None, Source::SherlockOs),
        ]);
        assert_eq!(apps.len(), 1);
        assert!(apps[0].is_sherlockos());
        assert_eq!(apps[0].main().source, Source::SherlockOs);
        assert_eq!(apps[0].offer(&arch()), None);
        assert!(apps[0].offer(&Source::Flathub).is_some());
    }
}
