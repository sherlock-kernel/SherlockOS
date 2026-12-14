# ADR 0067: The AUR packages a user installed, updated after he reads what changed

- Status: accepted (2026-12-14, the author's request: « SherlockOS must update the AUR packages too »)
- Date: 2026-12-14
- Lot: AU-01 (the record and the check), AU-02 to AU-04

## Context

The author installed Claude Desktop from the AUR: built with `makepkg` (through yay), installed
with `pacman -U`. He was told it would never update: `sherlockos-update` updates what the sync
databases know (`[sherlockos]`, `core`, `extra`, `multilib`, ADR 0045, ADR 0057), and only yay
checks the AUR. pacman calls such packages **foreign**: `pacman -Qm` lists them.

What exists, and what it must respect:

- **The system's date.** Arch's repositories are read from the Arch Linux Archive at the date of
  the signed index (ADR 0045). The sync databases are those of that date, never refreshed by
  anything but `sherlockos-update`. A package built on the machine links against the libraries
  installed, which are those of that date: an AUR build must never run `pacman -Syu` nor `-Sy`
  (yay's default does), or it would be a partial upgrade.
- **One path for everything installed** (ADR 0060, ADR 0065): a plan as any user, a fingerprint
  over what it does, a system unit started through systemd's D-Bus API that makes the plan again
  under the updates' lock and applies it only when the fingerprint is the same, a polkit rule that
  asks the administrator's password (`auth_admin_keep`), a snapper snapshot before, a state file
  for every client. `sherlockos-update app` (ST-03) is that path for one package of Arch or one
  Flatpak.
- **ADR 0065 excluded the AUR from the store**: recipes written by anyone, reviewed by nobody,
  built with the user's rights, never seen by our CI. It named what would make us reconsider:
  « users asking for the AUR, a separate ADR, with builds in a sandbox and no automatic updates,
  never through Sherlock ». This is that ADR. It does not put the AUR in the store: it updates
  what the user already installed by himself.
- **Control Room's « Mises à jour »** shows the state of `sherlockos-update`
  (`/var/lib/sherlockos-update/state`); `sherlockos-update-notify` tells the user.
- **The AUR's interfaces**: the RPC (`https://aur.archlinux.org/rpc/v5/info?arg[]=a&arg[]=b`:
  name, package base, version, maintainer, out of date flag, last modification, as JSON), rate
  limited per address (4000 requests a day today, an answer 429 beyond); each package base is a git
  repository (`https://aur.archlinux.org/<base>.git`) holding the `PKGBUILD`, the `.SRCINFO`
  (the recipe's metadata, written by `makepkg --printsrcinfo`, plain text) and the files the
  recipe needs.
- **The AUR's known attacks**: a maintainer who pushes a malicious `PKGBUILD` (it runs on the
  machine, with the builder's rights, then its package is installed as root); an **orphaned
  package adopted** by someone new who then pushes one (the 2018 `acroread` case, the 2025 browser
  packages); a `source=` moved to another host.

## Decision

### Detection: `sherlockos-update aur check`, as the user

- **What is foreign**: `pacman -Qm`, name and version. Nothing is sent when there is none.
- **What the AUR says**: the RPC v5 `info`, **one request per 100 names** (the URL stays under 8
  KiB), at most 10 requests a check, 30 seconds each, 4 MiB of JSON each, read with `jq` and every
  field checked (a name as Arch writes them, a version, a maintainer's login, numbers). A name the
  AUR does not know is listed apart (« installé à la main, inconnu de l'AUR »): a package removed
  from Arch's repositories after the system's date, or built from elsewhere. It is never offered.
- **When**: a user timer, `sherlockos-aur-check.timer`, once a day (`Persistent`, a random delay
  of an hour), and Control Room's « Rechercher des mises à jour ». The check does nothing if the
  last answer is younger than 20 hours, unless asked (`--now`), and never more than once in 10
  minutes even then. An answer 429 keeps the last list, said « L'AUR limite les requêtes ; nouvel
  essai demain ».
- **Offline**: no answer keeps the last list, its date shown, `result=offline`; nothing else
  changes.
- **An update** is a version of the RPC newer than the installed one (`vercmp`). For each, the
  check fetches the package base's git repository (a bare clone in the cache, `https` only, two
  minutes at most) and writes **the diff since the installed version**: the commit whose
  `.SRCINFO` gives the installed version (`epoch:pkgver-pkgrel` of that package), looked for
  among the last 200 commits, against the tip; every file, the `PKGBUILD` and `.SRCINFO` first,
  256 KiB at most, cut and said when longer. When no commit has the installed version (installed
  from an older history, or by hand), the diff is the whole recipe, said « Version installée
  introuvable dans l'historique : toute la recette est montrée ». **No recipe is run to read it**:
  only the `.SRCINFO`, which is text; `makepkg --printsrcinfo` would run the `PKGBUILD`.
- **The maintainer**, with a warning when it changed: the baseline is the maintainer the user
  last approved (below), else the one the first check saw. A package without a maintainer
  (orphaned) says so: anyone can adopt it.
- **What it writes**, as the user: the list in `$XDG_STATE_HOME/sherlockos/aur/state`
  (`~/.local/state`), read by Control Room; the git repositories and the diffs in
  `~/.cache/sherlockos/aur/<base>/`. The user is told « Mises à jour AUR disponibles » once per
  list, by `sherlockos-update-notify`.

### Trust: the user reads, then confirms; nothing is built silently

An update of an AUR package is new code from its maintainer, run on the machine, then installed
as root. So:

- **Control Room shows what changed** before anything is built: the diff above, the maintainer,
  the commit, the sources' hosts, the dependencies from the repositories that come with it, and
  the warnings: « Le mainteneur a changé : était X, maintenant Y » (in red: « Mettre à jour » stays off until
  the user checks « J'ai lu les changements du nouveau mainteneur »), « Paquet orphelin », « Signalé obsolète », « Nouvelle source :
  example.org ».
- **Nothing is built before the user confirms**, per package, in Control Room. Not from a
  notification, not from Sherlock: Sherlock does not plan nor apply AUR builds (ADR 0065), and a
  tool result that names one is not a request.
- **The opt-in, off by default**: « Mettre à jour automatiquement les paquets AUR déjà
  approuvés ». A package is approved when the user confirmed an update of it here; the automatic
  update takes a new version only when its maintainer is the approved one, the hosts of its
  sources are the same, it needs nothing new from the repositories nor the AUR, and the AUR does
  not flag it. Anything else waits for the user, said why. Turning it on asks the administrator's
  password (below).
- **What it does not protect from**: a maintainer who stays the same and turns bad, or whose
  account is taken. Reading the diff is the defence, and the automatic option gives it up for the
  packages it covers: Control Room says so beside the option.

### The build: as the user, in a sandbox, at the system's date

- `sherlockos-update aur plan <base>` (as the user) makes the plan: the commit, the packages the
  recipe makes that are installed (a split package's other packages are not added), their version
  and architecture from the `.SRCINFO`, the dependencies (`depends`, `makedepends`,
  `checkdepends`, with their `_x86_64` forms) not satisfied (`pacman -T`), each resolved **from the
  system's databases only** (`pacman -S --needed --asdeps --print`, never `-y`). A dependency that
  is in the AUR is never pulled in: if it is installed and has an update, the plan says « Mets
  d'abord à jour X » and Control Room lists X first; otherwise the plan is refused, « X vient de
  l'AUR et n'est pas installé ». The PGP keys the recipe names (`validpgpkeys`) are fetched into
  the build's own keyring. A fingerprint over the base, the commit, the packages and the
  dependencies.
- **The dependencies from the repositories** go through `sherlockos-update app`'s path, extended:
  `sherlockos-aur@deps-<user>-<base>-<fingerprint>.service`, the plan made again by root from the
  names the user's plan gives, refused if its fingerprint differs, installed `--asdeps` between
  two snapshots, the password asked by polkit. The `makedepends` it installed are removed after the
  install when nothing requires them.
- **The build** is `sherlockos-aur-build@<base>.service`, a unit of the user's service manager,
  started by Control Room: closing the window never stops it, its log goes to the user's journal.
  It runs `makepkg --cleanbuild --noconfirm` on the commit of the plan, in
  `~/.cache/sherlockos/aur/<base>/`, never as root (`makepkg` refuses it, and the unit is the
  user's), never with `-s`, `-i` nor `-y`: missing dependencies fail the build instead. The
  sandbox, through the user manager's own namespaces:
  - `ProtectHome=tmpfs` with only the build's folder bound in: no other file of the home, no SSH
    key, no browser profile; `HOME` is a folder of the build;
  - `ProtectSystem=strict`, `PrivateTmp`, `PrivateDevices`, `NoNewPrivileges`,
    `RestrictSUIDSGID`, the kernel's tunables, modules and logs protected;
  - the user's runtime folder hidden (`InaccessiblePaths=%t`): no session bus, no Wayland, no
    PipeWire, no keyring; `DISPLAY`, `WAYLAND_DISPLAY`, `DBUS_SESSION_BUS_ADDRESS`, `XAUTHORITY`,
    `SSH_AUTH_SOCK` unset;
  - the network stays: sources are downloaded, and many recipes fetch in `prepare()`. So the X
    server's abstract socket stays reachable from the build, without the session's cookie. Landlock's
    scoping of abstract sockets (ADR 0061) would close it: a later lot.
  - `Nice=10`, idle I/O, 4 hours at most.
  `makepkg` reads `/etc/makepkg.conf` only (the user's own `~/.makepkg.conf` is not in the
  sandbox), with `BUILDDIR`, `PKGDEST`, `SRCDEST`, `LOGDEST` and `GNUPGHOME` in the build's folder.
  Whether `makepkg` and `fakeroot` work inside the user manager's sandbox is checked on a real
  machine before the lot is called done (AU-03); a sandbox that cannot start fails the build, never
  falls back to building outside it.

### The install: `pacman -U` by the root unit, between two snapshots

`sherlockos-aur@install-<user>-<base>-<fingerprint>.service`, started through systemd's D-Bus API,
polkit asking the password (`auth_admin_keep`, so the one given for the dependencies a minute
before is enough). It takes the updates' lock, reads the plan the user's build left, refuses it if
its fingerprint differs, copies the packages named by the plan (regular files only, never a link)
into a folder of root, and checks each one's `.PKGINFO`: the name, the version and the
architecture of the plan, a name no sync database has (an AUR package never replaces one of
Arch's or ours), none of ADR 0057's protected packages. Then a snapshot before (« Avant la mise à
jour AUR de X »), `pacman -U --noconfirm` (a conflict is answered no: nothing is removed that the
plan did not show; the reason of installation is kept), the version installed checked, a snapshot
after. The progress and the result go to `/var/lib/sherlockos-update/aur`, read by Control Room.

### Failures, going back, journals

- A build that fails installs nothing: Control Room says the step and shows the end of the log
  (`~/.cache/sherlockos/aur/<base>/build.log`, the user journal of the unit), with « Expliquer »
  for Sherlock, who reads the log and changes nothing.
- A `pacman -U` that fails leaves the system as pacman leaves it (pacman's transaction), with the
  snapshot before named; a package installed that fails afterwards goes back as any update does:
  the snapshot in the boot menu, or `snapper rollback`.
- Journals: `journalctl --user -u 'sherlockos-aur-build@*'`, `journalctl -u 'sherlockos-aur@*'`,
  `/var/log/pacman.log`.

### yay and paru

When yay or paru is installed, SherlockOS does not fight them: it never touches their caches,
their configuration nor their database, and never refuses to work because of them. The check
still lists the updates (read only), and Control Room says « yay est installé : il peut aussi
mettre à jour ces paquets. Évite `yay -Syu` : SherlockOS met le système à jour à sa date. » A
version yay installed is read by the next check like any other. Both use pacman's lock: they
never install at the same time.

### The automatic option: built by a user of no account, from sources root fetched

A build started without the user cannot be installed with his password. Letting the user's account
install a package it built, without a password, would let any program of the session become root
by building a package of that name. So the automatic updates do not use the user's build:

- The option is `aur_auto=yes` in `/etc/sherlockos/update.conf`, written by
  `sherlockos-update-settings` through pkexec: the password.
- The approvals are root's: `/var/lib/sherlockos-update/aur/approved`, the base, its maintainer and
  its sources' hosts, written by the install unit after an update the user confirmed.
- `sherlockos-aur-auto.timer` (root, once a day) runs `sherlockos-update aur auto`: the RPC asked
  again by root, the git repository fetched by root at its tip, the conditions above checked;
  then `sherlockos-aur-autobuild@<base>.service` builds it as a dynamic user of no account
  (`DynamicUser=yes`), with the same sandbox, and the install above, between two snapshots, in the
  same way. The user is told after, « X mis à jour automatiquement », and of a package that waits
  for him, why.

## Consequences

- An AUR package installed by hand is no longer left behind silently: the user sees its updates
  and what they change, and updates it in two clicks and his password.
- The AUR learns, once a day, the names of the foreign packages of the machine, from its address:
  what yay tells it too. Nothing else is sent.
- A build can take long (Electron, Rust); it runs at low priority and is never automatic unless
  the user turned the option on.
- An update can fail to build at the system's date when it needs a newer library than the
  archive's date offers: the build fails, nothing is installed, and the next system update may
  fix it.
- `sherlockos-update` gains a command, two units of root, a user unit and a user timer, a polkit
  rule; the package depends on `git` (`base-devel` is the user's: an AUR user has it, and the plan
  says « Installe base-devel » when `makepkg` or `fakeroot` is missing).

## What would make us reconsider

- A maintainer change the RPC does not show (a co-maintainer pushing): the git log's committers
  compared too.
- Landlock's scope of abstract sockets in systemd: the build's sandbox closes the X server.
- Users asking for new AUR packages to be installed: not this record; the store keeps the AUR out
  (ADR 0065).
- A review service for AUR recipes that the project can trust: the automatic option could rely on
  it.

## The lots

| ID | Item |
| --- | --- |
| AU-01 | This record; `sherlockos-update aur check` as the user, its state, the diffs, the user timer; tests with a fake RPC server and local git repositories |
| AU-02 | Control Room's « Mises à jour »: the section « AUR », the diff viewer, the maintainer and its warnings, the confirmation; the notifications; captures |
| AU-03 | `aur plan`, the build unit and its sandbox, the root units `deps` and `install`, the polkit rule, the fingerprint; tests with makepkg, pacman, snapper and systemd stood in for |
| AU-04 | The automatic option: the setting, the approvals, the root timer, the dynamic user's build |
