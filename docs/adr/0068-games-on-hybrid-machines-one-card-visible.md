# ADR 0068: Games on hybrid machines see one card, the integrated chip by default outside Steam

- Status: accepted (2026-12-14, the author's request after Petit Planet stayed white on his laptop)
- Date: 2026-12-14
- Lot: G-21

## Context

The author's laptop: an AMD Renoir chip that drives the screen (amdgpu, RADV) and an RTX 3060
Mobile (NVIDIA 620.73.04, `nvidia-drm.modeset=1`, supergfxd), SherlockOS's session, Heroic's
Flatpak (2.22.4). Petit Planet, from Epic, on GE-Proton11-17 through umu:

1. **HoYoPlay stayed white.** Its Chromium (`HYP.exe`) has its Vulkan surface refused once by
   Wine (`x11drv_client_surface_create HACK: Failing surface creation for other process
   window`). On a desktop with one card it then draws in software. On the laptop DXVK lists two
   adapters, and Chromium tries again, without end (1495 times).
2. **The game stayed white.** DXVK takes the NVIDIA card first, and never presents from it:
   `Presenter: Failed to query present modes: -13` (`VK_ERROR_UNKNOWN` from
   `vkGetPhysicalDeviceSurfacePresentModesKHR`), under XWayland and under Wine's Wayland driver,
   with or without NVIDIA's PRIME variables. `DXVK_FILTER_DEVICE_NAME=RADV` makes it work. On
   the desktop, whose only card is an RTX, the RTX presents.

What the compositor offers the NVIDIA card (`desktop/compositor`, read for this ADR): linux-dmabuf
in version 5 with a default feedback whose main device is the render node of the chip that
renders (the AMD chip) and one tranche of every format and modifier its EGL imports, `LINEAR`
included (`dmabuf.rs`, `udev.rs`); `linux-drm-syncobj-v1` on that chip, when its driver waits on a
timeline with an eventfd (`syncobj.rs`); XWayland with Mesa's EGL and GBM only (`mesa.rs`). It is
what Mutter and KWin offer on such a laptop: they too compose on the integrated chip, name its
node as the main device, and leave a PRIME client to copy into a linear buffer the chip can read.
And the same session on the same laptop showed a Steam game drawn by the NVIDIA card: Detroit,
Proton Experimental, 1465 MiB on the RTX and the frames on the AMD chip (lot J-43). What differs
in the case that failed is Heroic's Flatpak (NVIDIA's userspace from the
`org.freedesktop.Platform.GL.nvidia-620-73-04` extension), umu and GE-Proton. NVIDIA's tracker
holds a case alike: Vulkan games of Flatpaks failing on a hybrid laptop whose NVIDIA card sleeps,
fixed until the next boot by running `vulkaninfo` once on the host, or by `nvidia-persistenced`
(open-gpu-kernel-modules issue 698). Nothing found in the compositor would refuse the NVIDIA
card's buffers; it cannot be verified without the laptop.

## Decision

- **One card visible.** Every game SherlockOS starts on a machine with two cards gets the
  variables of one card, from one function (`sherlock_ui::gpu::game_environment`):
  - Mesa's device selection layer, `MESA_VK_DEVICE_SELECT=<vendor>:<device>` from sysfs (never
    `lspci`, which wakes the card), and on the integrated chip
    `MESA_VK_DEVICE_SELECT_FORCE_DEFAULT_DEVICE=1`;
  - DXVK's and VKD3D-Proton's own filters, which hold where the layer is missing (a Flatpak's
    runtime, the Steam Linux Runtime): `DXVK_FILTER_DEVICE_NAME` and `VKD3D_FILTER_DEVICE_NAME`,
    `RADV`, `Intel` or `NVIDIA`, only when the two cards are of different vendors;
  - on the dedicated card, its offload first (`__NV_PRIME_RENDER_OFFLOAD=1`,
    `__VK_LAYER_NV_optimus=NVIDIA_only`, `__GLX_VENDOR_LIBRARY_NAME=nvidia`, or `DRI_PRIME=1`).
- **« Automatique »**, the default of « Menu » and of each game: the dedicated card for Steam's
  games, the integrated chip for every other launcher's (Heroic, the games added by hand, the EA
  app, Ubisoft Connect, Battle.net, the Rockstar Games Launcher) when the dedicated card is bound
  to `nvidia`. A dedicated card of another driver takes every game, as before. « Carte graphique
  dédiée » stays one choice away, per game or for all in « Menu ».
- **Heroic.** `sherlockos-heroic` writes the card into each game's own settings
  (`GamesConfig/<appName>.json`, `enviromentOptions`, closed by `SHERLOCKOS_CARD=<card>`) before
  Heroic starts, the only moment Heroic reads them, and into its defaults before its first start;
  a game whose settings name one of these variables without our mark is the user's, left alone.
  The variables come from `sherlockos-gpu-run --game <card>`, the same function.
- **Chromium launchers.** The helpers of the Windows launchers give the launcher, and the games
  it starts, the card of « Menu »: one adapter, so the loop of HoYoPlay cannot happen. HoYoPlay is
  Petit Planet's own process tree in Heroic, and gets the game's card.

## Consequences

- On the author's laptop, Petit Planet and HoYoPlay start on the AMD chip without any setting of
  his own: what he found by hand (`DXVK_FILTER_DEVICE_NAME=RADV`), with umu's and Proton's three
  variables of lot G-15.
- The games outside Steam run on the integrated chip by default beside an NVIDIA card: slower,
  for games that would run on the RTX if it presented. The help of « Automatique » says so.
- Steam's games' launch options change once (the two filters and the device selection added):
  Steam's client restarts once per game at its next launch from the interface (lot J-43).
- When the RTX is seen presenting from Heroic's Flatpak and from umu on the laptop (the owner's
  tests in `docs/games.md`, « Hybrid machines »), « Automatique » goes back to the dedicated card
  for them: `automatic_game_card` is the one place to change, and the two helpers ask it through
  `sherlockos-gpu-run --game auto`.

## Not chosen

- **WineD3D** (`PROTON_USE_WINED3D=1`): slow, the lighting wrong. **dxvk.conf's
  `deferSurfaceCreation`**, **SwiftShader**, **WineD3D's DLLs copied**, **Wine's Wayland driver**
  (a transparent window): tried by the author, none fixes it.
- **The integrated chip for every game**, Steam's included: Steam's games are seen presenting from
  the RTX on the laptop; they would lose it for nothing.
- **A change in the compositor** without a cause found: its dmabuf feedback and explicit
  synchronization are those of GNOME and KDE on these laptops, and the RTX presented through it.
