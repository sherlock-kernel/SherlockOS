# ADR 0031: The consent broker, its window drawn by the compositor, and the reinforced consent

- Status: accepted (2026-11-28)
- Date: 2026-11-28
- Lot: A-11

## Context

ADR 0011 puts a consent broker in front of every tool call of Sherlock, with the consent window
drawn by the compositor, and leaves the form of the reinforced consent of the destructive level
to this lot. ADR 0015 gives each tool its level; rule S2 (`docs/sherlockd.md`) makes a read that
reaches outside the machine an action. What attacks it: the model, obeying an instruction hidden
in a file, a page or a tool result; a Wayland client, which would imitate the window, click on it
or cover it; a broker that fails open when something goes wrong.

## Decision

**In `sherlockd`, one path.** `McpServers::call`, the only public way to a server's
`tools/call`, hands every call to the broker (`broker::Broker::authorize`) with its level. A read
runs at once. Anything else waits for the user's answer. Only a `Granted` answer gives a
`Permit`, which only the broker module can make, which names the tool, its level and the exact
arguments the user was shown, and which the call consumes. `agent::execute` keeps refusing
everything but read for a tool host that has no broker (`ToolHost::consents`), as defence in
depth.

**Refused by default.** Everything that is not a `Granted` answer refuses the call: the user
says no, closes the window, does not answer within 60 seconds (`CONSENT_TIMEOUT`), the compositor
is unreachable or goes away during the request, the journal cannot be written. Nothing retries
on its own.

**The journal.** `$XDG_STATE_HOME/sherlock/journal.jsonl`, created 0600, opened in append mode,
never truncated, never through a symbolic link. One JSON object per line: the decision of each
request (time, id, tool, level, arguments cut to 2 KiB, decision), then the outcome of each call
that ran (time, id, tool, ok, error or failed). JSON escapes every line break of a value: a tool
or the model cannot forge a line. A read whose decision cannot be journaled still runs; an action
does not.

**The window, drawn by the compositor** (lot A-11b). `sherlockd` asks the compositor through a
private socket of the compositor's (`$XDG_RUNTIME_DIR`, 0600, its peer checked with
`SO_PEERCRED`): the request id, the tool, its level and the summary of its arguments. The
compositor draws the window itself, above every surface, the anchored layers and their overlay
layer included: no client draws it, no client can draw above it. While it is shown, the pointer
and the keyboard go to it alone, as for Mission Control: no client receives a click or a key,
and no client can send one to it (Wayland has no such request; XWayland's synthetic events
reach only X11 windows). It names the tool in plain words with its arguments, and never shows
text a client chose as its own. Its answer goes back on the socket that asked; a request whose
socket closes is withdrawn, and the window with it.

**Against a click that was meant for something else.** The buttons of the window do not act
during the first 0.6 s after it appears: a click or a key already on its way when the window
showed up refuses nothing and grants nothing.

**The reinforced consent of the destructive level.** The « Autoriser » button must be held down
for 1.5 s, with a ring that fills meanwhile; released earlier, nothing happens. Enter does not
grant it; Escape refuses it. The window states what cannot be undone. An action-level consent is
a click, or Enter.

**The same user: what the broker protects against, and what it does not** (from the A-20
review). The broker protects the user against the model: against an instruction hidden in a
file, a page, a window title or a tool result, which the model may obey. It does not protect
the session against a malicious program already running as the same user. The check of each
private socket is the peer's uid (`SO_PEERCRED`) and the *name* of its executable
(`/proc/<pid>/exe`, `sherlockd` or `compositor`): any binary of the user renamed so passes it,
as the end-to-end test of A-11d does on purpose. Such a program can also start `sherlockd
--files-server` or `--windows-server` itself and call `tools/call` without any broker, preload a
library into `sherlockd` (`LD_PRELOAD`), trace it (`ptrace`), or rewrite the journal, which
belongs to the user. Neither `SO_PEERCRED` nor `/proc/<pid>/exe` can do better without separating
the users: that would take a service under another user, which this ADR does not decide. Later
hardening, short of it: compare `/proc/<pid>/exe` with the installed path (`/usr/bin/…`) rather
than its name, or hand `sherlockd` a socket inherited from the compositor instead of a path.

## Consequences

- No call of an action-level tool, from the agent loop or from Claude Code through the proxy,
  reaches a server without a consent the user gave for that call, with those arguments.
- Until the window exists (A-11b and A-11c), `sherlockd` has nobody to ask: actions stay refused,
  as before, and every decision is journaled.
- Each action costs the user an answer, unless it is a step of a plan accepted at once (the
  amendment below, lot A-21).
- The setting through which the user grants another level to a tool of a third-party server stays
  for later (ADR 0015). « Toujours autoriser » (the amendment below, lot A-59) is the user's
  memory of one tool at the action level, not a level granted to it.
