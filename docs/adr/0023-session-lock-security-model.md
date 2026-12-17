# ADR 0023: Security model of the session lock

- Status: accepted (the author decided the two open questions on 2026-11-26, after the
  security review of lot D-25a); amended by lot D-24e (the frozen frame under the curtain,
  accepted: approved by the author on 2026-11-27), by lot D-25j (Ctrl + Alt + Backspace
  ignored while locked, accepted: approved by the author on 2026-11-28) and by lot Q-293
  (`ptrace_scope` back to 0, the memory of the programs that see the password closed by the
  programs themselves, accepted: decided on the author's rule of 2026-12-15, a game starts with
  no tinkering)
- Date: 2026-11-26
- Lot: D-25a

## Context

Lot D-25 brings the session lock. A lock screen is only worth something if nothing gets
around it: no window may be seen or reached while the session is locked, and the session
must stay locked whatever happens to the program that draws the lock screen. The author
decided (lot D-25, 2026-11-26) that the lock rests on the `ext-session-lock-v1` standard,
applied strictly by our compositor, and on PAM for the password: no password check of our
own, nothing stored.

`ext-session-lock-v1` splits the work: the compositor locks and hides, a client (the lock
screen) shows the screen and asks for the password, then ends the lock with
`unlock_and_destroy`. Smithay 0.7 implements the protocol (`wayland::session_lock`), but leaves
the policy to the compositor, and has two gaps for a strict use:

- it calls `SessionLockHandler::unlock` on `unlock_and_destroy` from **any** lock object, even
  one the compositor refused (`finished`), and even after posting the `invalid_unlock` error;
- `new_surface` does not say which lock a surface belongs to.

## Decision

**The compositor holds the lock; the client only draws it.**

1. **What is shown.** From the moment the session locks, each screen shows only its lock
   surface, in front of the plain background of the system screens (`sherlock_ui::lock`), or
   that background alone while it has none. No window, anchored surface (bar, dock,
   notifications, launcher), menu, Mission Control, closing animation or screenshot area is
   drawn: `render::items` returns the lock's items before building anything else. The
   compositor's own on-screen display of the volume and brightness keys stays in front.
   Screenshots go through the same items, so a capture can only show the lock.
2. **`locked` is sent after the frame.** The lock is confirmed to the client only once every
   screen has shown a frame built while locked (at the vertical blank in the real session).
   While the console is away, nothing is drawn, so the confirmation waits for it to come back.
3. **What reaches the input.** The keyboard focus can only be a lock surface (that of the
   screen under the pointer); `set_keyboard_focus` is the only place that sets it, and it
   ignores any other target while locked. The pointer only reaches the lock surface under it;
   pointer grabs, menus, gestures in progress, Mission Control and the screenshot area are
   cancelled at the lock. Touchpad gestures are dropped. The compositor's shortcuts are off,
   except:
   - Ctrl + Alt + F1 to F12, the console switch: the session stays locked on its console;
   - the volume and brightness keys (not the players);
   - Enter on the rescue screen (below).
   Power off and sleep through the power button belong to logind, not to the compositor.
   Ctrl + Alt + Backspace, which stops the compositor, does nothing while locked (amendment
   of lot D-25j, below): it goes to the lock surface as a Backspace.
4. **Only the lock that holds the session ends it.** The requests of `ext_session_lock_v1` go
   through our own dispatch before smithay's: `unlock_and_destroy` is refused with
   `invalid_unlock` (a protocol error, which disconnects the client) unless it comes from the
   lock the compositor accepted and confirmed. A surface created on a lock that was refused is
   never shown nor given input.
