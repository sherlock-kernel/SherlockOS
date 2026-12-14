# Evidence: audit of December 2026 (lot E-24)

The owner's three complaints: drag and drop still has problems, Evidence lacks features, and it
is poorly built. This audit reads the code of `desktop/evidence` at `4ea75d64` (main, 14
December 2026), its tests, `docs/evidence.md` and the Files board
(`docs/design/planches/Fichiers.dc.html`), and compares Evidence with GNOME Files (Nautilus 47),
Dolphin (24.x), the macOS Finder (15) and the Windows 11 Explorer. Line numbers are those of
that commit. The findings are ranked by what the owner feels, drag and drop first; the last
section is the plan of lots that follow.

## 1. Drag and drop

### What works today

- Dragging out (lot E-03, E-19, E-21): a press on an item anywhere on its row or tile, moved
  6 px, drags the selection through `wl_data_device`, offering `x-special/gnome-copied-files`,
  `text/uri-list`, `application/vnd.portal.filetransfer` and the paths as text, with a picture of
  stacked cards. Firefox, Flatpak applications (through the document portal) and X11
  applications (the compositor's XDND bridge, `desktop/compositor/src/dnd.rs`) receive it.
- Dropping in: the folder row or tile under the pointer lights up, else the whole listing; a
  folder that keeps the pointer 0.8 s blinks and opens (spring-loaded). The sidebar's favourites
  and the trash take drops (E-19). Portal documents are always copied.
- The clipboard of files is shared both ways with Ctrl+C, X, V.
- Tests: `tests/wayland.rs` runs the real program against the headless compositor (both ways
  with another client, a folder of the same window, the sidebar, the portal);
  `scenarios.rs` sends `dnd::Event`s to the application.

### Comparison

| Behaviour | Files | Dolphin | Finder | Explorer | Evidence |
| --- | --- | --- | --- | --- | --- |
| Default action, same disk | move | menu (or move) | move | move | move |
| Default action, another disk or a removable one | copy | menu (or copy) | copy | copy | **move** (D2) |
| Force copy / move / link | Ctrl / Shift / Ctrl+Shift | Ctrl / Shift / Ctrl+Shift | Option / Cmd / Option+Cmd | Ctrl / Shift / Alt | Ctrl only, and only for its own drags (D3) |
| Name taken where it lands | dialog | dialog | dialog | dialog | **one error, the rest stops** (D1) |
| Progress and cancel of a drop | yes | yes | yes | yes | **no** (D1) |
| Undo of a drop | yes | yes | yes | yes | **no** (D1) |
| Drop on a tab, spring to it | yes | yes | yes | n/a | no (D8) |
| Drop on the breadcrumb | yes | yes | yes (path bar) | yes | no (D8) |
| Drop on a device in the sidebar | yes | yes | yes | yes | no (D8) |
| Feedback on a sidebar target | yes | yes | yes | yes | **none** (D6) |
| Autoscroll while hovering near an edge | yes | yes | yes | yes | no (D7) |
| Ctrl+drop in the same folder duplicates | yes | yes | yes (Option) | yes | refused (D9) |
| Drag out of the trash to restore | yes | yes | yes | yes | refused (D10) |
| Drop of a link or text from a browser | makes a file | downloads | makes a file | n/a | ignored (D15) |

### Bugs, ranked

**D1. Drops and pastes from other applications bypass the transfer job.** `bring`
(`src/app/drag.rs:395-413`) runs `ops::copy_into` and `ops::move_into` through `spawn`
(`src/app.rs:3078-3095`), not through `transfer` (`src/app.rs:3223-3257`) as Ctrl+V does. Every
drop on the listing, on a folder, on a favourite (`drag.rs:358`) and every paste of files
copied in another application (`Event::Pasted`, `drag.rs:375-388`) therefore has:
- no choice when a name is taken: `move_into` stops at the first taken name with
  `Exists` (`src/ops.rs:402-418`, through `move_path`), after moving the items before it, and
  the status bar shows only the error;
- no progress and no « Arrêter »: a 20 GB folder dragged onto a USB key shows « Déplacement de
  1 élément… » until it ends;
- no undo: `spawn` keeps no step, so Ctrl+Z after a drop undoes the step before it.

**D2. A drop moves by default, even from another disk.** The default action is `Move`
(`src/app/drag.rs:253-258`, `src/dnd.rs:429`). Dragging photos from a USB key, a phone, a
network share or a second disk into the home folder takes them off the key. The four file
managers copy across file systems and move within one.

**D3. The keys held during a drag from another application are not seen.** Evidence reads
Ctrl from its own `modifiers` (`drag.rs:254`), which only change while Evidence has the
keyboard focus; during a drag from Dolphin or Files, the source window has it. The compositor
does not apply the keys either: `DataDeviceHandler` (`desktop/compositor/src/handlers.rs:874`)
keeps smithay's `default_action_chooser`, which ignores them (mutter and KWin read Ctrl and
Shift there). So Ctrl+drag from another application into Evidence moves. Shift (force a
move) and Alt (make a link) mean nothing anywhere.

