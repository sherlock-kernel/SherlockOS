//! The probe of the other systems of a disk (lot S-41a) on disk images made here, as Pop!_OS,
//! Ubuntu and Fedora lay their disks out: a GPT table written by `sfdisk` in a sparse file, each
//! partition a file system made by its own tool (`mkfs.ext4 -d`, `mkfs.btrfs --rootdir`,
//! `cryptsetup luksFormat`, `mkswap`, `mkfs.fat`). Nothing is mounted: the probe's reader stands
//! in for `mount -o ro` with the file systems' own readers (`debugfs rdump`, `btrfs restore`), and
//! for an EFI partition with the folder its files were laid out in (FAT has no such reader here).
//! The sizes and states come from the same tools as on a machine (`dumpe2fs`, `resize2fs -P`,
//! `btrfs inspect-internal dump-super`, `blkid`).
//!
//! A tool missing skips the test, saying so; `INSTALL_ENGINE_IMAGE_TESTS=required` (the CI) fails
//! it instead.

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};

    use install_engine::disks::{self, Disk};
    use install_engine::others::{self, Layout, LoaderKind, State};
    use install_engine::probe;

    const MIB: u64 = 1 << 20;
    const GIB: u64 = 1 << 30;

    const EFI: &str = "C12A7328-F81F-11D2-BA4B-00A0C93EC93B";
    const LINUX: &str = "0FC63DAF-8483-4772-8E79-3D69D8477DE4";
    const SWAP: &str = "0657FD6D-A4AB-43C4-84E5-0933C84B4F4F";
    const BASIC_DATA: &str = "EBD0A0A2-B9E5-4433-87C0-68B6B72699C7";

    const POP_ROOT_UUID: &str = "6a1f5c2e-3b4d-4e5f-8a9b-0c1d2e3f4a5b";
    const UBUNTU_ROOT_UUID: &str = "1b2c3d4e-5f60-4172-8394-a5b6c7d8e9f0";

    const POP_RELEASE: &str = "NAME=\"Pop!_OS\"\nVERSION=\"22.04 LTS\"\nID=pop\n\
        ID_LIKE=\"ubuntu debian\"\nPRETTY_NAME=\"Pop!_OS 22.04 LTS\"\nVERSION_ID=\"22.04\"\n";
    const UBUNTU_RELEASE: &str = "PRETTY_NAME=\"Ubuntu 24.04.1 LTS\"\nNAME=\"Ubuntu\"\n\
        VERSION_ID=\"24.04\"\nID=ubuntu\nID_LIKE=debian\n";
    const FEDORA_RELEASE: &str = "NAME=\"Fedora Linux\"\nVERSION=\"41 (Workstation Edition)\"\n\
        ID=fedora\nPRETTY_NAME=\"Fedora Linux 41 (Workstation Edition)\"\n";

    /// What a partition holds.
    enum Fs {
        /// FAT32, its files those of a folder made by `files`.
        Vfat(&'static str, fn(&Path)),
        /// ext4 with a UUID, filled from a folder made by `files`.
        Ext4(&'static str, fn(&Path)),
        /// btrfs filled from a folder, its first-level folders listed made subvolumes.
        Btrfs(&'static [&'static str], fn(&Path)),
        Swap,
        /// A swap holding a hibernated memory.
        Hibernated,
        Luks,
    }

    struct Part {
        mib: u64,
        kind: &'static str,
        fs: Fs,
    }

    /// A disk image and its partitions' files.
    struct Image {
        dir: PathBuf,
        /// Each partition's node, as sfdisk names it (`disk.img1`), with its file system's file
        /// and, for FAT, the folder of its files.
        parts: Vec<(PathBuf, PathBuf, Option<PathBuf>)>,
    }

    fn required() -> bool {
        std::env::var("INSTALL_ENGINE_IMAGE_TESTS").is_ok_and(|v| v == "required")
    }

    /// Whether every tool is there; otherwise the test is skipped, or fails on the CI.
    fn tools(names: &[&str]) -> bool {
        let missing: Vec<&str> = names
            .iter()
            .copied()
            .filter(|tool| {
                !std::env::var_os("PATH").is_some_and(|path| {
                    std::env::split_paths(&path)
                        .chain([PathBuf::from("/usr/sbin"), PathBuf::from("/sbin")])
                        .any(|dir| dir.join(tool).is_file())
                })
            })
            .collect();
        if missing.is_empty() {
            return true;
        }
        assert!(!required(), "missing tools: {missing:?}");
        eprintln!("skipped: missing tools {missing:?}");
        false
    }

    fn run(program: &str, args: &[&str], input: Option<&str>) -> (bool, String) {
        let mut child = Command::new(program)
            .args(args)
            .env("LC_ALL", "C")
            .stdin(if input.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap_or_else(|err| panic!("{program}: {err}"));
        if let (Some(text), Some(mut stdin)) = (input, child.stdin.take()) {
            use std::io::Write;
            stdin.write_all(text.as_bytes()).unwrap();
        }
        let output = child.wait_with_output().unwrap();
        let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
        text.push_str(&String::from_utf8_lossy(&output.stderr));
        (output.status.success(), text)
    }

    fn must(program: &str, args: &[&str], input: Option<&str>) -> String {
        let (ok, said) = run(program, args, input);
        assert!(ok, "{program} {args:?}: {said}");
        said
    }

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn sparse(path: &Path, mib: u64) {
        let file = std::fs::File::create(path).unwrap();
        file.set_len(mib * MIB).unwrap();
    }

    /// Makes `name`'s disk of `disk_mib`: its partitions from 1 MiB on, in order, then free space.
    fn image(name: &str, disk_mib: u64, parts: Vec<Part>) -> Image {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("install-engine-others")
            .join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let disk = dir.join("disk.img");
        sparse(&disk, disk_mib);
        let mut script = String::from("label: gpt\n");
        for (index, part) in parts.iter().enumerate() {
            let start = if index == 0 { "start=1MiB, " } else { "" };
            script.push_str(&format!(
                "{start}size={}MiB, type={}\n",
                part.mib, part.kind
            ));
        }
        must(
            "sfdisk",
            &["--quiet", &disk.display().to_string()],
            Some(&script),
        );
        let mut made = Vec::new();
        for (index, part) in parts.iter().enumerate() {
            let number = index + 1;
            let file = dir.join(format!("p{number}.img"));
            let shown = file.display().to_string();
            sparse(&file, part.mib);
            let tree = dir.join(format!("p{number}-files"));
            std::fs::create_dir_all(&tree).unwrap();
            let tree_shown = tree.display().to_string();
            let mut folder = None;
            match &part.fs {
                Fs::Vfat(label, files) => {
                    files(&tree);
                    must("mkfs.fat", &["-F", "32", "-n", label, &shown], None);
                    folder = Some(tree.clone());
                }
                Fs::Ext4(uuid, files) => {
                    files(&tree);
                    let args = ["-q", "-F", "-U", uuid, "-d", &tree_shown, &shown];
                    must("mkfs.ext4", &args, None);
                }
                Fs::Btrfs(subvolumes, files) => {
                    files(&tree);
                    let mut args = vec!["-q", "--rootdir", &tree_shown];
                    for subvolume in *subvolumes {
                        args.extend(["--subvol", subvolume]);
                    }
                    args.push(&shown);
                    let (ok, said) = run("mkfs.btrfs", &args, None);
                    // btrfs-progs before 6.13 (Ubuntu 24.04's 6.6) has no `--subvol`: the same
                    // folders as plain folders, which the probe reads the same way.
                    if !ok && said.contains("--subvol") {
                        let plain = ["-q", "-f", "--rootdir", &tree_shown, &shown];
                        must("mkfs.btrfs", &plain, None);
                    } else {
                        assert!(ok, "mkfs.btrfs {args:?}: {said}");
                    }
                }
                Fs::Swap | Fs::Hibernated => {
                    must("mkswap", &[&shown], None);
                    if matches!(part.fs, Fs::Hibernated) {
                        // The kernel's mark of a hibernated memory, where mkswap put SWAPSPACE2.
                        use std::io::{Seek, SeekFrom, Write};
                        let mut f = std::fs::OpenOptions::new().write(true).open(&file).unwrap();
                        f.seek(SeekFrom::Start(4096 - 10)).unwrap();
                        f.write_all(b"S1SUSPEND\0").unwrap();
                    }
                }
                Fs::Luks => {
                    let args = [
                        "luksFormat",
                        "--batch-mode",
                        "--type",
                        "luks2",
                        "--pbkdf",
                        "pbkdf2",
                        "--pbkdf-force-iterations",
                        "1000",
                        "--key-file",
                        "-",
                        &shown,
                    ];
                    must("cryptsetup", &args, Some("correct horse"));
                }
            }
            made.push((
                PathBuf::from(format!("{}{number}", disk.display())),
                file,
                folder,
            ));
        }
        Image { dir, parts: made }
    }

    impl Image {
        fn file(&self, node: &Path) -> Option<&(PathBuf, PathBuf, Option<PathBuf>)> {
            self.parts.iter().find(|(n, _, _)| n == node)
        }

        /// The disk as the probe sees it: lsblk's listing before udev probed it, the partitions'
        /// types read from the table and their file systems by blkid, as `probe::probe` reads them.
        fn disk(&self) -> Disk {
            let table = must(
                "sfdisk",
                &["--json", &self.dir.join("disk.img").display().to_string()],
                None,
            );
            let types = disks::table_types(&table).unwrap();
            let mut children = Vec::new();
            let mut filesystems = Vec::new();
            for (node, file, _) in &self.parts {
                let bytes = std::fs::metadata(file).unwrap().len();
                children.push(format!(
                    r#"{{ "path": "{}", "type": "part", "size": {bytes}, "mountpoint": null }}"#,
                    node.display()
                ));
                let (ok, said) = run(
                    "blkid",
                    &[
                        "--probe",
                        "--match-tag",
                        "TYPE",
                        "--output",
                        "value",
                        &file.display().to_string(),
                    ],
                    None,
                );
                if ok && !said.trim().is_empty() {
                    filesystems.push((node.clone(), said.trim().to_owned()));
                }
            }
            let disk_bytes = std::fs::metadata(self.dir.join("disk.img")).unwrap().len();
            let listing = format!(
                r#"{{ "blockdevices": [ {{ "path": "{}", "type": "disk", "size": {disk_bytes},
                    "ro": false, "mountpoint": null, "children": [ {} ] }} ] }}"#,
                self.dir.join("disk.img").display(),
                children.join(", ")
            );
            let probed = disks::Probed { types, filesystems };
            disks::parse_with(&listing, &probed).unwrap().remove(0)
        }

        fn free(&self) -> (bool, u64) {
            let table = must(
                "sfdisk",
                &["--json", &self.dir.join("disk.img").display().to_string()],
                None,
            );
            probe::free_space(&table)
        }
    }

    impl others::Reader for Image {
        fn ask(&self, program: &str, args: &[&str]) -> Option<(bool, String)> {
            let files: Vec<String> = args
                .iter()
                .map(|arg| {
                    self.file(Path::new(arg))
                        .map_or_else(|| (*arg).to_owned(), |(_, f, _)| f.display().to_string())
                })
                .collect();
            let refs: Vec<&str> = files.iter().map(String::as_str).collect();
            Some(run(program, &refs, None))
        }

        fn read_only(&self, node: &Path, fstype: &str, read: &mut dyn FnMut(&Path)) -> bool {
            let Some((_, file, folder)) = self.file(node) else {
                return false;
            };
            let out = file.with_extension("read");
            let _ = std::fs::remove_dir_all(&out);
            std::fs::create_dir_all(&out).unwrap();
            let (file, shown) = (file.display().to_string(), out.display().to_string());
            let read_ok = match fstype {
                // rdump cannot give the files root's owner here, and says so: what counts is them.
                "ext4" => {
                    run("debugfs", &["-R", &format!("rdump / {shown}"), &file], None);
                    true
                }
                "btrfs" => run("btrfs", &["restore", &file, &shown], None).0,
                "vfat" => match folder {
                    Some(folder) => {
                        read(folder);
                        return true;
                    }
                    None => false,
                },
                _ => false,
            };
            if read_ok {
                read(&out);
            }
            read_ok
        }
    }

    fn systemd_boot_esp(dir: &Path) {
        let uuid = POP_ROOT_UUID;
        write(
            &dir.join("EFI/systemd/systemd-bootx64.efi"),
            "MZ systemd-boot",
        );
        write(&dir.join("EFI/BOOT/BOOTX64.EFI"), "MZ systemd-boot");
        write(
            &dir.join(format!("EFI/Pop_OS-{uuid}/vmlinuz.efi")),
            "MZ kernel",
        );
        write(&dir.join("EFI/Recovery-1234-ABCD/vmlinuz.efi"), "MZ kernel");
        write(&dir.join("loader/loader.conf"), "default Pop_OS-current\n");
        write(
            &dir.join("loader/entries/Pop_OS-current.conf"),
            &format!(
                "title Pop!_OS\nlinux /EFI/Pop_OS-{uuid}/vmlinuz.efi\n\
                 initrd /EFI/Pop_OS-{uuid}/initrd.img\noptions root=UUID={uuid} ro quiet splash\n"
            ),
        );
        write(
            &dir.join("loader/entries/Recovery-1234-ABCD.conf"),
            "title Pop!_OS recovery\nlinux /EFI/Recovery-1234-ABCD/vmlinuz.efi\n\
             options boot=casper live-media-path=/casper-1234-ABCD\n",
        );
    }

    fn pop_root(dir: &Path) {
        write(&dir.join("etc/os-release"), POP_RELEASE);
        write(&dir.join("recovery.conf"), "RECOVERY_UUID=1234-ABCD\n");
        write(
            &dir.join("home/alex/Documents/notes.txt"),
            &"des notes\n".repeat(4000),
        );
    }

    fn nothing(_: &Path) {}

    /// Pop!_OS as its installer lays a disk out: EFI (1 GiB) with systemd-boot, its kernels and
    /// those of its recovery; the recovery partition (FAT, « RECOVERY »); its root in ext4; swap.
    #[test]
    fn pop_os_is_found_with_its_layout() {
        if !tools(&[
            "sfdisk",
            "mkfs.fat",
            "mkfs.ext4",
            "mkswap",
            "debugfs",
            "dumpe2fs",
            "resize2fs",
            "blkid",
        ]) {
            return;
        }
        let image = image(
            "pop",
            1024 + 512 + 2048 + 512 + 2,
            vec![
                Part {
                    mib: 1024,
                    kind: EFI,
                    fs: Fs::Vfat("EFI", systemd_boot_esp),
                },
                Part {
                    mib: 512,
                    kind: BASIC_DATA,
                    fs: Fs::Vfat("RECOVERY", nothing),
                },
                Part {
                    mib: 2048,
                    kind: LINUX,
                    fs: Fs::Ext4(POP_ROOT_UUID, pop_root),
                },
                Part {
                    mib: 512,
                    kind: SWAP,
                    fs: Fs::Swap,
                },
            ],
        );
        let disk = image.disk();
        assert!(disk.has_linux());
        let survey = others::survey(&disk, &image);
        assert_eq!(survey.linux.len(), 1, "{survey:?}");
        let pop = &survey.linux[0];
        assert_eq!(pop.name, "Pop!_OS");
        assert_eq!(pop.pretty_name, "Pop!_OS 22.04 LTS");
        assert_eq!(pop.partition, image.parts[2].0);
        assert_eq!(pop.layout, Layout::Ext4);
        assert_eq!(pop.state, State::Ready);
        let least = pop.minimum.expect("resize2fs -P read");
        assert!(least > MIB && least < pop.bytes, "{least}");
        assert!(pop.shrinkable());
        // Started by systemd-boot, matched by the UUID of its entry: no Secure Boot.
        let loader = pop.loader.as_ref().expect("its loader");
        assert_eq!(loader.kind, LoaderKind::SystemdBoot);
        assert_eq!(loader.path, "/EFI/systemd/systemd-bootx64.efi");
        assert!(!pop.secure_boot());
        // Its kernels, its recovery's and the fallback path are no loaders of a system.
        assert_eq!(survey.loaders.len(), 1, "{:?}", survey.loaders);
        // The disk is full: no free space to offer.
        let (gpt, free) = image.free();
        assert!(gpt);
        assert!(free < 2 * MIB, "{free}");
    }

    fn ubuntu_esp(dir: &Path) {
        write(&dir.join("EFI/ubuntu/shimx64.efi"), "MZ shim");
        write(&dir.join("EFI/ubuntu/grubx64.efi"), "MZ grub");
        write(&dir.join("EFI/ubuntu/mmx64.efi"), "MZ mok");
        write(
            &dir.join("EFI/ubuntu/grub.cfg"),
            &format!(
                "search.fs_uuid {UBUNTU_ROOT_UUID} root hd0,gpt2\nset prefix=($root)'/boot/grub'\n\
                 configfile $prefix/grub.cfg\n"
            ),
        );
        write(&dir.join("EFI/BOOT/BOOTX64.EFI"), "MZ shim");
        write(&dir.join("EFI/BOOT/fbx64.efi"), "MZ fallback");
    }

    fn ubuntu_root(dir: &Path) {
        // Ubuntu's /etc/os-release is a link to the file of /usr/lib.
        write(&dir.join("usr/lib/os-release"), UBUNTU_RELEASE);
        std::fs::create_dir_all(dir.join("etc")).unwrap();
        std::os::unix::fs::symlink("../usr/lib/os-release", dir.join("etc/os-release")).unwrap();
    }

    /// Ubuntu: EFI with shim and GRUB, its root in ext4, and 20 GiB left free at the end of the
    /// disk, as a user who shrank it from Ubuntu leaves it.
    #[test]
    fn ubuntu_and_the_free_space_after_it_are_found() {
        if !tools(&[
            "sfdisk",
            "mkfs.fat",
            "mkfs.ext4",
            "debugfs",
            "dumpe2fs",
            "resize2fs",
            "blkid",
        ]) {
            return;
        }
        let image = image(
            "ubuntu",
            1 + 512 + 2048 + 20 * 1024 + 1,
            vec![
                Part {
                    mib: 512,
                    kind: EFI,
                    fs: Fs::Vfat("ESP", ubuntu_esp),
                },
                Part {
                    mib: 2048,
                    kind: LINUX,
                    fs: Fs::Ext4(UBUNTU_ROOT_UUID, ubuntu_root),
                },
            ],
        );
        let survey = others::survey(&image.disk(), &image);
        assert_eq!(survey.linux.len(), 1, "{survey:?}");
        let ubuntu = &survey.linux[0];
        assert_eq!(ubuntu.name, "Ubuntu");
        assert_eq!(ubuntu.id, "ubuntu");
        let loader = ubuntu.loader.as_ref().expect("its loader");
        assert_eq!(loader.kind, LoaderKind::Shim);
        assert_eq!(loader.path, "/EFI/ubuntu/shimx64.efi");
        // shim is signed by Microsoft: Ubuntu may start with Secure Boot on.
        assert!(ubuntu.secure_boot());
        let (gpt, free) = image.free();
        assert!(gpt);
        assert!((20 * GIB - MIB..=20 * GIB + MIB).contains(&free), "{free}");
    }

    fn fedora_esp(dir: &Path) {
        write(&dir.join("EFI/fedora/shimx64.efi"), "MZ shim");
        write(&dir.join("EFI/fedora/grubx64.efi"), "MZ grub");
        write(&dir.join("EFI/BOOT/BOOTX64.EFI"), "MZ shim");
    }

    fn fedora_top(dir: &Path) {
        write(&dir.join("root/etc/os-release"), FEDORA_RELEASE);
        write(&dir.join("home/alex/.bashrc"), "# Fedora\n");
    }

    /// Fedora Workstation: btrfs with its subvolumes `root` and `home`.
    #[test]
    fn fedora_on_btrfs_is_found_in_its_subvolume() {
        if !tools(&["sfdisk", "mkfs.fat", "mkfs.btrfs", "btrfs", "blkid"]) {
            return;
        }
        let image = image(
            "fedora",
            1 + 600 + 1024 + 1,
            vec![
                Part {
                    mib: 600,
                    kind: EFI,
                    fs: Fs::Vfat("ESP", fedora_esp),
                },
                Part {
                    mib: 1024,
                    kind: LINUX,
                    fs: Fs::Btrfs(&["root", "home"], fedora_top),
                },
            ],
        );
        let survey = others::survey(&image.disk(), &image);
        assert_eq!(survey.linux.len(), 1, "{survey:?}");
        let fedora = &survey.linux[0];
        assert_eq!(fedora.name, "Fedora Linux");
        assert_eq!(fedora.layout, Layout::Btrfs);
        let least = fedora.minimum.expect("its superblock read");
        assert!(least > GIB / 2 && least <= fedora.bytes, "{least}");
        assert!(fedora.shrinkable());
        assert_eq!(
            fedora.loader.as_ref().map(|l| l.kind),
            Some(LoaderKind::Shim)
        );
    }

    /// Pop!_OS encrypted, as its installer does it: LUKS (LVM inside). Named by its systemd-boot,
    /// never shrunk.
    #[test]
    fn an_encrypted_system_is_named_and_refused() {
        if !tools(&["sfdisk", "mkfs.fat", "cryptsetup", "mkswap", "blkid"]) {
            return;
        }
        let image = image(
            "luks",
            1 + 1024 + 256 + 64 + 1,
            vec![
                Part {
                    mib: 1024,
                    kind: EFI,
                    fs: Fs::Vfat("EFI", systemd_boot_esp),
                },
                Part {
                    mib: 256,
                    kind: LINUX,
                    fs: Fs::Luks,
                },
                Part {
                    mib: 64,
                    kind: SWAP,
                    fs: Fs::Swap,
                },
            ],
        );
        let survey = others::survey(&image.disk(), &image);
        assert_eq!(survey.linux.len(), 1, "{survey:?}");
        let pop = &survey.linux[0];
        assert_eq!(pop.layout, Layout::Luks);
        assert_eq!(pop.name, "Pop!_OS");
        assert_eq!(pop.minimum, None);
        assert!(!pop.shrinkable());
    }

    /// A system hibernated in its swap, or whose ext4 was left without a clean shutdown, is not
    /// shrunk.
    #[test]
    fn a_hibernated_or_unclean_system_is_refused() {
        if !tools(&[
            "sfdisk",
            "mkfs.fat",
            "mkfs.ext4",
            "mkswap",
            "debugfs",
            "dumpe2fs",
            "resize2fs",
            "blkid",
        ]) {
            return;
        }
        let image = image(
            "hibernated",
            1 + 256 + 1024 + 64 + 1,
            vec![
                Part {
                    mib: 256,
                    kind: EFI,
                    fs: Fs::Vfat("ESP", ubuntu_esp),
                },
                Part {
                    mib: 1024,
                    kind: LINUX,
                    fs: Fs::Ext4(UBUNTU_ROOT_UUID, ubuntu_root),
                },
                Part {
                    mib: 64,
                    kind: SWAP,
                    fs: Fs::Hibernated,
                },
            ],
        );
        let disk = image.disk();
        assert_eq!(disk.partitions[2].fstype.as_deref(), Some("swsuspend"));
        let survey = others::survey(&disk, &image);
        assert_eq!(survey.linux[0].state, State::Hibernated);
        assert!(!survey.linux[0].shrinkable());

        let image = self::image(
            "unclean",
            1 + 256 + 1024 + 1,
            vec![
                Part {
                    mib: 256,
                    kind: EFI,
                    fs: Fs::Vfat("ESP", ubuntu_esp),
                },
                Part {
                    mib: 1024,
                    kind: LINUX,
                    fs: Fs::Ext4(UBUNTU_ROOT_UUID, ubuntu_root),
                },
            ],
        );
        // As a machine stopped without shutting down leaves it: « not clean ».
        must(
            "debugfs",
            &[
                "-w",
                "-R",
                "ssv state 0",
                &image.parts[1].1.display().to_string(),
            ],
            None,
        );
        let survey = others::survey(&image.disk(), &image);
        assert_eq!(survey.linux[0].state, State::Unclean);
        assert_eq!(survey.linux[0].minimum, None);
    }

    /// A disk with an EFI partition and free space only: no system, the free space offered.
    #[test]
    fn free_space_alone_is_found() {
        if !tools(&["sfdisk", "mkfs.fat", "blkid"]) {
            return;
        }
        let image = image(
            "free",
            1 + 512 + 30 * 1024 + 1,
            vec![Part {
                mib: 512,
                kind: EFI,
                fs: Fs::Vfat("ESP", nothing),
            }],
        );
        let survey = others::survey(&image.disk(), &image);
        assert!(survey.linux.is_empty());
        assert!(survey.loaders.is_empty());
        let (gpt, free) = image.free();
        assert!(gpt);
        assert!(free >= 30 * GIB - MIB, "{free}");
    }

    /// The root of a system is found at the top of its file system or in a subvolume, its links
    /// followed inside it only: an absolute link names the system's own file, never the key's.
    #[test]
    fn the_root_is_found_and_links_stay_inside() {
        let top = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("install-engine-others/roots");
        let _ = std::fs::remove_dir_all(&top);
        write(&top.join("@/usr/lib/os-release"), UBUNTU_RELEASE);
        std::fs::create_dir_all(top.join("@/etc")).unwrap();
        std::os::unix::fs::symlink("/usr/lib/os-release", top.join("@/etc/os-release")).unwrap();
        write(
            &top.join("@snapshots/1/snapshot/etc/os-release"),
            FEDORA_RELEASE,
        );
        write(&top.join("@home/alex/notes"), "x");
        let (folder, release) = others::find_root(&top).unwrap();
        assert_eq!(folder, "@");
        assert_eq!(release.name, "Ubuntu");

        // A link out of the file system reads nothing of the key's.
        let out = top.join("out");
        std::fs::create_dir_all(out.join("etc")).unwrap();
        std::os::unix::fs::symlink(
            "../../../../../../../etc/os-release",
            out.join("etc/os-release"),
        )
        .unwrap();
        assert!(others::read_inside(&out, "etc/os-release").is_none());
        std::fs::remove_file(out.join("etc/os-release")).unwrap();
        std::fs::remove_dir(out.join("etc")).unwrap();
        std::os::unix::fs::symlink("/etc", out.join("etc")).unwrap();
        assert!(others::read_inside(&out, "etc/os-release").is_none());
    }
}