- A program of the session that wants to act without the user's consent can: the consent
  window is a guard against the model, not against the user's own programs.

## What would make us reconsider

- An action appears in the journal without a granted decision before it.
- The compositor cannot keep the window above every surface, or a client reaches its input.
- The answer delay or the hold of the reinforced consent prove too short or too long in use.
- Sherlock must resist a malicious program of the session: a service under a user of its own,
  with its own ADR.

## Amendment: one plan, one consent (lot A-21, proposed)

Decision 1 of J4, taken with the author on 28/11: the whole plan is shown once, its steps with
their exact arguments; one consent covers exactly those calls; each destructive step keeps its own
button to hold; a call outside the plan asks again.

- **The plan is a tool of `sherlockd`'s own**, `proposer_plan`, offered by `McpServers` beside
  the servers' tools (read level: it changes nothing, it asks). Its argument is the list of the
  exact calls, `{"etapes": [{"outil", "arguments"}]}`, 12 at most, each tool known, its
  arguments an object of 16 KiB at most. Each step takes the level of its tool.
- **The broker asks the plan at once** (`Broker::propose`, `Consent::ask_plan`), within 120 s
  (`PLAN_TIMEOUT`). The answer is the whole (`granted` or not) and, for each step, whether its
  own button was held. A step is covered when the plan is granted: a read always, an action by
  the plan's consent, a destructive step only when its own button was held.
- **A covered step is a permit waiting for exactly one call**: the same tool, level and
  arguments, once (`Broker::authorize`). Any other call (another tool, an argument changed, a
  step repeated or added, a destructive step not held) is asked on its own, as before: an
  injection that changes or adds a step cannot ride on the plan's consent.
- **Refused by default, as before**: a plan refused, unanswered, or that cannot be journaled
  covers nothing; a refusal counts towards `MAX_REFUSALS`. A window that does not know plans
  closes the connection: the plan covers nothing, each call is asked on its own.
- **The journal** keeps the plan (`"kind": "plan"`, its steps with their levels and arguments,
  the decision, `covered`), then each covered call's decision under its plan and step
  (`"plan"`, `"step"`), then its outcome.
- **The window** gets `{"id", "plan": [{"tool", "level", "arguments"}]}` on the consent socket
  and answers `{"id", "decision", "held": [bool]}`. It shows the whole plan, each step with its
  arguments as `Request::shown` gives them; the plan's « Autoriser » covers the actions, and
  each destructive step has its own button to hold (A-21b).

## Amendment: « Toujours autoriser », per tool, never destructive (lot A-59)

- Status: accepted (2026-12-15)

Each action costs an answer, and the same tool asked again and again (a reminder, an issue of a
third-party server) teaches the user to click « Autoriser » without reading. Claude Code and the
other agents offer « don't ask again »; this one keeps it where the consent is given.

- **In the compositor's window only.** « Toujours autoriser » shows beside « Refuser » and
  « Autoriser » for a single call at the action level, when the tool's name is shown as it came
  (nothing hidden replaced, not cut). Never for a destructive call, never for a plan. No key gives
  it, only a click once armed, its press begun on it. Nothing else offers it: not Sherlock's
  application, not the launcher, not `sherlockd`.
- **A memory per tool and per level, kept by the compositor.** The tool is written as
  `action <tool>` in `$XDG_CONFIG_HOME/sherlockos/sherlock-allowed.conf`
  (`desktop_config::consent`, 256 tools at most), whole or not at all. The compositor reads the
  file at each request: a call of a tool kept, at the action level, is answered `granted` at
  once, without the window; a plan, when each of its steps is a read or a kept action (`held` all
  false). The same tool asked as destructive is asked, held, as always; a line with another
  level is never honored, so a file written by hand cannot make a destructive call pass.
- **Revocable.** Control Room › Sherlock lists the tools under « Toujours autorisées », each with
  « Retirer »; the next call of a tool taken back shows the window again, since the file is read
  at each request.
- **`sherlockd` does not change.** It still asks for each call and journals the answer: a call
  granted from memory is in the journal as any granted call, and the compositor's log says
  « always allowed ».

What it does not change: the threat model above. A program of the session can already act
without Sherlock; it could also write the file, but only for action-level tools. The model cannot
reach the file through Sherlock's own tools without a consent of its own, and a kept tool that
writes files is the user's choice, revocable.

## Amendment: the compositor recognised while it is not dumpable (lot Q-319)

- Status: accepted (2026-12-17)