**D4. The folder under a drop is kept by index.** `Over::target` is an index into
`entries` (`drag.rs:89-97`); the listing is read again while files hover over it
(`app.rs:1205-1210` waits for a menu, a rename or a lasso, not for a drag), for instance when a
download lands in the folder, and the drop and the spring (`drag.rs:361-366`, `drag.rs:428`)
then use whatever item now has that index: the files go into another folder, or onto a file
(an error).

**D5. Undoing a move that skipped items moves the wrong files back.** `undo::moved` zips the
sources with `report.paths` (`src/undo.rs:84-93`), but `transfer_job::move_` skips a taken
name without pushing anything (`src/transfer_job.rs:203-206`): after « Ignorer », every pair
after the skipped one is shifted. It affects Ctrl+V today, and every drop once D1 is fixed.

**D6. No feedback over the sidebar, the columns and the gallery.** `Over::place` is
computed (`drag.rs:307-342`) but nothing draws it: a favourite or the trash under the pointer
does not light up. `drop_light` is drawn by the list (`src/view.rs:645`, `852`) and the grid
(`src/view/grid.rs:122`) only; in the columns and the gallery a drop lands with nothing lit.

**D7. No autoscroll while hovering.** The lasso scrolls the listing near its edges
(`app.rs`, `frame`), a drag does not: a folder out of sight in a long list cannot be reached.

**D8. Missing targets.** Tabs (no drop, no spring to switch tab), the breadcrumb's segments
(`src/view/path.rs`), the sidebar's devices and servers, the trash shown as a folder
(`drop_dir` gives `None`, `drag.rs:298`), and the columns above the one shown: `item_at`
answers `None` outside the shown column (`src/app/view_mode.rs:188-193`), so a drop on a
folder of a parent column lands in the folder shown.

**D9. Ctrl+drop in the folder the files come from is refused** (`drag.rs:311-318`, the
`home` test ignores the action), where the others duplicate.

**D10. Items of the trash cannot be dragged out** (`drag.rs:203-206`) to restore them
somewhere.

**D11. A drag starts late on a photo.** The drag picture decodes the front photo, up to 24 MB,
on the drag and drop thread before `start_drag` (`src/dnd.rs:544-546`,
`src/drag_image.rs`); that thread serves the clipboard and the pointer's serials too. The
thumbnail already in the freedesktop cache should be used.

**D12. A move across disks deletes what the copy left aside.** `move_path` copies then
`remove_dir_all`s the source (`src/ops.rs:384-399`); sockets and devices inside, which the copy
leaves aside with a message, are deleted with it.

**D13. « Coller » is greyed for files copied in another application.** The menu looks at
Evidence's own clipboard only (`app.rs:2230-2237`), while Ctrl+V reads the session's.

**D14. One progress at a time.** `self.progress` (`app.rs:3228-3229`) is replaced by the next
transfer: the first can no longer be stopped, and the bar shows the last only.

**D15. Links, pictures and text dropped from a browser are ignored without a word.**
`transfer::decode` keeps local `file://` addresses only (`src/transfer.rs:136`); the drop is
accepted (`dnd.rs:739`) only if a list type is offered, and an `http://` list then gives nothing.

**D16. Outside Evidence.** Inquiry takes no drop (`desktop/terminal` has no data device: a file
dropped on it should type its quoted path), the dock takes none (dropping on an application to
open with it, on the trash to delete), and SherlockOS has no icons on the desktop.

## 2. Missing features

