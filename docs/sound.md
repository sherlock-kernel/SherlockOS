# Sound: levels that stay (lot Q-296), realtime priority (lot Q-303)

The bar's control centre, Control Room › « Son » and the Games interface set the volume of
the default output and of the default microphone with `pactl` (`system_services::audio`).
This page says what keeps those levels across a reboot, what can change them behind the
user's back, and what SherlockOS does about it.

## What keeps the level

PipeWire answers `pactl` through `pipewire-pulse`. When the device has routes (an ALSA card
through ACP: the built-in microphone, a USB headset or its dongle, an HDMI output; a Bluetooth
headset through BlueZ), `pipewire-pulse` sets the volume on the device's active route, asking
for it to be saved. WirePlumber writes it in `~/.local/state/wireplumber/default-routes`,
mute included, and puts it back when the device appears again, at the next boot too:

```
alsa_card.usb-…:input:analog-input-headset-mic={"mute":true, "channelVolumes":[0.511977], …}
```

`channelVolumes` is linear: 0.511977 is 0.8³, the 80 % that `pactl` and the bar show. The
route path is the same for `wpctl set-volume`, which the media keys use without `pactl`. No
SherlockOS program sets a volume at startup: each `set-source-volume` follows a move of the
user's (the bar's slider, Control Room's, the Games settings). SherlockOS installs no
WirePlumber setting, so `device.restore-routes` keeps its default, on. The images have no
`alsa-utils`, so no `alsa-restore` puts an older mixer state back: the hardware mixer follows
the route.

A device without routes (the « Pro Audio » profile, a virtual source of a filter) keeps no
level: WirePlumber 0.5 saves the volumes of the routes and of the streams, not those of the
other nodes.

## What raises it

WirePlumber saves every change of the route, whoever asks for it. Discord, the Chromium
browsers (a call in Meet, Teams or Slack in the browser) and the call applications built on
Chromium or WebRTC run an automatic gain control that sets the system's microphone level
itself, as a PulseAudio client changing the source's volume: it raises a level it finds low.
Saved like the user's own, that level is the one back after the reboot. PipeWire's own
`pipewire-pulse.conf` has Discord as its example of the quirk that stops it. Discord starts
with the session from the autostart folder and keeps its `WEBRTC VoiceEngine` clients
connected to `pipewire-pulse`.

## The guard

`desktop/system-services/pipewire/50-sherlockos-microphone.conf` is a drop-in of
`pipewire-pulse`: it gives the quirk `block-source-volume` to the clients whose
`application.process.binary` is one of a list (Discord and its variants, Vesktop, Legcord,
Chrome, Chromium, Brave, Edge, Vivaldi, Opera, Steam's web helper, Slack, Teams for Linux,
Zoom, Skype). `pipewire-pulse` then ignores the changes of a source's volume they ask for. Their
gain control still works inside their own sound: only the system's level stays where the user
put it. Our programs run `pactl`, which is not in the list.

- The package installs the drop-in in `/usr/share/sherlockos/pipewire/` (`just install-session`
  in `/usr/local/share/sherlockos/pipewire/`).
