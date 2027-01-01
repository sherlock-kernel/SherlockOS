# The installer

The installer puts SherlockOS on a disk from the install key (lot S-21, ADR 0048, proposed). It
has two parts:

- **the engine**, `sherlockos-install` (`desktop/install-engine`, package `sherlockos-installer`):
  runs a plan of installation, as root, with or without a window;
- **the window**, `sherlockos-installer` (`desktop/installer`, same package): the pages
  language, keyboard, network, disk, account, summary, installation, end; it builds the plan and
  starts the engine with `pkexec`.

SherlockOS takes the whole disk, erased, or goes beside the systems already on it: Windows
(ADR 0049), another Linux system such as Pop!_OS, Ubuntu or Fedora (lot S-41), or the disk's free
space; its own partition may be encrypted with LUKS2 (ADR 0050).

## The window

It is the key's screen (ADR 0055): `sherlockos-installer-kiosk.service`, the key's
`display-manager.service`, starts `compositor --kiosk -- sherlockos-installer` as the key's
account `live` on the first console, without greetd nor a login, and starts it again if it stops
(`docs/compositor.md`). The window is full screen, laid out as the first start of Windows 11 in
SherlockOS's identity: one large card of glass over the lock screen's picture, blurred and
darkened; on its left a stage where Sherlock stands, animated as on the lock screen
(`sherlock-3d`, whole body; his still picture in software), with a sentence for each step and a
mood (he waves, looks at the list, thinks while installing, rejoices at the end, is sorry on an
error); his eyes and head follow the pointer elsewhere (lot M-01); on its right the step's question as a title, its large choices (squircle cards, a check
once chosen), and the buttons at the bottom right: « Retour », « Passer » when the step may be
skipped, and the step's answer (« Oui », « Suivant », « Installer », « Redémarrer »). A question
slides in on a spring. Its sizes are in `sherlock_ui::installer`, its texts in
`desktop/sherlock-ui/locales/{fr,en}/installer.ftl` (ADR 0047): the language chosen on the first
step applies at once.

