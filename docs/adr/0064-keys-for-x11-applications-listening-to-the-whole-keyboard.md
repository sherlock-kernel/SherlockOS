# ADR 0064: Keys for X11 applications listening to the whole keyboard

- Status: proposed
- Date: 2026-12-09
- Lot: J-16

## Context

Discord runs under XWayland (its Flatpak, `com.discordapp.Discord`, is an X11 Electron
application). Its push to talk and its other keybinds are read from the X server: XInput2's raw
events or XRecord, which report every key the X server receives, whatever window has the X
input focus. Under Wayland, the X server receives a key only when the compositor gives it one,
which it did only while a window of XWayland had the keyboard. With a game in front (Wayland or
another X11 window), or any Wayland window, push to talk did nothing, on the desktop and in the
game mode, where Discord is a panel over the game (lot Q-220).

What the compositor can hand XWayland:

- **smithay 0.7.0** has no API for it, but its seat gives the `wl_keyboard` and `wl_pointer`
  objects of a client (`KeyboardHandle::client_keyboards`, `PointerHandle::client_pointers`).
  A `wl_keyboard.key` sent there without `wl_keyboard.enter` is taken by Xwayland
  (`keyboard_handle_key` in `xwayland-input.c` queues the key whatever its focus), and so is a
  `wl_pointer.button` without `enter`. This is what KWin does with its « Legacy X11 App
  Support » setting (`XwaylandInputSpy`, the `xwaylandEavesdrops` option: never, keys that type
  no character, every key with a modifier, every key; mouse buttons on request).
- Moving the X input focus to Discord's window, or sending synthetic X events (XTEST), as some
  bridges do: Discord's chat box would then receive what is typed, and a synthetic event is a
  second path of input for the X server to trust.
- The GlobalShortcuts portal: Discord's Electron does not use it under XWayland (Vesktop
  does, natively on Wayland); it stays a later lot.

Sending keys to the X server is sending them to every X11 client: any of them may listen to raw
events. A password typed in a Wayland window must never reach it.

## Decision

The compositor sends some keys and mouse buttons to XWayland's `wl_keyboard` and `wl_pointer`
too, without `enter`, while Discord has an X11 window (mapped, or hidden in its tray, until it is
destroyed) and the keyboard (for a key) or the pointer (for a button) is not on a window of
XWayland; never while the session is locked nor on the login screen. Which ones is
`x11-keys` in `keyboard.conf`:

- `safe`, the default: keys that type no character with the modifiers held (F1 to F24, the
  modifiers alone, the arrows, Insert, Pause…), any key held with Ctrl, Alt or Super (not Shift
  nor AltGr, which type), and the mouse's side buttons. A key that types, Enter, Tab, Backspace,
  Delete and Escape included, a dead key and Compose never go.
- `never`: nothing.
- `all`: every key, and the side buttons.

The left, right and middle buttons never go: they click. The X input focus stays none (smithay's
window manager sets it so when an X11 window loses the keyboard), so no X11 window receives the
keys: only listeners of raw events and XRecord hear them. The release of a key or button goes
where its press went, so the X server never keeps a key down.

## Consequences

- Push to talk on a key such as F13, Ctrl + M, or a side button works over a game, on the desktop
  and in the game mode, which is the same compositor (ADR 0007).
- With `safe`, any X11 client can learn shortcuts and function keys used in Wayland windows
  while Discord runs, as it could for X11 windows already. It learns no text, except what
  Ctrl, Alt or Super shortcuts tell (Ctrl + C was pressed).
- `all` gives X11 clients every key while Discord runs: Control Room says so under the setting
  (« Touches en arrière-plan » of the keyboard page, lot J-16b).
- Discord is recognised by its X11 class (`discord`, as Q-220's panel). Another X11 voice
  application (TeamSpeak 3, Mumble under XWayland) needs its class added.
- Xwayland's own key repeat may repeat a held key for the X server; Discord reads presses and
  releases, as when its window has the keyboard.

## What would change our minds

- Discord using the GlobalShortcuts portal, or running natively on Wayland: the portal is then
  the right way, and this path could be limited to older applications.
- smithay offering a supported way to give a client keys without focus.
- Xwayland starting to drop keys received without `enter`.
- A report that an X11 application reacts to the forwarded keys as typed text.
