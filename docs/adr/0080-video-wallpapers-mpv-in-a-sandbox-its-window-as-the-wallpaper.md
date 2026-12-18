# ADR 0080: video wallpapers, mpv in a sandbox, its window as the wallpaper

- Status: accepted
- Date: 2026-12-18
- Lot: PZ-13

## Context

The owner wants videos and animated pictures as the wallpaper, local files and links (YouTube
and others), at the level of Wallpaper Engine, Lively Wallpaper and macOS's aerials
(`docs/appearance.md`, « Video wallpapers »). The compositor draws the wallpaper with smithay's
GLES renderer (`docs/compositor.md`, « Wallpapers »). A video has to be demuxed, decoded on the
GPU (VA-API on AMD and Intel, NVDEC on NVIDIA), looped, paused, and its frames drawn where the
picture is, under the desktop's icons, blurred behind glass.

Three places could decode it:

- **the compositor**, with GStreamer or FFmpeg linked in: one process, frames imported without
  leaving it. But a file downloaded from the Web is untrusted, and demuxers and decoders are a
  large surface of C, in the process whose crash ends the session and that holds every input;
  the vendors' decoders (CUDA, VA-API drivers) would load into it too;
- **a client of ours**, a Rust program with GStreamer or FFmpeg, giving dmabufs to the
  compositor: out of the compositor, but a player to write and maintain, with each vendor's
  zero-copy path;
- **mpv**, out of the compositor: mature, every container and codec, `--hwdec=auto-safe`
  choosing VA-API or NVDEC with their zero-copy interop to Vulkan or OpenGL, gapless loops,
  pause and play over a socket. It draws into a Wayland window whose buffers are dmabufs.
  mpvpaper and Lively Wallpaper use it.

## Decision

mpv plays the video, started by the compositor in bubblewrap's sandbox (no network, the system
read only, its own processes, gone with the compositor), on a Wayland socket of its own that
accepts the player's processes only, and a control socket. Its `xdg_toplevel` is never a window:
the compositor imports its buffer as a texture, the wallpaper's image, placed with the fit modes,
over the still (the poster) of the setting, which every other reader shows. The compositor
pauses it while nothing shows it; paused, mpv decodes nothing.

## Consequences

- `sherlockos-compositor` depends on `mpv` and `bubblewrap`.
- A frame costs one GPU copy, mpv's scaling into its window, then none to the compositor;
  `--vo=dmabuf-wayland` would save that copy on VA-API, but needs subsurfaces and gives up the
  fit modes and NVDEC.
- mpv's crashes cost the video only: it is started again three times, then the still stays.
- The CI installs mpv and ffmpeg: a two-second video made by ffmpeg is played by mpv in the
  compositor's test.