**What broke.** Since lot Q-293 (ADR 0023), the compositor, the lock screen, the password sheet
and the login screen are not dumpable: their files are mode 0711, and the compositor calls
`PR_SET_DUMPABLE` 0. The kernel then shows the executable of such a process,
`/proc/<pid>/exe`, only to a process allowed to trace it (`PTRACE_MODE_READ_FSCREDS`), which no
process of the user is. `sherlockd` named the peer of the consent socket by that link: reading it
failed, the compositor was taken for another program (`consent socket held by another program`),
and every request was `Unavailable`. In Evidence's Sherlock panel, `mettre_a_la_corbeille`
ended « Action impossible », without a window, as did every action of Sherlock, the windows server
(A-12) and the clipboard server (A-26), which check their sockets the same way.

**The check now** (`window::peer_is`). The peer of a private socket of the compositor is
accepted when all three hold:

1. Its uid is this user's (`SO_PEERCRED`), as before.
2. It runs `compositor`: the name of its executable when the kernel shows it (a compositor built
   by hand, in a window, stays dumpable), else its name, `/proc/<pid>/comm`, which the kernel sets
   from the file at `execve` and shows to everyone, dumpable or not.
3. It is the process that serves the Wayland socket beside the private one (`wayland-1` for
   `wayland-1-consent`, `-sherlock` or `-shell`): `sherlockd` connects to it, without waiting,
   reads the pid of its listener (`SO_PEERCRED`) and closes; the compositor sees a client come and
   go. The compositor binds both, in one process.

The compositor stays not dumpable: nothing of Q-293 is given back.

**Why not weaker, why not stronger.** The name alone is weaker than before: `PR_SET_NAME`
renames a process without any `execve`, where the old check asked for a binary named
`compositor` (which any user can also make, as the end-to-end test of A-11d does). The third
condition makes up for it: a program that took the path of the consent socket first, whatever
it is named and whether it is dumpable, is not the process that serves the user's display; to
be, it must take the Wayland socket too, and then it is the screen the user sees, the consent
window included. Options weighed:

- `/proc/<pid>/stat` or `status` alone: the same name, the same weakness.
- A pidfd (`SO_PEERPIDFD`) and `PIDFD_GET_INFO`: pid, uids, cgroup, no executable; the cgroup is
  the user's to choose. It would close the window between the credentials and the read of
  `/proc` (a pid reused); that window was already there, and the compositor holds its sockets
  for the whole session.
- A secret or a descriptor handed by the compositor when the session starts: `sherlockd` is
  started by the session, not by the compositor, and anything the user's processes can read (an
  environment, a file of the runtime folder) a program of the user can read as well. The path
  ADR 0031 left open, a socket inherited from the compositor, still needs the session to be
  rebuilt around it.
- A folder only the compositor creates: the runtime folder is the user's, any of their processes
  can create, rename or remove in it.
- Comparing `/proc/<pid>/exe` with `/usr/lib/sherlockos/compositor`: the link is the very thing
  closed now.

**What others do.** None names the shell by its executable. polkit takes an authentication agent
for the session that registered it (the caller's session, through logind) and trusts a password
only from its setuid helper, `polkit-agent-helper-1`, which answers as root. xdg-desktop-portal
trusts its backends by the name they own on the session bus, and recognises a sandboxed caller by
its `/.flatpak-info`; an application of the host is not told apart from another. GNOME Shell
guards its private D-Bus interfaces (screenshots, introspection) by a list of allowed bus names,
and its clients trust `org.gnome.Shell` on the bus: first come, first served, a process of the
user being trusted. Being the display server of the session is the same kind of anchor.

**Threat model, unchanged.** The broker protects the user against the model, not against a
program already running as the user: such a program can call the servers without the broker,
preload a library into `sherlockd` or trace it (`sherlockd` is dumpable, `ptrace_scope` 0), or
write `sherlock-allowed.conf`. The peer check stops the plain case, a program that takes a path
first; nothing short of a separate user stops the rest.

**Elsewhere.** The other readings of `/proc/<pid>/{exe,environ,maps,fd,root}` in the tree read
processes that stay dumpable (`sherlockd` and the portal, which the compositor checks; the
applications that the dock, the notifications, the sheet and the earbuds name; Wine's and the
launchers' processes the games read), or run as root (the boot marker), or are written by the
compositor or the lock themselves, which may read others. None aimed at the four programs is
left.

**Tested.** `window`'s tests: a fake compositor, not dumpable, is asked (it failed before), one of
another name or that does not serve the display is not. The end-to-end test of A-11d
(`sherlock_end_to_end.rs`, in `verify`) makes its compositor not dumpable and serve its Wayland
socket, as in the session: `sherlockd` of before refuses it. The user's journey on an installed
system makes one round trip against the real compositor, its files mode 0711: a
`mettre_a_la_corbeille` of `sherlockd --proxy`, granted with Enter, the file in the trash.