| Page | What it asks |
| --- | --- |
| Welcome | The language: English (chosen first, the key's own) or French |
| Keyboard | The layout (`KEYBOARDS`), with a field to try it: the language's own until one is picked, US for English, French AZERTY for French; every layout stays offered |
| Network | Left out when a cable (or any link but Wi-Fi) reaches the network. The Wi-Fi networks around, strongest first, with their signal and a padlock when protected; one picked asks its password (hidden, or shown by the eye), unless it is open (Enhanced Open, OWE, included: lot Q-282) or saved; « Réseau masqué… » joins one by its name; a wrong password, a short one (under 8 characters, never sent), an enterprise network, polkit's refusal and a time out each have their sentence. Read again every 3 s while shown, a new scan every 15 s. « Continuer sans réseau » while the key carries the system (`NETWORK_REQUIRED`, ADR 0055) |
| Disk | The disks `lsblk` lists, nothing of them mounted (the key is never offered), removable ones last; the disk chosen is read at once (`probe`, lot S-41c); how: « Effacer tout le disque », « À côté de Pop!_OS » (the system's own name, Windows' too), « Dans l'espace libre », the way that keeps the most chosen by default; what will be erased, in salmon, on the page itself; the disk before and after, with a legend of names and sizes |
| Account | Full name, user name (drawn from the full name until typed), password twice, 6 characters at least, and the computer's name, each under its label: proposed as macOS does from the first name and the model the firmware gives (`product_family`, else `product_name`, placeholders such as « To be filled by O.E.M. » left out): `alex-rog-strix-g17`, `alex-sherlockos` without a model, `sherlockos` without a name; typed in lower case, a host name (letters, digits, dashes, 1 to 63, no dash at either end); it goes to the plan's `system.hostname` |
| Summary | What will be erased, in salmon, then the settings and the computer's name; « Effacer et installer » (« Installer » beside Windows) is the only button that writes |
| Installing | The engine's steps, each with its name, and the progress of the copy |
| Done | The button that restarts |

The network goes through NetworkManager on the system bus, with the calls of the bar and Control
Room (`system_services::network`): `RequestScan`, `AddAndActivateConnection` (or the saved
connection), followed to its end. The key's account needs polkit's yes for
`org.freedesktop.NetworkManager.network-control`, `settings.modify.system`, `wifi.scan` and
`enable-disable-wifi`: `49-sherlockos-live.rules` gives `live` NetworkManager's actions, `pkexec`
of the engine and of the installer's update, and powering off and restarting; nothing else.
`live` has no password, `/usr/bin/nologin` as its shell, and is not in `wheel` (ADR 0055).

**A disk hidden by Intel's RAID mode** (lot S-34). Many laptops leave the factory with their
SATA controller in « RAID » (Intel Rapid Storage Technology) or with VMD on: the NVMe disk sits
behind a controller that Linux does not see through, and the Disk page would show nothing, or only
a second disk. When `/sys` shows one of Intel's PCI devices of the RAID class (`8086`, class
`0104`: RST's SATA controller or VMD) and `lsblk` shows no NVMe disk
(`install_engine::controllers`), the page says so in amber, above the list or in place of « Je ne
trouve aucun disque » (`installer-disk-raid`, `-fix`, `-windows`): set « SATA Mode » to AHCI or
turn « VMD Controller » off in the BIOS, then start from the key again; with Windows on the disk,
first suspend BitLocker and run `bcdedit /set {current} safeboot minimal`, let Windows start once
in safe mode after the change, then `bcdedit /deletevalue {current} safeboot` (Microsoft's way,
without which Windows no longer starts). When the kernel's `vmd` driver shows the disks behind
VMD, nothing is said. Text alone until the warning icon reaches `sherlock-ui`. Tests: `cargo test
-p install-engine controllers` (fake `/sys`: RST, VMD, AHCI, AMD's RAID, none) and `-p installer`
(the page with and without the NVMe disk).

The password is hashed by `openssl passwd -6` (on its standard input) before the plan is made;
the plan goes to `pkexec sherlockos-install run -` on its standard input, and is never written in
a file.

**At the keyboard.** Tab and Shift + Tab walk the page's controls in their visual order: its
choices (each card takes the focus, Enter or Space chooses it), its fields, its check box and
segments, then « Retour » and the step's answer; the focus ring shows where the focus is, and a
control under the fold (the list of keyboards, a small screen) is scrolled into view. A key no
control takes answers the page: Enter does what the step's answer does, but never « Installer »,
which only a click or its own focus presses; Escape goes back wherever « Retour » is (a first
Escape in a field leaves the field). The slider beside Windows is the mouse's only; its advised
size is already chosen. `cargo test -p installer --test keyboard` walks every page.

**What runs while the window waits.** Sherlock's animation redraws the window 30 times a second,
on the GPU only: drawn on the processor (tiny-skia, or Vulkan on lavapipe), the stage shows his
stills, rendered once. A page's slide asks a frame of the screen for about 0.4 s, then nothing.
The disks (`lsblk`) are read once at the start, on a thread of their own; NetworkManager once at
the start, then every 3 s while the network page only is shown, over D-Bus, off the interface's
thread; the password is hashed off the interface's thread too.
`cargo test -p installer --test frames -- --nocapture` prints what a frame of each page costs in
software.

`cargo test -p installer --test render` draws every page in French and English, dark and light,
at 1920 × 1080, and three states at 1366 × 768, into `target/tmp/installer/`.

## The engine

```sh
sherlockos-install check plan.json      # the steps, as JSON: nothing is written
sherlockos-install run plan.json        # installs; events on the standard output
sherlockos-install run -                # the plan on the standard input (the window's way)
```

`--system <image>` names another system image than the key's
(`/usr/share/sherlockos/installer/system.img`). The journal of an installation is
`/var/log/sherlockos-install.log`, then `/var/log/sherlockos-install.log` of the installed system.

The key's own journal is kept too (issue #838): the `finish` step writes, into the installed
system's `/var/log/sherlockos/`, `key-journal.log` (`journalctl -b` of the key's start, its last
16 MiB at most), `key-analyze.txt` (`systemd-analyze`), `key-analyze-blame.txt`
(`systemd-analyze blame`) and `key-installer-update.state` (a copy of
`/run/sherlockos-installer-update.state`). The folder is mode 0700 and the files 0600: **root
only**, as the journal may name networks and users. **Nothing is filtered**: the journal holds
neither the Wi-Fi's password nor the recovery key, by design, and that must stay true. A file
that cannot be written is said in the installation's journal and never stops the installation.
Not done yet: saving the same files when the installation fails (nothing is installed to copy
into).

### The plan

```json
{
  "version": 1,
  "target": { "device": "/dev/nvme0n1", "layout": { "kind": "erase" } },
  "system": { "language": "en", "keyboard": "us", "timezone": "Europe/Paris", "hostname": "sherlockos" },
  "account": { "user": "…", "full_name": "…", "password_hash": "$y$…" }
}
```

| Field | Values |
| --- | --- |
| `target.device` | A whole disk under `/dev` |
| `target.layout.kind` | `erase`: a new GPT table, EFI (512 MiB) then SherlockOS on the rest; `beside`: in the largest free space, after `shrink` (ADR 0049) |
| `target.layout.shrink` | With `beside`: `{ "partition", "bytes" }`, Windows' NTFS partition of the same disk and its new size (16 GiB at least), or `null` |
| `system.language` | `fr` or `en` (`fr_FR.UTF-8`, `en_US.UTF-8`) |
| `system.keyboard` | `fr`, `us`, `gb`, `de`, `be`, `ch-fr`, `es`, `it` (`KEYBOARDS` in `plan.rs`) |
| `system.timezone` | A name of the tz database, checked in the installed system |
| `system.hostname` | Lower case letters, digits and `-`, 63 at most |
| `account.user` | A user name for `useradd`, not a system account's |
| `account.password_hash` | The password hashed by crypt(5), yescrypt (`$y$`) or SHA-512 (`$6$`) |

| `encryption` | Optional: `{ "passphrase" }`, SherlockOS's partition in a LUKS2 container (ADR 0050, proposed); the window gives the account's password |
| `account.grub_password_hash` | Optional: the password for GRUB's superuser, from `grub-mkpasswd-pbkdf2`, written to `/etc/sherlockos/grub-password` (0600) where `sherlockos-grub-config` reads it (lot S-19) |

A field the engine does not know is refused, as is a plan of another version.

### The events

One JSON object per line: `{"event":"step","step":"write-system","index":3,"count":12,"detail":"…"}`,
`{"event":"progress","step":"write-system","fraction":0.42}`, `{"event":"done"}`, or
`{"event":"failed","step":"…","message":"…"}`. The window shows its own text for each step.

A failure the window has its own sentence for also carries `"cause"` (lot UX-08,
`run::Cause`): `small` (the disk, or the room beside the other system, is smaller than
SherlockOS), `full`, `disk` (a read or a write answered with an error), `busy`, `gone`,
`read-only`, `network`. The engine knows it from the system's error number, or from the line
of the tool that failed (the tools run with `LC_ALL=C`, so the line is the C library's or
curl's own whatever the session speaks), or from its own refusal. Any other failure has no
`cause`.

### A failure, as the window says it (lot UX-08)

The window never shows a program's line as its sentence. Until this lot it did: « exit
status: 126 » when the question of the password was closed, the last line of `sfdisk` or of
`pacman` when a step failed. Now (`src/failure.rs`):

| What happened | What is said (French) | The button |
| --- | --- | --- |
| The question of the password was closed (`pkexec` ends with 126) | « Tu as fermé la demande du mot de passe. Rien n'a été écrit sur le disque. » | « Réessayer » |
| The authorization was not given (127) | « L'autorisation n'a pas été donnée. Rien n'a été écrit sur le disque. » | « Réessayer » |
| The engine did not start; the password could not be hashed | Its sentence, and that nothing was written | « Réessayer » |
| A step failed with a `cause` | The cause's sentence: what happened to the disk or the network, and what to do | « Redémarrer » |
| A step failed otherwise | « L'installation s'est arrêtée à cette étape. », the step named above it | « Redémarrer » |
| The engine ended without an event | « L'installation s'est arrêtée sans dire pourquoi. » | « Redémarrer » |
| The disk's systems could not be read (`probe`) | « Je n'ai pas pu lire les systèmes de ce disque. », or the closed question's sentence | The choice made again |

Under the sentence, « Détails » (`sherlock_ui::component::failure`) unfolds the line of the
program that failed, in a code block: it is what a bug report needs, and stays out of the
way otherwise. « Réessayer » is offered only when nothing started, so that a closed question
does not cost a restart of the machine; Sherlock then says « Rien n'a commencé. On réessaie
quand tu veux. » instead of his sorry line about the log.

Tests: `tests/failures.rs` (the closed question said, its line folded then unfolded, asked
again from the page; a step's cause; an unknown reason; the event read with or without its
cause), `failure::tests` (126 and 127; a sentence for each failure in both languages, none
with a line of a tool in it), `install_engine::run::tests` (the causes, the event's shape).

### The steps of an erased disk

| Step | What it does | Destroys data |
| --- | --- | --- |
| `check` | The system image is there, the disk large enough (the image, EFI, 4 GiB free), nothing of it mounted | |
| `partition` | `wipefs`, then a new GPT table with `sfdisk` | yes |
| `format-efi` | FAT32 on the EFI partition | yes |
| `write-system` | The system image (btrfs, `docs/disk.md`) written on the second partition | yes |
| `identity` | A new UUID for btrfs (`btrfstune -U`), the EFI partition's read | |
| `mount` | The subvolumes as the image's fstab lists them, btrfs grown to the partition, the new UUIDs in fstab and GRUB's menu | |
| `configure` | Language, keyboard (console and X11), time zone, host name, grub-btrfs's submenu in the system's language (« Snapshots », or « Instantanés » in French), a new machine id, every migration marked applied (`docs/updates.md`); the Wi-Fi joined on the network page carried over (below) | |
| `account` | root locked, the user's account in `wheel`, its password through `chpasswd` | |
| `keyring` | pacman's keyring made on the machine | |
| `drivers` | What `sherlockos-hardware-packages` names for the machine (NVIDIA's modules, ASUS's tools), from the key's `/usr/share/sherlockos/installer/drivers`: copied into the system's pacman cache, then `pacman -U --needed`; nothing on a machine that needs nothing; a failure is said in the journal, never stops the installation (`docs/hardware.md`). When the key's script fails or names nothing, the installed system's is asked (`arch-chroot`, which binds `/sys`). The journal lists the display controllers (`display controllers: 10de:2489`), what each script named or why it failed, and ends with one `graphics:` line: what was named and what is installed, `!! graphics: … NOT installed` when an NVIDIA package named is missing (a Turing or later card then falls back to nouveau without its GSP firmware, ADR 0042). From the network there is no such step: pacstrap installs them with the system's packages | |
| `initramfs` | `mkinitcpio -P`, with the chosen keyboard: `linux`'s with the machine's drivers (`zz-sherlockos-autodetect.conf`), `linux-lts`'s with every one (its preset), lot S-31, `docs/splash.md` | |
| `bootloader` | As the disk image (lot S-11c, `docs/disk.md`): the menu written on the EFI partition, `/efi/grub/grub.cfg`, by `sherlockos-grub-config` for the default subvolume; `grub-install --boot-directory=/efi` for the firmware's entry « SherlockOS » and the fallback path `EFI/BOOT/BOOTX64.EFI`; then the menu's theme, `sherlockos-boot-theme --no-probe` (lot S-19: the key is not listed as another system, the first boot that reaches the login screen probes) | |
| `finish` | The journal copied, everything unmounted; with LUKS, the volume closed after every other mount of it is gone (a desktop session may have mounted it as it appeared), tried for a few seconds, a failure only a warning: everything is written by then (lot S-29) | |

### The Wi-Fi joined on the key

Before issue #832, a network joined on the network page stayed on the key, whose root is in
memory: the installed system started without it, and its password was asked again. The page
joins through NetworkManager (`AddAndActivateConnection`), which saves the profile in the key's
`/etc/NetworkManager/system-connections`, its password inside, readable by root only. At
`configure`, the engine (root) copies the Wi-Fi profiles found there into the same folder of the
installed system, byte for byte (`carry_wifi`, `run.rs`): created 0600, the folder 0700, as
NetworkManager keeps them; the system then starts on that network, without a session. Only
regular `.nmconnection` files of 64 KiB at most whose `[connection]` says `type=wifi`
(`carried_connection`, `steps.rs`): the key's wired profile and an enterprise network (802.1X,
which names files of the key's and the page never makes) stay, a link is not followed. The key
boots with none: what is there is what the page joined (a failed join deletes its profile).
The journal says how many profiles were copied, never their names (a file is named after its
network) nor their content; a failure is said there and never stops the installation.

### From the network (ADR 0055)

A key without a system image (`/usr/share/sherlockos/installer/system.img`) installs from our
signed repository and Arch's archive, at the date the CI tested. The steps change so:

| Step | What it does | Destroys data |
| --- | --- | --- |
| `index` | After `check`, before anything is written: the signed index downloaded (`curl`, https or file only, 16 KiB at most) and checked as `sherlockos-update check` checks it (`gpgv` with the key of `sherlockos-keyring`, `format=1`, a serial, a tag `repo-YYYY.MM.DD-N`, a date); pacman's keyring of the installation made in `/run/sherlockos-install/network/gnupg` from the key's keyrings (Arch's and ours); a `pacman.conf` for `pacstrap`: the index's release of `[sherlockos]` first, then Arch's archive at its date for `[core]`, `[extra]` and `[multilib]`, packages and our database signed. It names every repository the installed system's `pacman.conf` turns on, so that `pacstrap` downloads the sync database of each into the system: pacman refuses every transaction of a system missing one (« could not find database », lot I-11). Then Arch's signing keys of the index's date (lot Q-334): that date's `archlinux-keyring`, downloaded and checked by the key's own keys, read into the installation's keyring; a packager's key that expired since the USB key was written stopped `pacstrap` otherwise. A failure is said in the journal and the installation goes on | |
| `mount` | btrfs on SherlockOS's partition (in its LUKS container when encrypted), the subvolumes `@` (the default one), `@home`, `@log`, `@cache`, `@snapshots`, Docker's `@docker` (710) and `@containerd` (711) outside the snapshots (lot S-18), and `@swap` for the swap file (lot S-40), mounted as `/etc/fstab` will list them, the EFI partition on `/efi` | yes (erased disk) |
| `write-system` | The recipe's `prepare`, then one `pacstrap` of the disk's list (`/usr/share/sherlockos/install-recipe/packages.x86_64`) and of the packages `sherlockos-hardware-packages` names for this machine (NVIDIA's modules); the progress is the bytes downloaded, then the packages installed; no snapshot of snap-pac (`SNAP_PAC_SKIP=y`: nothing to go back to, and snapper fails in pacstrap's chroot); the downloaded files are removed from the installed system's cache | |
| `configure` | First the recipe shared with `distro/disk/build.sh` (`docs/disk.md`): `configure` with the index's date and the last migration the key knows; then `/etc/fstab`; then as above, but the migrations newer than the key's are run (`sherlockos-migrate run`) instead of marked; last, the swap file, as below | |

The swap file (lot S-40, ADR 0071): once fstab is written, at the end of `configure` whatever the
key carries, the engine runs the new system's `/usr/lib/sherlockos/sherlockos-swapfile` in its
chroot (`docs/disk.md`). It makes `/swap/swapfile` in `@swap`, the memory's size between 4 and
8 GiB, and its fstab line at priority 10, after zram; nothing on a disk with less than 64 GiB
free. It is turned on at the first start, never on the key: the target could not be unmounted.
Never a reason to stop: the journal says why there is none, and zram is there either way.

When the key's `sherlockos-hardware-packages` fails (its reason in the journal) or names nothing,
`write-system` runs the installed system's after pacstrap (`arch-chroot`, which binds `/sys`), and
what it names and is not installed comes in a second `pacstrap` from the same signed
`pacman.conf`: on a desktop of the beta the key named nothing, and its RTX 3060 Ti was left on
nouveau without firmware. A failure there never stops the installation; the step ends with the
`graphics:` line of `drivers` above. `configure` gives the recipe `--release-server
<releases_url>/<tag> --release-serial <serial>` of the index read: `[sherlockos]` names, from the
first start and even offline, the signed release the system was installed from (an https
`releases_url` only: the bench's `file://` mirror is the key's, and the system then names none
until `sherlockos-update` reads an index, as the journal says).

There is no `write-system` of an image, and no `identity`: btrfs is new. The window says
« Installation du système » for `write-system` and « Lecture du dépôt signé de SherlockOS » for
`index`.

`/run/sherlockos-install/source.conf`, when it exists (the bench's mirror), changes where things
are read: `index_url`, `releases_url`, `archive_url` (https or file), `keyring` (gpgv's), and
`trust_key` with `trust_fingerprint`, a key pacman trusts for this installation only. A setting not
known is refused.

### The key updates its installer (ADR 0055)

A key is written once and kept: before the installer starts, `sherlockos-installer-update.service`
(package `sherlockos-installer`, before `display-manager.service` and the bench's
`sherlockos-install-auto.service`) runs `/usr/lib/sherlockos/sherlockos-installer-update`:

1. it waits for NetworkManager's first connection, 10 s at most, then reads the signed index as
   the engine does (`source.conf` too);
2. when the index's `installer_key` is greater than the key's generation
   (`/usr/share/sherlockos/installer-key`, from `distro/image/installer-key`), the key keeps its
   own installer: a newer key exists;
3. else, with a keyring of its own (ours, and the bench's throwaway key) and our repository alone,
   never Arch's, it compares the release's `sherlockos-installer` with the key's (`vercmp`): newer,
   it is downloaded, then installed into the key's running system, in memory; the same or older,
   nothing changes;
4. 30 s at most (the download first, the installation only with 5 s left, so that the unit's own
   limit of 45 s never stops pacman half way); whatever happens, the installer starts after it.

Its state, for the window: `/run/sherlockos-installer-update.state`, `result=` `updated`,
`current`, `newer-key`, `offline` or `failed`, a `reason=` and the `version=` that will run.

**The generation.** `distro/image/installer-key` holds a number, written into each key by
`image/build.sh` and into each index by `publish.sh` (`installer_key=`). Raise it in the pull
request that makes `sherlockos-installer` need something a key of the generation before does not
have (a library, a tool, a firmware): older keys then keep their installer.

The bench's mirror holds this run's `sherlockos-installer` one release newer (`pkgrel` + 1, a mark
`/usr/share/sherlockos/installer-bench-update` beside its files): `sherlockos-install-auto` runs the
update from the mirror first, its output kept in `/run/sherlockos-installer-update.log` and copied to
the serial port after (never written there directly: the serial getty hangs the port up as it
starts, and a redirection that fails skips the command), and `install.sh` fails when the key did
not bring its installer up to date. `distro/packages/sherlockos/installer/tests/test-installer-update.sh` (`just test-update`)
tries the rest against a fake repository: an older installer never installed, one asking for a
newer key left, an index of another key or none.

### Beside Windows (ADR 0049, proposed)

| Step | What it does | Destroys data |
| --- | --- | --- |
| `check` | Also: the firmware's variables writable; the disk's EFI partition (lsblk's partitions put back under their disk by PKNAME, as it lists them flat without NAME; its type read from the table with `sfdisk --json`, and file systems with `blkid --probe`, when udev has not probed the disk yet), shared if it has 64 MiB free; BitLocker refused; `ntfsfix --no-action` refuses a hibernated volume (fast startup) or one to be checked, saying what to do in Windows; `ntfsresize --no-action` at the size asked; room for the image and 4 GiB | |
| `shrink` | `ntfsresize --size`, then `sfdisk -N` to the size rounded up to 1 MiB (the start stays), then `ntfsresize --info --force` (the shrink marks the volume for Windows' check at its next start) | yes |
| `partition` | In the largest free space: SherlockOS's own EFI partition first when Windows' is too full, then SherlockOS | |
| `bootloader` | The firmware's entry only: the fallback path stays Windows', marked in `/etc/sherlockos/grub-not-fallback` so that `sherlockos-grub-install` never writes it; each system `os-prober` finds on an EFI partition, and Windows' boot manager on the shared one in any case, gets an entry in `/efi/grub/other-systems.cfg`, which the menu reads last and `sherlockos-grub-config` never rewrites | |

The other steps are those of an erased disk.

Windows is refused, before anything is written, when it is hibernated, uses fast startup, is
marked for a check of its disk, or is encrypted by BitLocker: it must be shut down fully, fast
startup turned off (`ntfsfix --no-action`, then the dry run of `ntfsresize`, never forced). The
only `--force` is the read after SherlockOS's own shrink.

**For the user:** at the first start of Windows after the installation, Windows checks its disk
(chkdsk) once. This is normal: the shrink marks the volume for that check.

### Beside another Linux system (lot S-41)

**The probe** (lot S-41a, `install_engine::others`). `sherlockos-install probe <disk>` also reads
the disk's Linux systems, as root, writing nothing:

| What | How |
| --- | --- |
| Which system | Each file system of the disk mounted read-only a moment, on `/run/sherlockos-install/probe`, without replaying anything (ext4 `noload`, XFS `norecovery`, btrfs from its top, `subvolid=5`, with `rescue=nologreplay`): its `etc/os-release` (or `usr/lib/os-release`), at its top or in one of its first folders, a subvolume such as `@` (Ubuntu, Pop!_OS on btrfs) or `root` (Fedora); snapshots left out. A link is followed inside the file system only, an absolute one from the system's root: never the key's own file. `NAME` gives « À côté de Pop!_OS », `PRETTY_NAME` the details |
| Its layout | The file system's type: ext4 and btrfs on one device may be shrunk; XFS cannot shrink; LUKS (Pop!_OS and Ubuntu encrypt with LVM inside) and LVM are not shrunk by the installer; a file system without `os-release` (another system's `/home`, data) is no system |
| Its least size | ext4: `resize2fs -P` in blocks of `dumpe2fs -h`; btrfs: `bytes_used` of `btrfs inspect-internal dump-super`, a quarter more and 1 GiB |
| Its state | A swap of the disk that blkid names `swsuspend` holds a hibernated memory: every system of the disk is « hibernated ». An ext4 whose state is not `clean`, or whose journal waits (`needs_recovery`), was not shut down cleanly: « unclean ». Neither is shrunk |
| What starts it | Each EFI partition mounted read-only: in each folder of `EFI/`, `shimx64.efi` (shim, then GRUB: Ubuntu, Fedora, Debian, Mint), `grubx64.efi`, `systemd-bootx64.efi` (Pop!_OS, named by the title of its first entry of `loader/entries`), Windows' `bootmgfw.efi`; `EFI/BOOT`, SherlockOS's folder, Pop!_OS's kernels (`Pop_OS-…`) and recovery (`Recovery-…`) left out. A loader goes to the system whose file system's UUID its configuration names (`root=UUID=` of systemd-boot's entries, `search.fs_uuid` of GRUB's `grub.cfg`), else to the system of its folder's `ID`, else of an `ID_LIKE`. An encrypted system takes the name of a loader left over: Pop!_OS encrypted shows as « Pop!_OS » |
| Pop!_OS's recovery | Its FAT partition (« RECOVERY ») and its entry of systemd-boot are kept as they are: it is no system of its own, and nothing of it changes |
| The free space | The largest space of the GPT table no partition holds, aligned on 1 MiB (`sfdisk --json`); none on an MBR table |
| Secure Boot | On when the firmware's `SecureBoot` variable says 1; a system started through shim, or Windows, can start with it on |

The probe's JSON keeps its older fields: `linux`, `loaders`, `free`, `gpt` and `secure_boot` are
new, and read as empty from an older engine. Tests: `cargo test -p install-engine --test others`
makes disk images as Pop!_OS (EFI 1 GiB with systemd-boot, its recovery, ext4, swap), Ubuntu
(shim, ext4, 20 GiB free after it), Fedora (btrfs, subvolumes `root` and `home`), Pop!_OS
encrypted (LUKS), a hibernated swap, an ext4 not shut down cleanly, and free space alone, with
`sfdisk`, `mkfs.ext4 -d`, `mkfs.btrfs --rootdir`, `cryptsetup` and `mkswap`; the file systems are
read by `debugfs` and `btrfs restore` where the machine mounts them.

**The engine** (lot S-41b). The plan does not change: `target.layout.shrink` names the other
system's partition and its new size, and the engine reads its file system (blkid) to know how to
shrink it. The steps beside Windows (above) stay; for a Linux system:

| Step | What it does | Destroys data |
| --- | --- | --- |
| `check` | Refused, before anything is written: a hibernated system (a `swsuspend` swap on the disk); XFS (it cannot shrink), LUKS and LVM (shrink them from the other system's own tools, then install in the free space), any other file system; ext4 not `clean` or with `needs_recovery`, or whose files (`resize2fs -P`) do not hold in the size asked; btrfs on several devices, with errors (`btrfs check --readonly`), or too full (its superblock's `bytes_used`, a quarter more and 1 GiB) | |
| `shrink`, ext4 | `e2fsck -f -p` (what is safe to mend alone; anything worse stops here), `resize2fs` to the size rounded down to 1 MiB, then `sfdisk -N` to the size rounded up to 1 MiB (the start stays: nothing of the system moves), then `e2fsck -f -n`, which reads it whole and changes nothing | yes |
| `shrink`, btrfs | Mounted on `/run/sherlockos-install/target.shrink`, `btrfs filesystem resize` (btrfs moves its data out of the end itself; a shrink it cannot do fails without a change), unmounted, then `sfdisk -N` as for ext4, then `btrfs check --readonly` | yes |
| `partition` | As beside Windows: in the largest free space, after the shrunk partition (Pop!_OS's swap at the end of the disk stays where it is) | |

**The boot** (lot S-41d). `check` keeps what the probe reads of the disk (`others::survey`,
in the journal: `other system: …`, `loader: …`). The disk's EFI partition is shared when it has
64 MiB free and no other system keeps a GRUB of its own in its `/grub` (an Arch Linux whose EFI
partition is its `/boot`), where SherlockOS's goes; otherwise SherlockOS makes its own (512 MiB)
at the start of the free space, as beside Windows. `grub-install` writes `EFI/SherlockOS` and the
firmware's entry « SherlockOS », first in the boot order; the other systems' entries (Pop!_OS's
« Linux Boot Manager », Ubuntu's « ubuntu ») stay, and so do their folders and the fallback path,
marked in `/etc/sherlockos/grub-not-fallback`. `/efi/grub/other-systems.cfg` gets an entry for
each system os-prober finds on an EFI partition (Windows), and for each loader the probe found
that os-prober does not list: shim (`EFI/ubuntu/shimx64.efi`, `EFI/fedora/shimx64.efi`), GRUB,
systemd-boot (`EFI/systemd/systemd-bootx64.efi`, Pop!_OS's), each chainloaded from its EFI
partition by its UUID and named after its system (« Pop!_OS », « Ubuntu »; the name GRUB-quoted).
Pop!_OS's entry starts its systemd-boot, which shows its own menu, its recovery included.

A system updated later may put itself first in the boot order again (Ubuntu's `grub-install`
does): the firmware's boot menu, or its settings, gives SherlockOS back; nothing is lost.

The other system's files are never written but by its own tools' shrink; its UUIDs do not change,
so its `/etc/fstab` and its loader's entries still name it. Beside an encrypted system, or with no
shrink at all, `shrink` is `null`: SherlockOS goes into the free space as it is.

**The window** (lot S-41c, `installer::beside`). The disk chosen is read at once, off the
interface's thread (the key's polkit rule lets `live` run the engine without a password); an
answer for a disk chosen before is left aside. Then:

| Choice | When | What the page shows |
| --- | --- | --- |
| « À côté de Pop!_OS » | A system of the disk: Windows or a Linux one, under its `NAME`; the one whose shrink leaves SherlockOS the most room when there are several | The slider from its least size (its files, a tenth more and 8 GiB, 16 GiB at least) to SherlockOS's least room, at the advised size first; « Pop!_OS : 280 Go · SherlockOS : 64 Go »; the partition shrunk said in salmon; the bars before and after, the system under its own name |
| « Dans l'espace libre » | The disk is not blank | The free space taken, nothing shrunk (`Layout::Beside` without `shrink`); or how much there is and how much SherlockOS needs |
| « Effacer tout le disque » | Always | What is erased, as before |

Chosen by default once the disk is read: beside the system when it can be shrunk, else the free
space when it holds SherlockOS, else the disk erased. A system that cannot be shrunk says why, and
« Suivant » does not act:

| Case | The sentence |
| --- | --- |
| LUKS, LVM | It is encrypted (or in LVM), which the installer does not shrink: free room with its own tools or GParted, then come back and choose « Dans l'espace libre » |
| XFS, another file system | It cannot be shrunk: the free space if there is enough, or another disk |
| Hibernated, not shut down cleanly | Start it, then shut it down completely |
| BitLocker, fast startup, chkdsk | Windows' sentences, as before |
| An MBR table, no EFI partition | Nothing can go beside: erase it, or choose another disk |

The summary says which partition is shrunk to what size, or that nothing is erased in the free
space. When a system kept can start with Secure Boot on (Windows, or one started through shim,
such as Ubuntu or Fedora), or the firmware says it is on, the summary adds that SherlockOS needs
it to stay off to start, and that `sherlockos-secure-boot setup` turns it on again later for
both (`sbctl enroll-keys --microsoft` keeps Microsoft's keys). Tests: `beside` (which system,
which refusal, the free space, the warning) and `tests/render.rs` `beside_linux` (Pop!_OS on its
disk: the default, the slider's least, each refusal, the free space, an answer for another disk).

### Encrypted (ADR 0050, proposed)

`partition` adds a clear `/boot` (ext4, 1 GiB) before SherlockOS's partition; the step `encrypt`
makes that partition a LUKS2 container (Argon2id, AES-XTS) and opens it as
`/dev/mapper/sherlockos`, the passphrase on the standard input only; the system is written
inside. `configure` moves the image's `/boot` onto its partition (and `/etc/fstab`), adds the
`encrypt` hook before `filesystems` (`/etc/mkinitcpio.conf.d/zz-sherlockos-luks.conf`) and
`cryptdevice=UUID=…:sherlockos` to `/etc/kernel/cmdline`; `bootloader` gives
`sherlockos-grub-config` the clear `/boot` (`--boot-uuid`), so that the menu reads the kernels at
its top, GRUB being unable to open the container. The initramfs asks the passphrase, in the
splash once Plymouth's hook is there. A recovery key (eight groups of six digits) goes into a
second slot and is given once to the window (`{"event":"recovery-key"}`), which shows it on the
last page on two lines of four groups, so that no group is cut off on any screen; it is never in the journal.

When the account's password changes, Control Room is to offer changing the disk's too: the two
are separate slots (ADR 0050).

## What an installation writes, and how it changes later

From the first beta of 2027.0.0, an installed system reaches every later release by its updates
(ADR 0052, proposed). Each item written outside a package is in one of three classes:

- **package**: a package owns it, or a package's hook writes it again at each update;
- **migration**: no package owns it; when the repository changes it, the pull request adds a
  migration (`distro/update/migrations/`, `docs/updates.md`) for the systems installed before;
- **never**: written once for this machine; an update may change its format through a
  migration, never its value.

The workflow Migrations refuses a pull request that changes the paths below without a migration or
a line `no-migration: <why>` (`distro/update/check-migrations.sh`).

**Written into the system image** by `distro/disk/build.sh` (the first installation of every
machine), most of it through the recipe it shares with the engine,
`distro/disk/sherlockos-install-recipe` (`docs/disk.md`):

| Item | Where | Class |
| --- | --- | --- |
| The packages of `distro/disk/packages.x86_64` | pacman's database | migration (a package added there is never installed on older systems: put it in the dependencies of `sherlockos-base`, or of a module's meta-package, instead: ADR 0060) |
| Subvolumes `@` (default), `@home`, `@log`, `@cache`, `@snapshots`, `@docker`, `@containerd`, `@swap` | btrfs | migration (one may be added; moving data needs care: `0009-containers` added `@docker` and `@containerd`, `0016-swap` added `@swap`) |
| The swap file `/swap/swapfile` and its fstab line (the installer, not the image) | `@swap` | migration (`0016-swap`, and `0019-swapfile` for a line without its file, through `sherlockos-swapfile`) |
| `/etc/fstab` | `@` | migration |
| `/etc/kernel/cmdline` | `@` | migration |
| `HOOKS` and `SNAPPER_CONFIGS` of `/etc/mkinitcpio.conf.d/sherlockos.conf` (then `mkinitcpio -P`) | `distro/disk/rootfs` | migration (to move into `sherlockos-boot`) |
| `/etc/conf.d/snapper`, `/etc/snapper/configs/root` | `distro/disk/rootfs`, snapper's template | migration |
| `/etc/default/grub-btrfs/config` (submenu, folders on `/efi/grub`) | edited in place; a `backup` file of `grub-btrfs` | migration |
| `/etc/pacman.conf` (`[sherlockos]`, the `Include` of the mirrorlists, `[multilib]` uncommented) | edited in place; a `backup` file of `pacman` | migration (`0010-multilib`) |
| `/etc/pacman.d/sherlockos-mirrors` and its folder `0` | then rewritten by `sherlockos-update` | package (`sherlockos-update`) |
| Units enabled: `snapper-timeline.timer`, `snapper-cleanup.timer`, `grub-btrfsd.service`, `greetd.service` | `/etc/systemd/system` | migration |
| The key's settings copied from `distro/image/profile/airootfs` (`recipe-files.sh`): `/etc/locale.gen`, `/etc/sudoers.d/10-wheel`, `/etc/resolv.conf`, NetworkManager and systemd-resolved enabled, `display-manager.service`, the boot marker and its unit | `@` | migration (the boot marker: to leave installed systems) |
| `/etc/locale.conf`, `/etc/vconsole.conf`, `/etc/X11/xorg.conf.d/00-keyboard.conf`, `/etc/localtime`, `/etc/hostname` | then rewritten by the installer | never (the user's choices) |
| The locales generated, the initramfs of both kernels | `locale-gen`, `mkinitcpio -P` | package (pacman's hooks build them again) |
| The migrations marked applied | `/var/lib/sherlockos/migration` | package (`sherlockos-migrate baseline`) |
| GRUB on the EFI partition (`EFI/BOOT/BOOTX64.EFI`, `/grub`), its menu | `grub-mkimage`, `sherlockos-grub-config` | package (GRUB written again when `grub` or `sherlockos-boot` changes, lot S-25) |

**Written by the engine** (`desktop/install-engine/src/run.rs`, `steps.rs`) on the machine:

| Step | Item | Class |
| --- | --- | --- |
| `partition`, `format-efi` | The GPT table, its two partitions, FAT32 labelled `SHERLOCKOS` | never |
| `identity` | btrfs's new UUID, read with the EFI partition's | never |
| `mount` | Those UUIDs written in `/etc/fstab`, `/boot/grub/grub.cfg`, `/etc/kernel/cmdline` | migration (the files' format) |
| `configure` | `/etc/hostname`, `/etc/locale.conf`, `/etc/vconsole.conf`, `/etc/X11/xorg.conf.d/00-keyboard.conf`, `/etc/localtime`, a new `/etc/machine-id`, the submenu's name in `/etc/default/grub-btrfs/config` | never |
| `configure` | Every migration marked applied (`sherlockos-migrate baseline`) | package |
| `configure`, from the network | Through the recipe: `/etc/pacman.d/sherlockos-mirrors.d/<serial>/sherlockos` naming the release installed, `/var/lib/sherlockos-update/serial` | package (`sherlockos-update` rewrites both from a newer index) |
| `account` | root locked; the user in `wheel`, with `/bin/bash` and the password hashed | never (a new group for users: migration, or a unit of a package, as `docker` given to the members of `wheel` by `sherlockos-containers`) |
| `keyring` | pacman's keyring of the machine, filled with the keys of the keyring packages | package (the keyring packages fill it again) |
| `drivers` | The packages the machine needs, and their files in `/var/cache/pacman/pkg` | package (systems installed before are offered them by `sherlockos-hardware-offer`) |
| `initramfs` | Both kernels' initramfs, with the chosen keyboard | package (pacman's hooks) |
| `initramfs` | `/etc/mkinitcpio.conf.d/zz-sherlockos-autodetect.conf`, `/etc/mkinitcpio.d/linux-lts.preset` | migration |
| `bootloader` | `grub-install`: `EFI/SherlockOS/grubx64.efi` with the firmware's entry « SherlockOS », the fallback `EFI/BOOT/BOOTX64.EFI` | package (GRUB written again by its hook with the same options, lot S-25); the firmware's entry: never |
| `finish` | `/var/log/sherlockos-install.log`, `/var/log/sherlockos/key-*` | never |

| `bootloader`, beside other systems | `/efi/grub/other-systems.cfg`: an entry for each system `os-prober` found, and each loader of another Linux system (lot S-41d) | never (a system added later: run `os-prober` again) |
| `bootloader`, beside other systems | `/etc/sherlockos/grub-not-fallback`: the fallback path is the other system's | never |

| `partition`, `encrypt`, encrypted | The clear `/boot` (ext4), the LUKS2 container, its recovery key in a second slot | never |
| `configure`, encrypted | `/boot` in `/etc/fstab`, `/etc/mkinitcpio.conf.d/zz-sherlockos-luks.conf`, `cryptdevice=` in `/etc/kernel/cmdline` | migration |
| `configure` | GRUB's password hash in `/etc/sherlockos/grub-password`, when the plan gives one | never |
| `configure` | The Wi-Fi joined on the key: its profile in `/etc/NetworkManager/system-connections` (0600, the folder 0700), « The Wi-Fi joined on the key » above | never (NetworkManager's, the user changes it in Control Room) |

## The system image

Since ADR 0055 the key carries no image: `just image` no longer puts the disk's partition into it,
and the engine installs from the network (« From the network » above). An older key that carries
`/usr/share/sherlockos/installer/system.img` (beta 1) still writes it.

## The test

```sh
just test-mirror
INSTALL_MIRROR=distro/tests/output/upgrade/drive.img just test-install distro/output/image/<file>.iso
```

**The bench's mirror** (ADR 0055): the virtual machine never reaches GitHub nor Arch's archive.
`just test-mirror` (`distro/tests/upgrade/prepare.sh`, in the Arch container) writes a drive
labelled `sherlockos-test`: this run's repository signed again by a throwaway key, as a release
behind an index of that key, as GitHub serves them; Arch's packages of the disk's list and the
databases of the date of `distro/arch/snapshot`, as the archive serves them (`arch/<date>/<repo>/os/x86_64`);
the key itself (`test.asc`, `test.fpr`, `test.gpg`); for the store's test (`docs/store.md`), an
application of Arch the disk does not have and a Flatpak test remote (`flatpak/`). `INSTALL_MIRROR` gives it to the key read
only, after the target disk (`BOOT_MIRROR` of `boot.sh`). `sherlockos-install-auto` mounts it and
writes `/run/sherlockos-install/source.conf` with its `file://` addresses and the throwaway key,
which the engine trusts for that installation only. The upgrade test uses the same drive.

`distro/tests/install.sh` makes a blank disk of 96 GiB (sparse: it takes what is written only;
large enough for the swap file, made on a disk with 64 GiB free), boots the key in the bench with that disk
as `/dev/vdb` and `distro/tests/install/erase.json` given through QEMU's fw_cfg
(`opt/org.sherlockos/install-plan`). On the key, `sherlockos-install-auto.service` (in a virtual
machine only, doing nothing without a plan) runs the engine and writes `INSTALL-OK` on the serial
port. The installed disk then boots alone, and its boot marker writes `BOOT-OK`
(`docs/image.md`). Its line `sherlockos: swap` must list `/dev/zram0`, then `/swap/swapfile`
(lot S-40): the marker checks their priorities, 100 and 10; `INSTALL_SWAP_CHECK=0` leaves that
out, for the last preview's key of the upgrade test, which came before the swap file. The bench passes the plan through `BOOT_DRIVE`, `BOOT_FW_CFG` and
`BOOT_MARKER` (`docs/boot-tests.md`).

The bench has no Wi-Fi card: before the engine runs, `sherlockos-install-auto` saves a made-up
network, `sherlockos-bench-wifi`, through NetworkManager as the page saves the one it joins. The
installed disk's boot runs `distro/tests/install/wifi-check.sh` (`BOOT_FW_CFG_SCRIPT`): the
profile is there, `600 root:root` in a folder `700 root`, and NetworkManager lists it; otherwise
no `BOOT-OK` (issue #832). It never connects: a real Wi-Fi network joined, then a first start on
it, is tried on a machine only.

`just test-install-beside <iso>` makes a fake Windows disk in the Arch container
(`distro/tests/install/windows-disk.sh`: Windows' four partitions, an empty NTFS volume, a boot
manager that writes WINDOWS-OK), installs with `beside.json` (NTFS shrunk to 16 GiB), then boots
twice with the firmware's variables kept: SherlockOS from its firmware entry to `BOOT-OK`, then
Windows' entry of GRUB's menu, which shows since there is another system (the keys End, Up and
Enter, pressed through QMP: « Réglages du firmware » comes last) to WINDOWS-OK.

`just test-install-beside-linux <iso>` (lot S-41) makes a fake Pop!_OS in the Arch container
(`distro/tests/install/linux-disk.sh`: a 48 GiB disk as Pop!_OS's installer lays it out, EFI of
1 GiB with systemd-boot's folder, entries and kernels, the recovery partition, the root in ext4
with a user's files and their `SHA256SUMS`, the swap at the end; its « systemd-boot », on
`EFI/systemd/systemd-bootx64.efi` and the fallback path, a small GRUB that checks every file of
the root, then writes POPOS-OK, or POPOS-BROKEN), installs with `beside-linux.json` (the root
shrunk to 16 GiB), then boots SherlockOS from its firmware entry to `BOOT-OK`, and the disk with
new firmware variables: the fallback path, still Pop!_OS's, starts it to POPOS-OK, every file of
its root the same after the shrink (`INSTALL_OTHER_FALLBACK`, `INSTALL_OTHER_MARKER`,
`INSTALL_OTHER_FAIL` of `install.sh`); last, with SherlockOS's firmware variables again, the entry
« Pop!_OS » of GRUB's menu (the one before the firmware's settings) chainloads its systemd-boot,
to POPOS-OK (lot S-41d).

`just test-install-encrypted <iso>` installs `encrypted.json`, then boots the disk: GRUB reads
the kernels on the clear `/boot`, and the splash asks the passphrase (it does not ask on the
serial port). The bench types it on the keyboard through QMP, as an AZERTY keyboard types it,
25 s after GRUB's menu and again every 20 s until `BOOT-OK` (`BOOT_KEYS_DELAY`,
`BOOT_KEYS_EVERY`).

`just test-install-hardware <iso> <bus> [vga]` (lot S-36) installs `erase.json` on a disk plugged
as real machines' are, then boots it alone plugged the same way: `nvme` (`/dev/nvme0n1`), `ahci`
(SATA on q35's controller, `/dev/sda`) or `usb` (`usb-storage` on an xHCI controller, `/dev/sda`),
the plan's target changed to match (`INSTALL_BUS`); with QEMU's standard VGA or `virtio`
(virtio-gpu, `INSTALL_VGA`). What it proves: the engine names the partitions of each kind of disk
(`nvme0n1p1`), the initramfs built on the key finds the disk when it is not virtio, and GRUB
starts from it. The bench takes `BOOT_DRIVE_BUS`, `BOOT_IMAGE_BUS` and `BOOT_VGA`
(`distro/tests/boot.sh`).

The CI job `install` (`.github/workflows/ci-distro.yml`, after `image`) runs the four first ones;
the job `install-hardware`, beside it, three more on their own machines: NVMe with virtio-gpu,
SATA, USB (one installation each, about the time of `test-install`), each from its own copy of the
bench's mirror (`just test-mirror`, `INSTALL_MIRROR`). `publish` waits for both. The serial logs
and screenshots are in the `install` artifact, kept 3 days. The test account is `bench`, full name
« Camille Martin », password `sherlock`: on the bench's disk only. `just test-journey` then logs in
with it on that disk (`docs/user-journey.md`).

## Not done yet

- The window saying that a newer key exists (`result=newer-key`), and offering to start again on
  the newer installer once the Wi-Fi is joined.

- The Wi-Fi networks listed on the network page (the window says to plug a cable for now).
- Beside a system encrypted by LUKS, or in LVM, shrunk by the installer itself (the window
  points to the free space for now).
- The real machines: ASUS ROG Strix G17 G713IM, ASUS Zephyrus G14 (2024).