| Feature | Files | Dolphin | Finder | Explorer | Evidence |
| --- | --- | --- | --- | --- | --- |
| Tabs | yes | yes | yes | yes | yes (D-27b) |
| Split view | no | yes (F3) | no | no | no |
| List, grid, columns, gallery | list, grid | list, grid, compact, columns (no) | all four | list, grid, details | all four (E-13) |
| Sort and group | sort | sort, group | sort, group | sort, group | sort, group (E-15b) |
| Recursive search, by type, date, size | yes | yes (Baloo) | yes (Spotlight) | yes | yes, bounded walk (E-15a) |
| Thumbnails: pictures, PDF, video | yes | yes | yes | yes | yes, with the tools installed (E-14) |
| Preview on Space | Sushi | no (panel) | Quick Look | panel | yes (E-12) |
| Properties with permissions | yes | yes | Get Info | yes | **greyed** (`app.rs:2285`) |
| Compress, extract | yes | Ark | yes (zip) | zip | **greyed** (`app.rs:2279`) |
| Batch rename | yes | yes | yes | partly | no |
| Open with, default application | yes | yes | yes | yes | yes |
| Trash and restore | yes | yes | yes | yes | yes, home trash only |
| Network: SMB found on the network | yes | yes | yes | yes | yes (E-07) |
| Connect to a server by address (sftp, smb, dav, ftp) | yes | yes | Cmd+K | map drive | **no** |
| Removable devices, eject | yes | yes | yes | yes | yes (udisks) |
| Unlock an encrypted volume | yes | yes | yes | BitLocker | no |
| Favourites the user adds, recent files | yes | yes | yes | Quick access | fixed list, recent folders of the path field only |
| Hidden files toggle | yes | yes | yes | yes | yes |
| Type-ahead (letters select an item) | search | yes | yes | yes | **no** |
| Undo, redo | yes | yes | yes | yes | yes (E-10), drops left out (D1) |
| Operations queue, pause, cancel each | yes | notifications | yes | yes | one bar, one stop (D14) |
| Terminal here | yes | F4 panel | service | yes | yes (`x-terminal-emulator`) |
| New file, templates | yes | yes | no | yes | no |
| Folder size, free space | properties | status bar | status bar | properties | no |
| Rubber band | yes | yes | yes | yes | yes |
| Accessibility (screen reader) | yes | yes | yes | yes | no: iced 0.14 exposes nothing (ADR 0014) |

Ranked by what the owner would use most: properties with permissions; compress and extract;
type-ahead; an operations queue; connecting to a server by address; the user's own favourites
(a folder dropped on the sidebar is added); batch rename; new file; split view; unlocking LUKS;
accessibility, which waits for the toolkit.

## 3. Code quality

- **Two ways to copy and move.** `ops::copy_into` and `ops::move_into` (the old path, no
  choice, no progress) and `transfer_job::copy` and `move_` (E-11). D1 comes from the old one
  still being reached; once every caller uses the job, the old functions should go.
- **Long work on iced's pool.** Copies, moves and the trash run as `Task::perform(async {
  blocking() })` (`app.rs:3029-3095`): with the `thread-pool` executor, each holds one of a
  pool of as many threads as cores, shared with folder reads, thumbnails and type lookups. Two
  long copies on a four-core laptop leave the listing waiting. Transfers should have their
  own thread, as the path field's completion has (`app/path.rs`).
- **Indexes across reads.** The selection, the drop target and the menu's item are indexes into
  `entries`, valid until the next read (D4). Paths, or an id kept across reads, would remove
  the class of bug.
- **Partial results lost.** A multiple operation stops at the first failure and returns
  `Err`, losing what was done (`ops.rs:402-418`, `transfer_job.rs:187-210`): the listing is
  read again, but undo and the message know nothing of the half done.
- **Size.** `app.rs` holds 3,499 lines and `App` about a hundred fields; `scenarios.rs` 3,913
  lines. The split into `app/*.rs` (drag, tabs, path, search…) is the right direction; the
  menus (`menu_items`, `submenu_items`, `run`) and the transfers are the next to move out.
- **No blocking I/O in `update` or `view`.** Checked: the reads of the disk are in tasks or
  threads (`read_location`, `columns`, `disclose`, `thumbs`, `type_icons`), apart from the
  preferences read once before the first frame (`app.rs:862`).
- **Tests.** Good headless coverage of the application, real Wayland tests both ways. Missing:
  conflicts and progress of drops, the default action across disks, keys held during a drag
  from another application, a drop while the folder is read again, undo after « Ignorer ».

## 4. Plan

One pull request per lot, each with its tests, merged when green.

| Lot | What | Fixes |
| --- | --- | --- |
| E-24 | This audit | |
| E-25 | Drops and pastes from other applications through the transfer job (taken names, progress, stop, undo); the drop target kept by path; undo after « Ignorer »; copy by default across file systems; Ctrl+drop in the same folder duplicates; « Coller » for the session's clipboard | D1, D2, D4, D5, D9, D13 |
| E-26 | Shift moves, Alt makes links; the compositor chooses the action from the keys held (Ctrl copy, Shift move), so that drags from other applications follow them | D3 |
| E-27 | Feedback and more targets: the sidebar's places lit, columns and gallery lit, autoscroll at the edges, tabs and breadcrumb take drops and spring | D6, D7, D8 |
| E-28 | Compress and extract, brought forward by the owner's report: no « Décompresser », a zip opened nothing | |
| E-29 | Properties with permissions | |
| E-30 | Type-ahead | |
| later | Operations queue (D14), server by address, own favourites, batch rename, D10, D11, D12, D15, D16, then the refactors of section 3 | |
