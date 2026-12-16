# ADR 0076: the desktop's icons, a client on the background layer

- Status: accepted
- Date: 2026-12-16
- Lot: DK-01

## Context

The desktop showed the wallpaper and nothing else: a file saved to `~/Bureau` could only be found
in Evidence. macOS, Windows 11, GNOME (with Desktop Icons NG) and KDE all show the desktop
folder on the wallpaper, with thumbnails, kept places, selection, menus, the clipboard and drag
and drop shared with their file manager (`docs/desktop.md`, "Benchmark").

The compositor draws the wallpaper (`docs/compositor.md`, "Wallpapers"). The icons could be
drawn in two places:

- **in the compositor**, as one more element over the wallpaper, with its own grid, text,
  thumbnails, menus, rename field, clipboard and drag and drop;
- **by a client** anchored with layer-shell on the background layer, over the wallpaper and
  under the windows, as the bar and the dock are clients of the top and bottom layers
  (ADR 0005, ADR 0014).

The first keeps everything in one process. But the compositor would need what Evidence already
has as a client and the compositor has not: a text field, popup menus, reading folders and
MIME types, thumbnails, Wayland's clipboard and drag and drop as a client, the trash and
undo, the default applications. Each would be written again, in the process whose crash ends
the session, on the thread that draws every frame.

## Decision

**The desktop's icons are a program, `desktop-icons`, a layer-shell client of the background
layer** (`desktop/desktop-icons`), started by the session with the bar and the dock and started
again if it stops; never in the game mode.

- It covers its screen with a **neutral exclusive zone**: it gets the room the bar and the dock
  leave, and leaves the work area to the windows. Smithay arranges anchored surfaces in the
  order they were mapped; the compositor maps the neutral ones again after a surface that
  reserves a zone maps (`layer::neutral_after_exclusive`), so the order the session starts them
  in does not matter.
- Its namespace, `desktop`, is one of `MAIN_SCREEN_LAYERS`: the icons lie on the **main
  screen** and follow it, as on macOS and Windows.
- It takes the keyboard **on demand**: after a click on it, as the wallpaper did, every window
  becomes inactive and the desktop has the keys (`State::click_layer`).
- It is built with iced and `iced_exwlshell` on the shell socket, like the bar and the dock, and
  **reuses Evidence's library** for everything about files: reading folders (`listing`), the
  user's folders (`places`), type icons and folder faces (`icons`), thumbnails and their cache
  (`thumbs`), watching (`watch`), selection (`selection`), and in the next lots the operations,
  the trash, undo, the clipboard and drag and drop (`ops`, `trash`, `undo`, `dnd`). The desktop
  and Evidence share one clipboard and one thumbnail cache, as the Finder's desktop is the
  Finder.
- The places of the icons are the program's state, in `$XDG_STATE_HOME/sherlockos/desktop-icons`,
  one set per shape of the grid.

## Consequences

- A crash of `desktop-icons` takes the icons away for a second, never the session.
- The icons are drawn by the client into its own buffer: the compositor blends one more surface
  over the wallpaper on every screen change. The wallpaper's zoom (lot D-24g) applies to the
  wallpaper only; the icons stay sharp, as on macOS.
- The lock screen covers the background layer, so the icons are never drawn under it; Mission
  Control and the windows cover them as they cover the wallpaper.
- A desktop on each screen would be one surface per screen; it is not done, as on macOS and
  Windows.
- Showing the desktop (Super+D, a hot corner, lot DK-06) is the compositor's work: it moves the
  windows, not the icons.

## What would change our mind

- If the background layer cost a visible frame time on the reference machines (a full-screen
  transparent surface blended every frame), the compositor could draw the icons from a texture
  the client hands it, or skip the surface's empty regions with an opaque/input region.
- If drag and drop between a background surface and windows proved unreliable in clients we do
  not control, the drop target could move into the compositor while the rest stays in the
  client.
