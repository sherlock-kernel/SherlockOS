# ADR 0077: iCloud through Apple's web services, in a session service of our own

- Status: proposed
- Date: 2026-12-18
- Lot: IC-01 (the lots IC-02 to IC-13 follow it)

## Context

The owner asked for iCloud in Evidence, with a place to sign in to his Apple account: « ajouter
iCloud dans Evidence avec un endroit connexion ». He already uses his Apple devices with
SherlockOS: files through AirDrop (ADR 0072), AirPods (ADR 0073), and Control Room's
« Appareils Apple » page. He then asked for iCloud Photos as well, through the same sign-in,
right after iCloud Drive. His rules, not discussed here:

1. iCloud Drive is a place of Evidence's sidebar, « iCloud Drive »: files downloaded when they
   are opened, files sent when they are saved, the state of each file shown, a sane behaviour
   offline.
2. iCloud Photos is a place too, with the albums, the originals downloaded when opened, Live
   Photos and HEIC.
3. The sign-in is a « Compte Apple » section of Control Room, likely on « Appareils Apple », and
   an onboarding card in Evidence: the Apple ID and the password, then the code of a trusted
   device or of a text message. The session is kept and refreshed; its tokens go in the Secret
   Service keyring, never in a plain file. « Se déconnecter » wipes everything.
4. Clear French errors: a wrong password, an expired code, Advanced Data Protection, a locked
   account, Apple refusing.
5. Features are on by default and visible, at the level of the best product of their kind.
6. Nothing is logged of the credentials or tokens; what comes from Apple's servers is untrusted
   data; tests never contact Apple: a fake iCloud server stands in for it.

### What Apple offers

Apple publishes no interface for iCloud Drive or iCloud Photos outside its own systems and
iCloud for Windows. Everything that works on Linux speaks to the web services iCloud.com's pages
use, signed in as a browser would:

- **The sign-in** (`idmsa.apple.com/appleauth/auth`): SRP-6a over the 2048-bit group of RFC 5054
  with SHA-256, the password first hashed and stretched with PBKDF2 (protocols `s2k` and
  `s2k_fo`); a code of a trusted device or of a text message when the account has two-factor
  authentication (all accounts made since 2019 have it); a trust token that spares the code for
  a while (30 days by rclone's documentation, two months by icloudpd's: Apple decides); then
  `setup.icloud.com/setup/ws/1/accountLogin`, which gives the session's cookies and the address
  of each service (`webservices`).
- **iCloud Drive**: `drivews` lists folders (`retrieveItemDetailsInFolders`), creates, renames,
  moves and trashes; `docws` gives a download address and takes uploads in three steps
  (`upload/web`, the bytes, `update/documents`).
- **iCloud Photos**: CloudKit's `ckdatabasews`, database `com.apple.photos.cloud`, zone
  `PrimarySync`: the library, the smart albums (favourites, videos, screenshots…) and the user's
  albums are record queries; each photo is a master and an asset with its resources (the
  original, the Live Photo's video, JPEG renderings down to a thumbnail), each with a download
  address that expires.
- **Advanced Data Protection** (ADP) encrypts Drive and Photos end to end and turns off the web
  access; with « Autoriser l'accès aux données » (iOS 26.4; « Accéder aux données iCloud sur le
  Web » before) turned back on, each web session must be approved on a trusted device, for about
  an hour at a time. `setup/ws/1/requestWebAccessState` says both: `isWebAccessAllowed` and, for
  ADP, `isICDRSDisabled`.
- **Calendars and contacts** are CalDAV and CardDAV (`caldav.icloud.com`,
  `contacts.icloud.com`), with an app-specific password; they are not end to end encrypted, even
  with ADP. This is the one official and stable path.

The iCloud terms forbid « accessing the Service through any automated means, like scripts or web
crawlers ». A client that does what the user asks, when he asks it, is what iCloud for Windows
and iCloud.com do; a crawler is not. The risk is real still: Apple has refused sign-ins with a
bare 503 (December 2026, a header it started to require), changed the second factor three times
in 2026, and locked an account (`-20209`) that a script signed in to every 30 s.

### What exists on Linux

