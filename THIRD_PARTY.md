# Third-party works

The code of SherlockOS is under GPL-3.0-or-later (`LICENSE`, `NOTICE`). The name, the logo and
the mascot are reserved (`TRADEMARKS.md`). This page lists what comes from elsewhere: the works
stored in this repository, the Rust crates built into the programs, and the programs that
SherlockOS starts without shipping them. Each keeps its own license.

## Stored in this repository

| Work | Files | License | Notes |
| --- | --- | --- | --- |
| Inter, by The Inter Project Authors | `desktop/sherlock-ui/fonts/InterVariable.ttf` | SIL Open Font License 1.1 | Text: `desktop/sherlock-ui/fonts/Inter-OFL.txt`. Built into the programs with `include_bytes!` |
| JetBrains Mono, by The JetBrains Mono Project Authors | `desktop/sherlock-ui/fonts/JetBrainsMono-Regular.ttf` | SIL Open Font License 1.1 | Text: `desktop/sherlock-ui/fonts/JetBrainsMono-OFL.txt`. Built in |
| Space Grotesk, by The Space Grotesk Project Authors | `desktop/sherlock-ui/fonts/SpaceGrotesk-Variable.ttf` | SIL Open Font License 1.1 | Text: `desktop/sherlock-ui/fonts/SpaceGrotesk-OFL.txt`. Built in |
| The `gtk_shell1` protocol, by the GTK authors | `desktop/shell-protocol/protocol/gtk-shell.xml` | LGPL-2.1-or-later, as GTK | Copied unchanged from GTK (`gdk/wayland/protocol/gtk-shell.xml`, commit b3d08d3e). Read at build time to generate the compositor's side of the protocol (lot D-36e) |
| Emoji names and keywords in French, from Unicode's CLDR (annotations and derived annotations) and `emoji-test.txt` (Emoji 18.0, kept up to 16.0) | `desktop/launcher/locales/fr/emoji.tsv` | Unicode License v3 | Written by `desktop/launcher/locales/make-emoji.py`; built into the launcher with `include_str!` for its « Émojis » section (lot A-55). The license is permissive (MIT-like) and compatible with the GPL |
| The messages of Quick Share (Nearby Connections, UKEY2, SecureMessage, Nearby Sharing), by Google, as NearDrop keeps them | `desktop/quick-share/src/proto.rs` | Apache-2.0 | Only the fields used, written by hand as Rust structures from the `.proto` files (`NearbyShare/ProtobufSource` of NearDrop, Unlicense, which also documents the protocol): their names, numbers and types (ADR 0079) |

The OFL allows bundling the fonts with GPL software, as long as the fonts are not sold on their
own and keep their license text, which sits beside each of them.

Everything else was made for this project:

| Work | Files | Status |
| --- | --- | --- |
| Application icons (Evidence, Control Room, Inquiry, Lab, Games, Installer) | `desktop/sherlock-ui/icons/` | Drawn for SherlockOS, under the license of the code, except the Sherlock icon (reserved, `TRADEMARKS.md`) |
| Cursors | `assets/cursors/` | Drawn for SherlockOS after the project's own boards, under the license of the code |
| Test icons and desktop entries | `desktop/*/fixtures/` | Made up for the tests, under the license of the code |
| Logo, mascot pictures, wallpapers, lock pictures | see `TRADEMARKS.md` | Reserved, not under the license of the code |
| Design boards | `docs/design/` | The project's visual reference. The pictures of the mascot in them are reserved |
| Shaders | `desktop/compositor/src/shaders/`, `desktop/sherlock-3d/src/*.wgsl` | Written for SherlockOS, under the license of the code |

### Logos in the developer icons

The developer's file icons of SherlockOS's theme (`assets/icons/source/`, lot UI-13e) were drawn
by the author on the theme's blank sheet; some badges trace a project's logo, under that
logo's license:

| Logo | Icon | Author | License |
| --- | --- | --- | --- |
| The Go gopher | `text-x-go` | Renee French | Creative Commons Attribution 3.0 (CC BY 3.0) |
| The Git logo | `text-x-gitignore` | Jason Long | Creative Commons Attribution 3.0 (CC BY 3.0) |
| The Ruby logo | `application-x-ruby` | Yukihiro Matsumoto | Creative Commons Attribution-ShareAlike 2.5 (CC BY-SA 2.5) |
| The CSS logo | `text-css` | the CSS logo's authors | Creative Commons Attribution 3.0 (CC BY 3.0) |
| The WebAssembly logo | `application-wasm` | Carlos Baraza, for the WebAssembly project | CC0 1.0, public domain |