5. **Who may lock: only our lock program** (the author's decision of 2026-11-26). The
   compositor starts the lock program itself and opens its Wayland connection itself: a socket
   pair, one end plugged into the display (`insert_client`), the other handed to the program
   through `WAYLAND_SOCKET`, inherited by it alone. It recognizes the program by that
   connection (its `ClientId`), never by a pid, which a process of the session could take over
   once the program is dead. Only the connection of the last program started, alive, may lock,
   the session locked or not; any other client's `lock` is refused (`finished`), so a program
   of the session cannot show a lock screen of its own either. When the program dies or ends,
   its connection is forgotten and closed. `swaylock`, the rescue, is started the same way. A
   second lock while one is held is refused.
6. **The client dies, the session stays locked.** If the lock object goes away without
   `unlock_and_destroy` (crash, kill, disconnection), the session stays locked on the plain
   background, and the compositor starts the lock program again (`sherlockos-lock`), after a
   pause of 500 ms. A lock given up before `locked` takes its surfaces with it: they are no
   longer drawn nor given the keyboard. A program that ends without locking, or does not lock within 10 seconds,
   counts as a failure. After 3 failures in a row, it starts the rescue mode of the same program
   (`sherlockos-lock --rescue`, lot D-25c: a plain field, PAM as in the normal mode, in
   software), 3 times, through the same connection the compositor opens; then `swaylock` if it
   is installed; only then it draws a screen itself, which cannot unlock: « Verrouillé », and
   Enter to try the programs again. The counter starts again at each unlock.
7. **The password** is checked by PAM only, in the lock program, for the user of the session
   only (lot D-25a2). The compositor never sees it.
   The program's text field never holds the password while hidden (lot D-25m): it holds one
   mask per character, and the edits are applied to the password, kept in a `Secret` wiped on
   drop; only the characters typed, one by one, pass through iced, in wiped strings. One PAM
   check at a time: a check that hangs holds back the next tries until its thread ends.

## Consequences

- A crash of the lock screen never shows the desktop: at worst the user sees the rescue
  screen, and gets out of it with Enter, or another console.
- If the compositor stops or crashes while locked, the logind session ends (amendment of lot
  D-25j, below): nobody gets back the console it was started from.
- `swaylock` started by hand, or any other lock screen, cannot lock the session: only Super + L
  and the triggers of the compositor do, with our program. A program of the session cannot
  show a fake lock screen through the protocol.
- The lock program exits cleanly only after PAM accepted the password: the toolkit
  (`exwlshellev`) sends `unlock_and_destroy` on every clean exit, so an error must never end it
  cleanly (it aborts, and the compositor keeps the session locked).
- Within the session, a process of the user could trace the lock program and the compositor,
  and read the password in their memory (`kernel.yama.ptrace_scope` at 0 on Debian). Lot D-25k:
  both make themselves non-dumpable at start (`PR_SET_DUMPABLE` at 0, through rustix; the
  compositor in the real session only), which also closes `/proc/<pid>/mem` to the user and
  stops core dumps, the lock screen setting `RLIMIT_CORE` to 0 too, since it aborts on a panic;
  and `distro/sysctl.d/60-sherlockos-ptrace.conf` sets `ptrace_scope` to 1, which
  `just install-session` prints the command to install. The login screen (D-24) is to get the
  same call once its lot is merged. *Superseded by the amendment of lot Q-293 (below):
  `ptrace_scope` is 0, and the lock screen, the login screen, the password sheet and the
  compositor are not dumpable from their `execve` on.*
- The protocol is applied by smithay plus our checks: a new version of smithay that changes
  `session_lock` must be read again against this ADR.
- The author tries the lock on the reference laptop before the merge (rule 9): killing the
  lock screen, plugging a screen in, switching console, going to sleep.

## Amendment: the frozen frame under the curtain (lot D-24e, 2026-11-27, accepted)

The author asked for a lock that comes like macOS's: no plain blue screen, the lock screen
coming over the desktop. Point 1 and point 2 change as follows; nothing else does.

- **When the session locks**, before anything else, the compositor draws each screen as it is
  into a texture of its own (the frame the user sees at that moment), then locks. For
  `CURTAIN` (400 ms, `sherlock_ui::lock`), each screen shows that frozen frame, and the curtain
  (the picture of the lock screen, `desktop_config::lock_background`) coming down over it from
  the top. The frozen frame is a still picture: no window, surface or buffer of a client is
  drawn, nothing of it updates, and the input goes to the lock as before (point 3).
- **Once the curtain is down**, the frozen frames are dropped (`refresh_curtain`): from then
  on, a locked screen shows only its lock surface in front of the curtain, or the curtain
  alone while the lock program has drawn nothing. A lock program slow to come, or one that
  dies, leaves the curtain down; never the desktop, frozen or alive.
- **`locked` is sent** only once every screen has shown a frame built with the curtain down
  (`lock_frame_complete`): the frames of the descent do not count. The screens dark have
  nothing to show: the curtain is down at once, nothing is frozen.
- **Unlocked** (point 4 unchanged: only the lock that holds the session ends it), the
  curtain goes up off the live desktop in `CURTAIN`: the desktop is drawn again only after
  the unlock was accepted.

What this costs: what was on the screens stays on them 400 ms longer, as a still picture under
the curtain. It is what the user saw at the moment of locking, and it is never drawn again
after the curtain is down; a screenshot taken in those 400 ms shows it too, as the screens do.
The texture lives in the compositor's memory only, freed once the curtain is down.

The tests: `tests/session_lock.rs` (the desktop frozen before the lock, the curtain only while
it comes down, no `locked` before it is down, a slow lock program leaves it down, the desktop
drawn again only once unlocked) and `tests/curtain.rs` (the board, drawn in software).

## Amendment of lot D-25j (2026-11-27, accepted: the author approved it on 2026-11-28)

The security audit of 27/11 (point 1) found that Ctrl + Alt + Backspace while locked, kept by
the decision of 2026-11-26, does not only close the session: started from a text console (the
documented way before greetd), the compositor gives back that console, already logged in, and
the lock is bypassed; a crash of the compositor does the same. Under greetd, anyone at the
machine could also close the session and lose the user's work.

- While locked, Ctrl + Alt + Backspace is not a shortcut: it goes to the lock surface as a
  Backspace. The console switch stays, and so does the rescue screen's Enter. Unlocked, it still
  stops the compositor, the way out when nothing answers.
- The compositor creates a file when the session locks and removes it at the unlock: the one
  `SHERLOCKOS_LOCK_MARK` names, `$XDG_RUNTIME_DIR/sherlockos-locked` in `sherlockos-session`.
  If the compositor ends, however it ends, while that file is there, `sherlockos-session` ends
  the logind session (`loginctl terminate-session`), or without one kills the process that
  started it, instead of giving back its console.
- A process of the user could remove that file, or the compositor: it already runs as the user,
  in the session; this protects the session from someone at the keyboard, not from the user's
  own programs (see the point on `ptrace` above).

## Amendment of lot Q-293 (2026-12-15, accepted): `ptrace_scope` at 0, the memory closed by each program

### Context

On 15 December, on the author's hybrid laptop, HoYoverse's launcher (HoYoPlay, `HYP.exe`, under
GE-Proton through Heroic and umu) could no longer start its game: its telemetry said
`hyp_create_process_ret ret:false process_handle 0` for `PetitPlanet.exe`, Wine logged nothing,
and `sysctl kernel.yama.ptrace_scope=0` fixed it at once.

Scope 1 lets a process trace, open `/proc/<pid>/mem` of, or `process_vm_readv` into, only its
own descendants, or a process that named it with `PR_SET_PTRACER` (`yama_ptrace_access_check`,
`security/yama/yama_lsm.c`). Wine names exactly one: each process names wineserver
(`prctl(PR_SET_PTRACER, server_pid)` in `server_init_process`, `dlls/ntdll/unix/server.c`, « work
around Ubuntu's ptrace breakage »). Windows software expects any process of the user to open
another with `PROCESS_VM_READ | PROCESS_VM_WRITE`: launchers that create their game suspended
and write into it, anti-cheats that watch the launcher or the game, overlays, mod loaders,
injectors (HoYoPlay, Battle.net, the EA app, Ubisoft Connect, Steam's overlay). Under Wine their
Linux processes are not each other's ancestors, and inside the Steam Linux Runtime's containers
even wineserver's exception depends on its pid being seen from there. The exact call that failed
was not traced; the fix was proven on the machine.

Why it showed only then: `60-sherlockos-ptrace.conf` has been in `sherlockos-compositor` since
lot S-12 (28 November), and Yama's own default is 1 (`ptrace_scope = YAMA_SCOPE_RELATIONAL`),
so Arch's kernel was already at 1 without our file; the comment of D-25k, « Arch's kernel leaves
it at 0 », was wrong. The scope did not change on 15 December: what changed is most likely
the launcher or its game (a new title, a new version of the launcher or of its protection).

### Options

- **(a) Scope 0, the sensitive programs not dumpable.** What Fedora ships
  (`elfutils-default-yama-scope`) and the gaming systems built on it (Bazzite, Nobara). A
  process that is not dumpable cannot be traced, nor its memory opened, by a process of the same
  user without `CAP_SYS_PTRACE` over it, whatever Yama says: `__ptrace_may_access`
  (`kernel/ptrace.c`) refuses once the uids match but the target is not dumpable
  (`get_dumpable(mm) != SUID_DUMP_USER && !ptrace_has_cap(mm->user_ns, mode)` up to Linux 6.x,
  `task_still_dumpable` since), before the security modules are asked. `PTRACE_ATTACH`,
  `/proc/<pid>/mem` and `process_vm_readv` (`mm_access`), `pidfd_getfd`, `/proc/<pid>/environ`
  all go through it. A process of the user that makes a user namespace holds
  `CAP_SYS_PTRACE` only in that namespace, not over a process of the initial one.
- **(b) Scope 1, Wine and Proton exempted.** `PR_SET_PTRACER_ANY` must be called by each
  traced process: a wrapper or an `LD_PRELOAD` in every Wine process, under umu,
  pressure-vessel, Heroic, Lutris, Steam, Bottles, each with its own way to start Wine, broken
  by any of them. `CAP_SYS_PTRACE` on wineserver is broad (any process of any user), is lost in
  the Steam Linux Runtime's containers, and is not where the failing call is made.
- **(c) Scope 1 on the desktop, 0 in the game mode.** The desktop's games (Heroic, Lutris,
  Steam on the desktop) would still break; a sysctl is system-wide and would follow the last
  session opened.

### Decision

**(a).** `60-sherlockos-ptrace.conf` sets `kernel.yama.ptrace_scope = 0`. The programs that see
the password close their memory themselves, at two levels:

1. **From the `execve` on.** Their files are installed mode 0711 (`_install_private_programs`,
   `distro/packages/sherlockos/PKGBUILD`): the user runs them, cannot read them. The kernel
   then makes the new image not dumpable before its first instruction (`would_dump` marks
   `BINPRM_FLAGS_ENFORCE_NONDUMP`, and `begin_new_exec` sets the dumpable state to
   `suid_dumpable`, 0 or 2, never the owner's), so no race at the start lets a process attach
   or open `/proc/<pid>/mem` before the program closes it.
2. **In the program.** `system_services::private_memory::keep` (`PR_SET_DUMPABLE` and
   `RLIMIT_CORE` at 0, then `TracerPid` read): for a build by hand, whose file is readable. A
   program traced before that, or that cannot close its memory, stops before any password.

The programs: the compositor (every key, `compositor::keep_memory_private`, which also holds
Sherlock's consent broker, `consent.rs`), the lock screen (`sherlockos-lock`, rescue mode
included), the password sheet (`sherlockos-auth`: polkit's passwords, NetworkManager's
secrets, lot UX-05, and the keyring's and GnuPG's passwords as gcr's prompter, lot UX-04), the
login screen (`sherlockos-greeter`, which runs as greetd's user and was already out of the
user's reach). `gcr-prompter`, GNOME's dialog that the bus starts where the sheet does not run
(the game mode), is not ours.

Not made non-dumpable, on purpose:

- **The programs that call the portals or are recognised by their executable.**
  xdg-desktop-portal opens `/proc/<pid>/root` of its caller to tell a Flatpak, and fails for a
  process it may not read; the compositor reads `/proc/<pid>/exe` to recognise `sherlockd` and
  the portal backend. So `sherlockd`, the portal backend, the Games interface, Lab, Control Room
  and Evidence stay dumpable.
- **The Games interface in the game mode** is the polkit agent of that session (lot J-60): its
  password passes through a dumpable process. Its file chooser goes through the portal; moving
  the game mode's agent into `sherlockos-auth` is a lot of its own (to plan).
- **The other secrets of applications** (a Wi-Fi password typed in the bar, a server's password
  in Evidence, an SSH key's passphrase in Inquiry): as on every desktop where the user's
  processes trust each other (Fedora, GNOME, KDE), a process of the user can already read the
  user's files, change `~/.bashrc` or the session's environment; scope 1 did not close those
  ways either. ssh-agent closes its own memory, as ours do.
- **`swaylock`**, the lock's last fallback (point 6): not ours, dumpable, and not shipped by
  SherlockOS; used only where the user installed it, after six failures in a row of
  `sherlockos-lock`. A process of the user that kills the lock screen six times reaches it (it
  could under scope 1 too) and could now read it: dropping `swaylock` from the chain, or
  starting it only when its file is not readable, is to plan.

### Consequences

- Games and Windows launchers under Wine and Proton work as on Fedora; debuggers attach to a
  running program of the user again (`gdb -p`, `strace -p`, `py-spy`), except to the four above.
- An update fixes installed systems with no step from the user: the package's new file is
  applied by pacman's hook of systemd (`25-systemd-sysctl.hook`) during the update, and the
  migration `0018-ptrace-scope` applies it again and removes the copy of a development install
  in `/etc/sysctl.d` (`docs/updates.md`).
- The four programs cannot be read by the user (`ldd`, `strings`, copying them): their sources
  are public, the package can be read by root.
- Their `/proc/<pid>/*` files belong to root: tools of the user (`ps -o`, system monitors) see
  less of them, as of `sudo`.
- Their executable (`/proc/<pid>/exe`), their environment, their maps and their descriptors are
  closed to the user's processes (`PTRACE_MODE_READ`); their name (`comm`), `status`, `stat` and
  `cmdline` stay readable. What named one of them by its executable took it for another program:
  `sherlockd` refused every action of Sherlock, the compositor's consent socket seen as held by
  another program (lot Q-319, ADR 0031's amendment). A program of the session recognises them
  by their name and by the socket they serve, never by `/proc/<pid>/exe`; the journey makes a
  consent round trip against the real compositor.
- Tested: `system_services::private_memory`'s tests (a child made private, its memory refused to
  its own parent); the boot test of an installed system (`ptrace_scope` 0, the login screen and
  its compositor not dumpable, their files mode 711); the user's journey (while locked, the lock
  screen, the compositor and the password sheet not dumpable and their memory refused to a
  process of the user, which reads the memory of another of its processes, as Wine does); the
  migration's test.

### What would change our mind

- A way to run the Windows launchers without one process of the user reading another's memory:
  none is known.
- A portal that recognises a caller without reading its `/proc/<pid>/root` (by `SO_PEERPIDFD` and
  the cgroup alone): the Games interface could then close its memory too.

## What would change our mind

- A crash of the compositor itself ends the session, and with it the lock: that is the case of
  every Wayland session. A watchdog that restarts the compositor locked would be a lot of its
  own.