- `sherlockos-session` copies it at login to
  `$XDG_CONFIG_HOME/pipewire/pipewire-pulse.conf.d/50-sherlockos-microphone.conf`, unless the
  file there says `sherlockos-microphone-guard: off` or has neither marker line (a file of the
  user's own).
- Control Room › « Son » › « Empêcher les applications de changer le volume du micro » (on by
  default) writes the drop-in, or a file that says off (`system_services::audio::guard`).
- `pipewire-pulse` reads its configuration when it starts: the change takes effect at the next
  login, as the switch's help says. Restarting `pipewire-pulse` at once would cut the sound of
  every application.

On by default: the level the user chooses is the one he gets, every boot, and the
applications keep their gain control inside their sound. Someone who wants Discord to drive the
system's level turns the switch off.

## Realtime priority (lot Q-303)

PipeWire, its `pipewire-pulse` and WirePlumber load `libpipewire-module-rt` (Arch's
`pipewire.conf`, `pipewire-pulse.conf` and `wireplumber.conf`, unchanged): it gives their audio
threads a realtime priority (`rt.prio` 88, `nice.level` -11). A user's process cannot take it by
itself without an rlimit, so the module asks RTKit on the system bus (`rtkit.enabled`, on by
default; `rtportal.enabled` is off outside Flatpak). RTKit grants at most its
`MaxRealtimePriority`, 20, which the module takes. Until lot Q-303 the images had no RTKit: each
start logged `mod.rt: RTKit error: org.freedesktop.DBus.Error.ServiceUnknown`, the threads ran
at an ordinary priority, and a busy processor (a game, a build) made the sound crackle.

- `sherlockos-base` depends on `rtkit`: the images have it, and an installed system gets it at
  its next update. Its daemon is started by the system bus when asked (`rtkit-daemon.service`),
  so nothing is enabled; pacman's `dbus-reload.hook` makes it known to the bus at once, and
  PipeWire asks it at its next start, the next login.
- RTKit's polkit policy gives the priority to the processes of an active local session: the
  session opened at the login screen is one.
- The boot marker asks RTKit for `MaxRealtimePriority` on every installed system the bench boots,
  installed or upgraded: `sherlockos: rtkit: i 20`, and no `BOOT-OK` without an answer
  (`docs/image.md`).

To check a running session: `journalctl --user -b -u pipewire` no longer has `RTKit error`, and
`ps -eLo comm,cls,rtprio | grep data-loop` shows PipeWire's `data-loop` threads in class `FF`
with a priority.

## The desktop's sounds (lot PZ-12)

« Son » › « Sons du bureau » turns them on: off by default, so the desktop stays as silent as it
was. Then « Thème sonore » chooses SherlockOS's or any installed freedesktop sound theme
(« Écouter » plays its notification sound once), and each event can be turned off. Everything
is in `$XDG_CONFIG_HOME/sherlockos/sounds.conf` (`desktop_config::sounds`):

```text
enabled = true
# sherlockos (by default), freedesktop, or another installed theme
theme = sherlockos
notification = true
volume = true
screenshot = true
trash = true
```

| Event | Who plays it | Names looked up |
| --- | --- | --- |
| A notification shown (not in Do not disturb, not with the `suppress-sound` hint) | the notification daemon | `message-new-instant`, `dialog-information`, `bell` |
| The volume changed with its keys (not when muted), after the change | the compositor's media keys | `audio-volume-change` |
| A screenshot taken | the compositor (`capture.rs`, `hand_over`) | `screen-capture`, `camera-shutter` |
| The trash emptied | Evidence | `trash-empty` |

`desktop_config::sounds::play` reads the file at each sound, so a change counts at once, in
every program, with no restart. It finds the file as the freedesktop sound theme specification
says: the theme, the themes its `index.theme` inherits, then `freedesktop`; in
`$XDG_DATA_HOME/sounds` then `sounds` in each of `$XDG_DATA_DIRS`; in `stereo`, `.oga`, `.ogg`
or `.wav`. It plays the file with `pw-play` (PipeWire), else `paplay`, in a process of its own
that a thread reaps, so the program that asks never waits.

**SherlockOS's theme** is synthesized, with nothing recorded (`desktop_config::sounds::synth`,
`sound-theme <dir>`, `just sounds`):

- a chime of two notes a fifth apart (E6 then B6) for a notification;
- a drop gliding up for the volume;
- two muffled clicks for the shutter;
- a rustle of paper for the trash.

Each is under 0.6 s, at half the full scale at most, and fades in and out. They are 48 kHz,
16-bit stereo WAV files. The package build writes the theme in `target/sounds/sherlockos`, and
`sherlockos-themes` installs it in `/usr/share/sounds/sherlockos`. Its `index.theme` inherits
`freedesktop`.

## Checking it

`LC_ALL=C pactl subscribe` prints `Event 'change' on source #N` each time a source changes;
`pactl get-source-volume @DEFAULT_SOURCE@` gives the level. A change while only Discord is
recording is Discord's. In Discord, the setting that moves it is
« Paramètres › Voix et vidéo › Contrôle automatique du gain ».

## Tests

- `system-services`: `guard` reads and writes the switch in a temporary folder; the drop-in
  parses with `pw-config` when it is installed, and gives `block-source-volume` to Discord.
- `control-room`: the switch writes the file under the test's own configuration folder.
- `compositor` (`tests/session.rs`): the session copies the drop-in, leaves a file that says
  off and a file of the user's own alone.