The other names and marks the badges show (Java, Kotlin, Rust, Python, TypeScript, JavaScript,
C#, PHP, Gradle, Maven, Vue, Svelte, Jupyter and the others) belong to their owners. They are
used only to name the types of files these icons stand for, which they do not endorse.

Not stored here: Sherlock's 3D model (`sherlock.glb`). `just mascot` downloads it from the
repository `dodolereporter/sherlock` at a pinned revision and checks its SHA-256 (ADR 0024). It
is reserved like the rest of the mascot.

Not stored here either: esctest2 (George Nachman and Thomas E. Dickey, GPL-2.0), the terminal
conformance suite Inquiry's tests run. `just esctest` downloads it from
`github.com/ThomasDickey/esctest2` at the commit and SHA-256 of
`desktop/terminal/tests/conformance/esctest.pin`; it runs as a separate program in a terminal
pane, and nothing of it is copied into this repository or the system.

## Rust crates

The programs are built from about 490 crates of crates.io, pinned in `Cargo.lock`. All of them
are under permissive licenses compatible with GPL-3.0-or-later:

| License (as declared) | Crates |
| --- | --- |
| MIT, Apache-2.0, or either of them | almost all |
| Zlib, BSD-2-Clause, BSD-3-Clause, ISC, BSL-1.0, CC0-1.0, Unlicense, 0BSD, Unicode-3.0 (alone or as an option) | a few dozen |
| Apache-2.0 OR GPL-2.0-only | `self_cell`: used under Apache-2.0 |
| MIT OR Apache-2.0 OR LGPL-2.1-or-later | `r-efi`: used under MIT or Apache-2.0 |

The main ones:

| Crate | Role | License |
| --- | --- | --- |
| `smithay` 0.7 | Wayland compositor library | MIT |
| `iced` 0.14, `iced_exwlshell` | Toolkit of the shell and the applications, layer-shell | MIT |
| `wgpu`, `naga` | GPU rendering | MIT OR Apache-2.0 |
| `tiny-skia` | Software rendering | BSD-3-Clause |
| `cosmic-text`, `rustybuzz`, `swash`, `fontdb` | Text layout and font rasterization | MIT, or MIT OR Apache-2.0 |
| `resvg`, `usvg`, `image`, `png`, `zune-jpeg` | Pictures and icons | MIT OR Apache-2.0 (and Zlib) |
| `gltf`, `glam` | Sherlock's 3D model | MIT OR Apache-2.0 |
| `zbus` | D-Bus | MIT |
| `x11rb` | XWayland window manager, X11 clipboard | MIT OR Apache-2.0 |
| `calloop`, `drm`, `gbm`, `input`, `libseat`, `xkbcommon`, `wayland-protocols` | Real session: event loop, KMS, input, seats, keymaps | MIT |
| `tokio`, `tracing`, `serde`, `serde_json` | Runtime, logs, data | MIT, or MIT OR Apache-2.0 |
| `unicode-normalization` | iCloud Drive's names, which Apple sends decomposed, made composed (ADR 0077) | (MIT OR Apache-2.0) AND Unicode-3.0 |
| `quick-xml`, `flate2` | The store's AppStream catalogs: XML read as a stream, gzip | MIT; MIT OR Apache-2.0 |
| `hayro-jpeg2000`, `moxcms`, `pxfm` | The preview of a request from an Apple device (JPEG 2000) and its colors (ADR 0072) | MIT OR Apache-2.0; BSD-3-Clause OR Apache-2.0 |
| `crypto-bigint`, `hkdf`, `aes`, `cbc`, `hmac` | The secret exchange of the keyring's prompter (RustCrypto); `aes` also resolves the private address of the earbuds' case opening with the pair's key (ADR 0073); `crypto-bigint` and `hmac` make iCloud's SRP sign-in and its PBKDF2 (ADR 0077) | MIT OR Apache-2.0 |
| `reqwest`, `hyper`, `hyper-rustls`, `rustls` and its crate of the platform's certificate check | HTTP and TLS of the user's MCP servers at an address (lot A-57, ADR 0075) and of iCloud (ADR 0077); TLS with Android phones (ADR 0079) | MIT; MIT OR Apache-2.0; Apache-2.0 OR ISC OR MIT |
| `aws-lc-rs`, `aws-lc-sys` | The cryptography under rustls, its post-quantum key exchange included (AWS-LC, built from C) | ISC AND (Apache-2.0 OR ISC); with MIT, BSD-3-Clause and Apache-2.0 parts |
| `rcgen`, `yasna`, `time` | The computer's self-signed certificate for KDE Connect (ADR 0079) | MIT OR Apache-2.0 |
| `prost`, `prost-derive` (and `itertools`, `either`) | The messages of Quick Share, encoded and read (ADR 0079); with `aws-lc-rs` (UKEY2's P-256) and `hkdf`, `aes`, `cbc`, `hmac` (its secure channel) | Apache-2.0; MIT OR Apache-2.0 |
| `mdns-sd` (and `flume`, `spin`, `if-addrs`, `socket-pktinfo`) | The receiving window announced on the network as Quick Share's service, mDNS without a runtime (ADR 0079, lot AN-13) | Apache-2.0 OR MIT; MIT; MIT OR BSD-3-Clause |
| `qrcode` (through iced's `qr_code`, with `lyon` and `float_next_after` for its canvas) | The QR code a Galaxy phone scans to receive by Quick Share (ADR 0079, lot AN-15) | MIT OR Apache-2.0; MIT |

Apache-2.0 is compatible with version 3 of the GPL (not with version 2), which is one more
reason the project is under GPL-3.0-or-later. To list every crate with its license:

```sh
cargo metadata --format-version 1 --locked \
  | python3 -c 'import json,sys; [print(p["name"], p["version"], p["license"]) for p in json.load(sys.stdin)["packages"] if p["source"]]'
```

Every new dependency is justified in its pull request (`CONTRIBUTING.md`, rule 6), license included.

## System libraries and programs

Linked dynamically or started as separate programs, never copied into this repository:

| Component | Role | License |
| --- | --- | --- |
| libwayland, libxkbcommon, libinput, libseat, libdrm, Mesa (EGL, GBM, Vulkan) | Display, input, GPU | MIT |
| libudev (systemd) | Devices | LGPL-2.1-or-later |
| Linux-PAM | Lock screen authentication | BSD-3-Clause or GPL (dual) |
| Xwayland | X11 applications | MIT |
| greetd (lots D-24, in review) | Login screen daemon, spoken to over its socket | GPL-3.0 |
| gnome-keyring, polkit agents, xdg-desktop-portal | Session services, when installed | Their own free licenses |
| Owly (`owly`, `owlyd`), by T4T5 | AWDL and AirDrop in user space: the radio service and the command the sharing agent drives (ADR 0072). Packaged from upstream's sources with three patches (`distro/packages/owly`), started as separate programs | MIT |
| hostapd | The hidden access point of Owly's exclusive mode on cards with no ad-hoc mode | BSD-3-Clause |
| Claude Code | The model behind Sherlock: started by `sherlockd` with the user's own installation and subscription | Proprietary, Anthropic's terms. Never shipped nor modified by SherlockOS |

The packages of the future system image (`distro/`) are built from upstream sources and keep
their licenses.

## Protocol documentation

Documents read to write SherlockOS's own code; nothing of them is copied into the repository
(no code, no capture):

| Work | Used for | License |
| --- | --- | --- |
| LibrePods, by Kavish Devar and contributors (<https://github.com/kavishdevar/librepods>): `docs/AAP Definitions.md`, `docs/control_commands.md`, `docs/opcodes.md`, the parser of the case's advertisement in `linux/ble/` | AirPods' protocol (AAP) and their « Proximity Pairing » advertisement, in `desktop/earbuds` (ADR 0073) | GPL-3.0 |
| AAP-Protocol-Definition, by tyalie (<https://github.com/tyalie/AAP-Protocol-Defintion>) | The same protocol, read for comparison | No license given: read only |
| Google Fast Pair specification (<https://developers.google.com/nearby/fast-pair/specifications/introduction>) | The Message Stream's format, its RFCOMM service, « Device information event » (model id, « Battery updated ») and the battery byte (`extensions/messagestream`, `extensions/deviceinformation`, `extensions/batterynotification`), in `desktop/earbuds/src/fastpair.rs` (ADR 0073, lot EB-08) | Google Developers' terms (text under CC BY 4.0) |

## Prototypes

`prototypes/` holds throwaway programs outside the main workspace. `prototypes/toolkit-slint`
depends on Slint, which offers the GPL-3.0 among its licenses: compatible, and not part of any
SherlockOS program.
