//! The catalog against fixtures in the shapes of Arch's and Flathub's AppStream data, a
//! malicious catalog and one of our metainfo files.

// Test module: clippy allows unwrap and expect there, as in unit tests.
#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};

    use app_catalog::{
        Block, Bounds, CatalogError, CatalogFile, Collection, Component, Inline, Source, Style,
        arch_catalogs, flathub_system_catalog, flathub_user_catalog, metainfo_dir,
        parse_collection, read_catalog, read_metainfo,
    };

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name)
    }

    fn temp_dir(name: &str) -> PathBuf {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("app-catalog-{name}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn gzip(xml: &[u8], to: &Path) {
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        let mut encoder = flate2::write::GzEncoder::new(
            std::fs::File::create(to).unwrap(),
            flate2::Compression::default(),
        );
        encoder.write_all(xml).unwrap();
        encoder.finish().unwrap();
    }

    fn parse(xml: &str, source: &Source, bounds: &Bounds, locale: &str) -> Collection {
        parse_collection(
            xml.as_bytes(),
            source,
            Some(Path::new("/icons")),
            bounds,
            locale,
        )
        .unwrap()
    }

    fn fixture_collection(name: &str, source: &Source, locale: &str) -> Collection {
        parse(
            &std::fs::read_to_string(fixture(name)).unwrap(),
            source,
            &Bounds::default(),
            locale,
        )
    }

    fn arch() -> Source {
        Source::Arch {
            repo: "extra".to_owned(),
        }
    }

    fn find<'a>(collection: &'a Collection, id: &str) -> &'a Component {
        collection.components.iter().find(|c| c.id == id).unwrap()
    }

    fn plain(text: &str) -> Inline {
        Inline {
            style: Style::Plain,
            text: text.to_owned(),
        }
    }

    fn styled(style: Style, text: &str) -> Inline {
        Inline {
            style,
            text: text.to_owned(),
        }
    }

    /// `count` applications, each `fill` repeated in its summary.
    fn many(count: usize, fill: &str) -> String {
        let mut xml = String::from("<components>");
        for n in 0..count {
            xml += &format!(
                "<component type=\"desktop-application\"><id>org.example.App{n}</id><name>App {n}</name><summary>{fill}</summary></component>"
            );
        }
        xml + "</components>"
    }

    #[test]
    fn arch_keeps_its_applications_in_french() {
        let collection = fixture_collection("arch-extra.xml", &arch(), "fr_FR.UTF-8");
        let ids: Vec<&str> = collection
            .components
            .iter()
            .map(|c| c.id.as_str())
            .collect();
        // The command, the add-on, the font and the `merge` are left out; the legacy `desktop` stays.
        assert_eq!(ids, ["org.gimp.GIMP", "org.kde.krita", "acme.desktop"]);
        assert_eq!(collection.skipped, 4);
        assert!(!collection.truncated);

        let gimp = find(&collection, "org.gimp.GIMP");
        assert_eq!(gimp.name, "Éditeur d’image GIMP");
        assert_eq!(gimp.summary, "Création et retouche d’images de haut niveau");
        assert_eq!(
            gimp.description,
            [
                Block::Paragraph(vec![plain(
                    "GIMP est l’acronyme de GNU Image Manipulation Program."
                )]),
                Block::List {
                    ordered: true,
                    items: vec![
                        vec![plain("Peindre")],
                        vec![
                            plain("Retoucher avec "),
                            styled(Style::Code, "gimp --batch")
                        ],
                    ],
                },
            ]
        );
        assert_eq!(gimp.keywords, ["GIMP", "retouche"]);
        assert_eq!(gimp.pkgname.as_deref(), Some("gimp"));
        assert_eq!(gimp.bundle, None);
        assert_eq!(gimp.desktop_id.as_deref(), Some("gimp.desktop"));
        assert_eq!(gimp.stock_icon.as_deref(), Some("gimp"));
        let icons: Vec<&Path> = gimp.icons.iter().map(|i| i.path.as_path()).collect();
        assert_eq!(
            icons,
            [
                Path::new("/icons/48x48/gimp_gimp.jxl"),
                Path::new("/icons/64x64/gimp_gimp.jxl"),
                Path::new("/icons/128x128/gimp_gimp.jxl"),
            ]
        );
        assert_eq!(
            gimp.categories,
            ["Graphics", "2DGraphics", "RasterGraphics"]
        );
        assert_eq!(gimp.license.as_deref(), Some("GPL-3.0+ AND LGPL-3.0+"));
        assert!(!gimp.proprietary);
        assert_eq!(gimp.developer.as_deref(), Some("The GIMP team"));
        assert_eq!(gimp.homepage.as_deref(), Some("https://www.gimp.org/"));
        // Its screenshot is on gimp.org, not on Flathub's mirror.
        assert!(gimp.screenshots.is_empty());
        assert!(!gimp.verified);
        assert_eq!(gimp.source, arch());

        assert_eq!(
            find(&collection, "org.kde.krita").developer.as_deref(),
            Some("Krita Foundation")
        );
        assert_eq!(
            find(&collection, "acme.desktop").desktop_id.as_deref(),
            Some("acme.desktop")
        );
    }

    #[test]
    fn the_locale_picks_the_closest_translation() {
        let gimp = |locale| {
            let collection = fixture_collection("arch-extra.xml", &arch(), locale);
            let gimp = find(&collection, "org.gimp.GIMP").clone();
            (gimp.name, gimp.keywords, gimp.description.len())
        };
        assert_eq!(gimp("fr_CA.UTF-8").0, "Éditeur d’images GIMP");
        assert_eq!(gimp("fr_BE.UTF-8@euro").0, "Éditeur d’image GIMP");
        let english = gimp("en_US.UTF-8");
        assert_eq!(english.0, "GNU Image Manipulation Program");
        assert_eq!(english.1, ["GIMP", "photo"]);
        assert_eq!(english.2, 2);
        assert_eq!(gimp("C").0, "GNU Image Manipulation Program");
        let collection = fixture_collection("arch-extra.xml", &arch(), "en");
        assert_eq!(
            find(&collection, "org.gimp.GIMP").description[1],
            Block::List {
                ordered: false,
                items: vec![
                    vec![plain("A paint program")],
                    vec![
                        plain("An "),
                        styled(Style::Emphasis, "expert "),
                        plain("photo retouching program")
                    ],
                ],
            }
        );
    }

    #[test]
    fn flathub_keeps_its_applications_bundles_and_marks() {
        let collection = fixture_collection("flathub.xml", &Source::Flathub, "fr_FR.UTF-8");
        let ids: Vec<&str> = collection
            .components
            .iter()
            .map(|c| c.id.as_str())
            .collect();
        assert_eq!(
            ids,
            ["org.gimp.GIMP", "com.spotify.Client", "org.example.Retired"]
        );
        // The runtime, the add-on, the font and the one without a name.
        assert_eq!(collection.skipped, 4);

        let gimp = find(&collection, "org.gimp.GIMP");
        assert_eq!(gimp.name, "Éditeur d’image GIMP");
        assert_eq!(gimp.summary, "High-end image creation and manipulation");
        assert_eq!(
            gimp.bundle.as_deref(),
            Some("app/org.gimp.GIMP/x86_64/stable")
        );
        assert_eq!(gimp.pkgname, None);
        assert!(gimp.verified);
        assert!(!gimp.proprietary);
        // The remote icon is not kept: nothing is fetched to draw a list.
        let icons: Vec<(u32, u32, &Path)> = gimp
            .icons
            .iter()
            .map(|i| (i.width, i.scale, i.path.as_path()))
            .collect();
        assert_eq!(
            icons,
            [
                (64, 1, Path::new("/icons/64x64/org.gimp.GIMP.png")),
                (64, 2, Path::new("/icons/64x64@2/org.gimp.GIMP.png")),
                (128, 1, Path::new("/icons/128x128/org.gimp.GIMP.png")),
            ]
        );
        assert_eq!(gimp.screenshots.len(), 1);
        let shot = &gimp.screenshots[0];
        assert!(shot.default);
        let images: Vec<(&str, u32, bool)> = shot
            .images
            .iter()
            .map(|i| (i.url.as_str(), i.width, i.thumbnail))
            .collect();
        assert_eq!(
            images,
            [
                (
                    "https://dl.flathub.org/media/org/gimp/GIMP/800933a5/screenshots/image-1_orig.png",
                    1920,
                    false
                ),
                (
                    "https://dl.flathub.org/media/org/gimp/GIMP/800933a5/screenshots/image-1_752x423@1.png",
                    752,
                    true
                ),
            ]
        );

        let spotify = find(&collection, "com.spotify.Client");
        assert!(spotify.proprietary);
        assert!(!spotify.verified);
        assert_eq!(spotify.developer.as_deref(), Some("Spotify"));
        assert_eq!(spotify.categories, ["Audio", "Music"]);

        let retired = find(&collection, "org.example.Retired");
        assert_eq!(retired.end_of_life.as_deref(), Some("2026-05-16"));
        assert_eq!(gimp.end_of_life, None);
        // The latest release, from its timestamp or its date.
        assert_eq!(gimp.released, Some(1_790_000_000));
        assert_eq!(retired.released, Some(1_709_251_200), "2024-03-01");
        assert_eq!(spotify.released, None);
    }

    #[test]
    fn a_malicious_catalog_gives_data_only() {
        let collection = fixture_collection("malicious.xml", &arch(), "fr_FR.UTF-8");
        let tricky = find(&collection, "org.example.Tricky");
        // The DTD's entities are not expanded; the predefined ones and characters are.
        assert_eq!(tricky.name, "Tricky & é");
        assert_eq!(tricky.summary, "Looks");
        assert_eq!(
            tricky.description,
            [
                Block::Paragraph(vec![plain("Click here nowalert(\"x\").")]),
                Block::List {
                    ordered: false,
                    items: vec![
                        vec![
                            plain("One "),
                            styled(Style::Emphasis, "two "),
                            styled(Style::Code, "three "),
                            plain("four"),
                        ],
                        vec![plain("Five")],
                    ],
                },
            ]
        );
        assert_eq!(tricky.pkgname, None);
        assert_eq!(tricky.bundle, None);
        assert_eq!(tricky.desktop_id, None);
        assert_eq!(tricky.stock_icon, None);
        let icons: Vec<&Path> = tricky.icons.iter().map(|i| i.path.as_path()).collect();
        assert_eq!(icons, [Path::new("/icons/64x64/fine.png")]);
        assert_eq!(tricky.homepage, None);
        assert_eq!(tricky.categories, ["Utility"]);
        let urls: Vec<&str> = tricky
            .screenshots
            .iter()
            .flat_map(|s| s.images.iter().map(|i| i.url.as_str()))
            .collect();
        assert_eq!(urls, ["https://dl.flathub.org/media/ok.png"]);
        // Only Flathub's catalog vouches for Flathub's verification.
        assert!(!tricky.verified);
        let flathub = fixture_collection("malicious.xml", &Source::Flathub, "fr");
        assert!(find(&flathub, "org.example.Tricky").verified);
    }

    #[test]
    fn fields_are_cut_on_a_character_and_identifiers_dropped_whole() {
        let bounds = Bounds {
            max_field: 12,
            ..Bounds::default()
        };
        let xml = r#"<components><component type="desktop-application">
            <id>org.example.Long</id><name>Éééééééééé long</name>
            <url type="homepage">https://example.org/a/long/path</url></component>
            <component type="desktop-application"><id>org.ok</id><name>Fine</name></component></components>"#;
        let collection = parse(xml, &arch(), &bounds, "fr");
        // An id over the bound is not cut into another id: the application is left out.
        assert_eq!(collection.components.len(), 1);
        assert_eq!(collection.skipped, 1);
        let xml = xml.replace("org.example.Long", "org.long");
        let collection = parse(&xml, &arch(), &bounds, "fr");
        let long = find(&collection, "org.long");
        assert_eq!(long.name, "Éééééé");
        assert_eq!(long.homepage, None);
    }

    #[test]
    fn lists_stop_at_their_bound() {
        let bounds = Bounds {
            max_items: 2,
            ..Bounds::default()
        };
        let xml = r#"<component type="desktop-application"><id>org.lists</id><name>Lists</name>
            <categories><category>A</category><category>B</category><category>C</category></categories>
            <keywords><keyword>a</keyword><keyword>b</keyword><keyword>c</keyword></keywords>
            <icon type="cached" width="16" height="16">a.png</icon><icon type="cached" width="32" height="32">b.png</icon>
            <icon type="cached" width="64" height="64">c.png</icon>
            <screenshots>
              <screenshot><image>https://dl.flathub.org/media/1.png</image><image>https://dl.flathub.org/media/2.png</image><image>https://dl.flathub.org/media/3.png</image></screenshot>
              <screenshot><image>https://dl.flathub.org/media/4.png</image></screenshot>
              <screenshot><image>https://dl.flathub.org/media/5.png</image></screenshot>
            </screenshots>
            <description><p>1</p><ul><li>a</li><li>b</li><li>c</li></ul><p>3</p></description>
            </component>"#;
        let collection = parse(xml, &Source::Flathub, &bounds, "fr");
        let lists = find(&collection, "org.lists");
        assert_eq!(lists.categories, ["A", "B"]);
        assert_eq!(lists.keywords, ["a", "b"]);
        assert_eq!(lists.icons.len(), 2);
        assert_eq!(lists.screenshots.len(), 2);
        assert_eq!(lists.screenshots[0].images.len(), 2);
        assert_eq!(
            lists.description,
            [
                Block::Paragraph(vec![plain("1")]),
                Block::List {
                    ordered: false,
                    items: vec![vec![plain("a")], vec![plain("b")]]
                },
            ]
        );
    }

    #[test]
    fn a_description_stops_at_its_budget() {
        let bounds = Bounds {
            max_description: 10,
            ..Bounds::default()
        };
        let xml = r#"<component type="desktop-application"><id>org.d</id><name>D</name>
            <description><p>12345</p><p>67890 abcdef</p><p>more</p></description></component>"#;
        let collection = parse(xml, &arch(), &bounds, "fr");
        assert_eq!(
            find(&collection, "org.d").description,
            [
                Block::Paragraph(vec![plain("12345")]),
                Block::Paragraph(vec![plain("67890")])
            ]
        );
    }

    #[test]
    fn too_many_applications_are_cut_and_said() {
        let bounds = Bounds {
            max_components: 3,
            ..Bounds::default()
        };
        let collection = parse(&many(10, "x"), &arch(), &bounds, "fr");
        assert_eq!(collection.components.len(), 3);
        assert!(collection.truncated);
        let collection = parse(&many(3, "x"), &arch(), &bounds, "fr");
        assert!(!collection.truncated);
    }

    #[test]
    fn gzip_and_plain_files_are_read_within_their_sizes() {
        let dir = temp_dir("sizes");
        let xml = std::fs::read(fixture("flathub.xml")).unwrap();
        let plain_file = dir.join("appstream.xml");
        std::fs::write(&plain_file, &xml).unwrap();
        let gz_file = dir.join("appstream.xml.gz");
        gzip(&xml, &gz_file);
        let file = |path: &Path| CatalogFile {
            path: path.to_owned(),
            icon_dir: dir.join("icons"),
            source: Source::Flathub,
        };
        let whole = read_catalog(&file(&gz_file), &Bounds::default(), "fr").unwrap();
        assert_eq!(whole.components.len(), 3);
        assert_eq!(
            whole,
            read_catalog(&file(&plain_file), &Bounds::default(), "fr").unwrap()
        );

        // Exactly at the bound is whole; a byte less is cut.
        let exact = Bounds {
            max_decompressed: xml.len() as u64,
            ..Bounds::default()
        };
        assert!(
            !read_catalog(&file(&gz_file), &exact, "fr")
                .unwrap()
                .truncated
        );
        let short = Bounds {
            max_decompressed: xml.len() as u64 / 2,
            ..Bounds::default()
        };
        let cut = read_catalog(&file(&gz_file), &short, "fr").unwrap();
        assert!(cut.truncated);
        assert!(cut.components.len() < 3);
        assert!(
            read_catalog(&file(&plain_file), &short, "fr")
                .unwrap()
                .truncated
        );
        let compressed = std::fs::metadata(&gz_file).unwrap().len();
        let small = Bounds {
            max_compressed: compressed / 2,
            ..Bounds::default()
        };
        assert!(
            read_catalog(&file(&gz_file), &small, "fr")
                .unwrap()
                .truncated
        );

        // A bomb: 64 MiB of spaces in a few kilobytes stops at the bound.
        let bomb = dir.join("bomb.xml.gz");
        let mut big =
            b"<components><component type=\"desktop-application\"><id>a</id><name>".to_vec();
        big.resize(64 << 20, b' ');
        gzip(&big, &bomb);
        let bounds = Bounds {
            max_decompressed: 1 << 20,
            ..Bounds::default()
        };
        let collection = read_catalog(&file(&bomb), &bounds, "fr").unwrap();
        assert!(collection.truncated && collection.components.is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn errors_are_typed() {
        let missing = CatalogFile {
            path: PathBuf::from("/nonexistent/appstream.xml.gz"),
            icon_dir: PathBuf::new(),
            source: Source::Flathub,
        };
        assert!(matches!(
            read_catalog(&missing, &Bounds::default(), "fr"),
            Err(CatalogError::Io(_))
        ));
        let broken = parse_collection(
            &b"<components><component type=\"desktop-application\"><id>a</name></components>"[..],
            &Source::Flathub,
            None,
            &Bounds::default(),
            "fr",
        );
        assert!(matches!(broken, Err(CatalogError::Xml { .. })));
    }

    #[test]
    fn the_catalogs_are_found_under_a_root() {
        let root = temp_dir("root");
        let catalogs = arch_catalogs(&root);
        let paths: Vec<(PathBuf, PathBuf, Source)> = catalogs
            .iter()
            .map(|c| (c.path.clone(), c.icon_dir.clone(), c.source.clone()))
            .collect();
        let swcatalog = root.join("usr/share/swcatalog");
        assert_eq!(
            paths,
            ["core", "extra", "multilib"].map(|repo| (
                swcatalog.join(format!("xml/{repo}.xml.gz")),
                swcatalog.join(format!("icons/archlinux-arch-{repo}")),
                Source::Arch {
                    repo: repo.to_owned()
                },
            ))
        );
        let system = flathub_system_catalog(&root, "x86_64");
        let active = root.join("var/lib/flatpak/appstream/flathub/x86_64/active");
        assert_eq!(system.path, active.join("appstream.xml.gz"));
        assert_eq!(system.icon_dir, active.join("icons"));
        assert_eq!(system.source, Source::Flathub);
        let user = flathub_user_catalog(&root, "aarch64");
        assert_eq!(
            user.path,
            root.join(".local/share/flatpak/appstream/flathub/aarch64/active/appstream.xml.gz")
        );
        assert_eq!(metainfo_dir(&root), root.join("usr/share/metainfo"));

        // Arch's extra on the disk, two of GIMP's three icons there.
        let extra = &catalogs[1];
        gzip(
            &std::fs::read(fixture("arch-extra.xml")).unwrap(),
            &extra.path,
        );
        for size in ["48x48", "64x64"] {
            let icon = extra.icon_dir.join(size).join("gimp_gimp.jxl");
            std::fs::create_dir_all(icon.parent().unwrap()).unwrap();
            std::fs::write(icon, b"").unwrap();
        }
        let collection = read_catalog(extra, &Bounds::default(), "fr_FR.UTF-8").unwrap();
        let gimp = find(&collection, "org.gimp.GIMP");
        assert_eq!(
            gimp.icon_path(64),
            Some(extra.icon_dir.join("64x64/gimp_gimp.jxl").as_path())
        );
        assert_eq!(
            gimp.icon_path(32),
            Some(extra.icon_dir.join("48x48/gimp_gimp.jxl").as_path())
        );
        // 128x128 is named but absent: the largest there.
        assert_eq!(
            gimp.icon_path(128),
            Some(extra.icon_dir.join("64x64/gimp_gimp.jxl").as_path())
        );
        assert_eq!(find(&collection, "org.kde.krita").icon_path(64), None);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn our_metainfo_files_are_read() {
        let path = fixture("org.sherlockos.Example.metainfo.xml");
        let example = read_metainfo(&path, &Bounds::default(), "fr_FR.UTF-8")
            .unwrap()
            .unwrap();
        assert_eq!(example.id, "org.sherlockos.Example");
        assert_eq!(example.name, "Exemple");
        assert_eq!(example.summary, "Un exemple de nos programmes");
        // Translated paragraphs and keywords sit inline in a metainfo file: the untranslated ones.
        assert_eq!(
            example.description,
            [Block::Paragraph(vec![plain(
                "Shows what a metainfo file holds."
            )])]
        );
        assert_eq!(example.keywords, ["example"]);
        assert_eq!(example.source, Source::SherlockOs);
        assert_eq!(
            example.desktop_id.as_deref(),
            Some("org.sherlockos.Example.desktop")
        );
        assert_eq!(example.developer.as_deref(), Some("SherlockOS"));
        assert!(example.icons.is_empty());
        assert!(!example.verified);

        let dir = temp_dir("metainfo");
        let font = dir.join("font.metainfo.xml");
        std::fs::write(
            &font,
            r#"<component type="font"><id>f</id><name>F</name></component>"#,
        )
        .unwrap();
        assert_eq!(
            read_metainfo(&font, &Bounds::default(), "fr").unwrap(),
            None
        );
        let huge = dir.join("huge.metainfo.xml");
        let mut text = std::fs::read(&path).unwrap();
        text.resize(app_catalog::MAX_METAINFO as usize + 1, b'\n');
        std::fs::write(&huge, text).unwrap();
        assert_eq!(
            read_metainfo(&huge, &Bounds::default(), "fr").unwrap(),
            None
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
