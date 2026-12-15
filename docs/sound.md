# Sound levels that stay (lot Q-296)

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