| Project | What it does | What it lacks for us |
| --- | --- | --- |
| rclone `iclouddrive` (Go, MIT, 1.76.1) | Drive read and write since 1.69, SRP and Photos read-only since 1.74, a FUSE mount with a cache | Its sign-in is a text conversation (`rclone config`), its errors English sentences; the session sits in `rclone.conf`; no state per file outside its cache's folders; Photos as plain folders, without thumbnails from Apple's renderings; re-signing after a 421 broken (issue 10510) |
| pyicloud (timlaing's fork, Python, MIT), icloudpd | The most complete map of the services, Photos downloads, ADP's consent | Libraries and a command line: a Python stack in the session for a desktop service |
| kei, Skykeep, ripcord (Rust) | Photos backups; Skykeep a FUSE file system too | Young, one author each; Skykeep's GPL is compatible but its design is not ours |
| GNOME Online Accounts | Nothing: its iCloud provider (mail, CalDAV, CardDAV only) was closed unmerged in May 2024 | |
| KDE | Nothing for iCloud | |

No Linux desktop shows iCloud Drive today. The best products are iCloud for Windows (« iCloud
Drive » and « Photos iCloud » in the explorer's navigation pane, a state icon on every file,
« Toujours conserver sur cet appareil » and « Libérer de l'espace » in the menu) and the Mac's
Finder (« Télécharger maintenant », « Supprimer le téléchargement », an « Statut iCloud »
column).

## Decision

### A client of our own, in Rust, of iCloud.com's web services

The calls are the ones rclone (1.74 and later), pyicloud and icloudpd make, read from their
source and kept in one crate, `desktop/icloud`, behind types of ours: `Session`, `Drive`,
`Photos`, and one `Error` that knows every case the user must hear about. No rclone, for four
reasons:

- **One sign-in for Drive and Photos**, driven by Control Room's form, with Apple's answers read
  as data (`serviceErrors`' codes, `requestWebAccessState`'s fields) rather than an English
  sentence of another program.
- **The state of each file**, the « Toujours conserver » and « Libérer de l'espace » of the best
  products, and a known behaviour offline: our file system knows what it has and what it sends.
- **Photos as the owner wants them**: albums, Live Photos as their two files, thumbnails from
  Apple's own renderings so that browsing the library does not download the originals.
- **The session in the keyring**: rclone keeps its cookies and trust token in its configuration
  file.

What it costs: Apple's changes are ours to follow. The calls sit in one crate, each with its
fixture in the fake server; rclone, pyicloud and icloudpd are what we compare against when
Apple changes something, and their issues are watched like Arch's news (`third-party-watch`).

The HTTP client is the workspace's: reqwest over rustls on aws-lc-rs, checked against the
system's roots (as sherlockd's MCP client, lot A-57), blocking, without its cookie store: the
session's cookies are a jar of ours, kept with the session.

### A session service, `sherlockos-icloud`

One program in the session (`desktop/icloud-agent`), kept by `sherlockos-session` like the
earbuds' service, owns the session and everything that speaks to Apple. It serves
`org.sherlockos.ICloud1` on the session bus: the state (`signed-out`, `signing-in`,
`needs-code`, `approving`, `ready`, `offline`, `needs-password`, `blocked`), the account's name
and Apple ID, the methods `SignIn(apple_id, password)`, `SendCode(code)`, `SendSms(phone)`,
`SignOut()`, `Download(paths)`, `Keep(paths, on)`, `FreeUp(paths)`. Control Room, Evidence and
the bar are its clients; none of them speaks to Apple.

The password crosses the bus once, in `SignIn`, and is dropped (zeroed) once SRP's proof is
made. It is never kept: when the session cannot be renewed with what the keyring holds, the
state becomes `needs-password`, a notification says « Reconnecte-toi à ton compte Apple » and
opens Control Room, where the password alone is asked (the trust token spares the code).

### The session in the Secret Service keyring

One item of schema `org.sherlockos.ICloud`, attribute `account` (the Apple ID in lower case):
the session token, the trust token, the cookies of `icloud.com`, the account's country, the
`dsid` and the services' addresses, as one JSON document. Nothing of it is written elsewhere: no
file, no log, no command line. Without a keyring, or with a locked one, the session is not kept:
the account works until the service stops, and Control Room says so. « Se déconnecter » deletes
the item, the cache, the mount and the service's memory, then tells Apple
(`setup/ws/1/logout`) when the network is there.

The session is renewed at the service's start, after a sleep and every 6 hours: `validate`
first; on 421, `accountLogin` again with the session and trust tokens; when that fails, the
password is asked as above. A sign-in with the password is never repeated without the user: no
automatic retry after a 401, 403 or 503, and after Apple refuses, nothing is tried for 15 minutes
(the account-lock risk above).

### iCloud Drive: a FUSE file system the service mounts

The service mounts iCloud Drive with FUSE (`fuser`, without libfuse: `fusermount3` mounts) at
`$XDG_RUNTIME_DIR/sherlockos-icloud/iCloud Drive`, the way gvfs mounts the servers (ADR 0069).
Every program sees the files there; Evidence names the place « iCloud Drive » in its sidebar,
its path bar and the open and save dialogs. Not in the home folder: an indexer, a backup or a
`du` walking the home would download the whole drive.

- **The tree** is kept in the cache (`~/.cache/sherlockos/icloud/<account>/`, 0700): each
  folder's listing as Apple gave it, read again when a folder is opened and its copy is older
  than 30 s, and kept when the network is not there.
- **Opening** a file whose content is not in the cache downloads it first; its size and date
  are known before, from the listing. Reading a downloaded file reads the cache.
- **Writing** writes the cache; the file is sent when it is closed (`upload/web`, the bytes,
  `update/documents`), then its listing is read again. Folders are created, files renamed,
  moved and put in iCloud's trash (« Suppressions récentes », 30 days) with the network only.
- **The state of each file** is an extended attribute, `user.sherlockos.icloud.state`:
  `cloud` (in iCloud only), `local` (downloaded), `kept` (« Toujours conserver sur cet
  appareil »), `downloading`, `waiting-upload`, `uploading`, `error`. Evidence draws it; other
  programs ignore it.
- **The cache's room**: downloaded files not kept are freed oldest first when the cache passes
  its bound (10 % of the disk's free room, at least 1 GiB, at most 50 GiB), and by « Libérer de
  l'espace ». A file waiting to be sent is never freed.
- **Offline**: the tree stays browsable; a downloaded file opens; opening a file in iCloud only
  fails at once (`ENETUNREACH`) and Evidence says why; what is written waits and is sent when the
  network comes back. Creating a folder, renaming or deleting offline is refused with a reason.

### iCloud Photos: a read-only place in the same file system

The same mount holds « Photos iCloud »: « Photothèque » (every photo, by month), « Favoris »,
« Vidéos », « Captures d'écran », « Live Photos » and the user's albums. A photo is its original
under its own name (`IMG_0042.HEIC`); a Live Photo adds its video (`IMG_0042.MOV`). Originals
download when opened, like Drive's files; Evidence's thumbnails and Quick Look of a photo not
downloaded come from Apple's renderings (`resJPEGThumbRes`, `resJPEGMedRes`), which the service
puts in the freedesktop thumbnail cache. HEIC is decoded as everywhere else (lot Q-307). Read
only at first: deleting or adding photos is a later decision.

SherlockOS has no Photos application: Evidence's gallery view is where the photos are shown.

### Advanced Data Protection and the web access

After the sign-in, `requestWebAccessState` is read:

- `isWebAccessAllowed` false: « L'accès aux données iCloud sur le Web est désactivé », with the
  steps on the iPhone (« Réglages › ton nom › iCloud › iCloud.com › Autoriser l'accès aux
  données ») and a « Réessayer » button.
- `isICDRSDisabled` true (ADP): first lots, « La Protection avancée des données est activée »:
  what it is, that iCloud Drive and Photos cannot be reached without the approval on a trusted
  device, the two ways out (allow the web access and approve, lot IC-10; or turn ADP off). Lot
  IC-10 adds the approval itself (`enableDeviceConsentForPCS`, then `requestPCS` for
  `iclouddrive` and `photos`), best effort: icloudpd's users still meet failures with it. The
  service polls for the approval for 5 minutes (state `approving`), keeps the PCS cookies with
  the session in the keyring, asks them again at each renewal, and says `adp-expired` when an
  approval given once is over; « Demander l'approbation sur l'iPhone » asks again.

### Errors

Each error is a case of `icloud::Error`, said in French by Control Room and Evidence:

| Case | Read from | What the user reads |
| --- | --- | --- |
| Wrong Apple ID or password | 401 `-20101`, 403 `-20751` | « L'identifiant Apple ou le mot de passe est incorrect. » |
| Wrong code | `-21669`, `securityCode.valid` false | « Ce code n'est pas le bon. Vérifie-le ou demandes-en un autre. » |
| Code expired, too many codes | `securityCodeLocked`, `tooManyCodesValidated`, `tooManyCodesSent`, the step's session gone (401 on `verify`) | « Ce code a expiré. Demandes-en un nouveau. » / « Trop d'essais. Attends quelques minutes avant de réessayer. » |
| Account locked | `-20209` | « Ce compte Apple est verrouillé pour des raisons de sécurité. » with the link to iforgot.apple.com, never retried |
| ADP, web access off | `requestWebAccessState` | as above |
| Apple refusing | 503 HTML, a bare 403, 429 | « Apple refuse la connexion pour le moment. Réessaie dans 15 minutes. » |
| A security key only | `fsaChallenge`, no code offered | « Ce compte demande une clé de sécurité, que SherlockOS ne sait pas encore utiliser. » |
| No network | the connection | « Pas de connexion à Internet. » |
| Anything else | | « iCloud a répondu de façon inattendue. » and the case in the service's log, without a secret |

### Calendars and contacts: CalDAV and CardDAV, after Drive and Photos

Calendars in the bar's calendar panel and contacts are worth having, and the official path
(CalDAV, CardDAV, an app-specific password made on account.apple.com) is stable. SherlockOS has
neither a calendar nor a contacts application: the bar's panel is a month's grid. They come after
Drive and Photos (lots IC-11 and IC-12), from the same « Compte Apple » card.

### Trust in what comes from Apple

Everything read from Apple's servers is untrusted: answers are bounded before they are parsed
(4 MiB for a listing), names are cleaned (no `/`, no NUL, no control or reordering character,
255 bytes, not `.` nor `..`; NFD names made NFC), sizes and dates bounded, the services'
addresses accepted only in `https` on a host ending in `.icloud.com` or `.icloud.com.cn`, a
download written in the cache under a name of ours, never Apple's. `docs/icloud-threat-model.md`
holds the threat model.

## Consequences

- One more program in the session, idle when no account is signed in; one more crate to keep
  in step with Apple's changes, with its fake server.
- Control Room's « Appareils Apple » page is always shown: « Compte Apple » first, AirDrop's
  cards only when the Wi-Fi card can.
- Evidence gets an « iCloud » section in its sidebar: « iCloud Drive » and « Photos iCloud »,
  and an onboarding card in it while no account is signed in.
- `fuse3` becomes a dependency of the shell's package (gvfs already pulls it).
- No real account in the CI: the fake server proves the flows, the owner's account proves Apple
  (`docs/icloud-test-plan.md`). Each pull request says which.
- Security keys (FIDO), the HSA2 « bridge » Apple is moving its web second factor to, and shared
  folders of others are out of the first lots.

The lots, in order of value: IC-02 the sign-in in `icloud` with the fake server; IC-03 Drive's
calls; IC-04 the service, its bus and the keyring; IC-05 Control Room's « Compte Apple »; IC-06
the file system; IC-07 Evidence's place, states and menu; IC-08 Photos' calls; IC-09 Photos in
the file system and Evidence; IC-10 ADP's approval; IC-11 calendars; IC-12 contacts; IC-13 the
owner's test plan on his account.

## What would change our mind

- Apple publishing an interface, or iCloud for Windows' protocol becoming usable: the crate
  follows it.
- rclone giving a library or a machine interface that covers the sign-in's cases and the state
  of each file: then the Drive's calls could be its, and the crate keeps the sign-in.
- Apple locking or refusing accounts used this way despite the limits above: the feature goes
  behind a warning, or away.
- The HSA2 bridge replacing the code endpoints for good: the second factor follows it (pyicloud
  has it).
- The owner wanting the session renewed without ever typing the password again: the password
  would go in the keyring too, a choice for him to make.
