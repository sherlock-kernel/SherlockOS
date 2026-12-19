# iCloud

iCloud Drive and iCloud Photos in Evidence, signed in from Control Room's « Compte Apple ». The
decisions are ADR 0077; the threat model is `docs/icloud-threat-model.md`; the lots are IC-01 to
IC-13 (`ROADMAP.md`). iCloud, iCloud Drive, Apple and iPhone are trademarks of Apple Inc.;
SherlockOS is not affiliated with Apple, and names iCloud only to say what it works with.

## The pieces

| Piece | Where | What it does | Lot |
| --- | --- | --- | --- |
| `icloud` | `desktop/icloud` | The client of iCloud.com's web services: the sign-in (SRP, the second factor, the trust), Drive's and Photos' calls, the errors; no interface, no thread of its own | IC-02, IC-03, IC-08 |
| The fake iCloud server | `desktop/icloud/src/fake.rs` (feature `fake`) | Apple's side for the tests, on `127.0.0.1`: accounts, codes, ADP, refusals; a drive and a library with their lots | IC-02 onwards |
| `sherlockos-icloud` | `desktop/icloud-agent` | The session service: `org.sherlockos.ICloud1` on the session bus, the session in the keyring, the FUSE file system, the cache, the uploads | IC-04, IC-06, IC-09 |
| Control Room | « Appareils Apple » › « Compte Apple » | Sign in, the code, the errors, « Se déconnecter » | IC-05 |
| Calendars | `icloud`'s `dav`, `caldav`, `ical`, `rrule`; the service's `dav`; the bar's agenda | CalDAV with an app-specific password, the events under the bar's calendar, read-only | IC-11 |
| Contacts | `icloud`'s `carddav`, `vcard`; the service's `dav`; the launcher's `contacts.rs` | CardDAV with the same password, the contacts in the launcher's search, read-only | IC-12 |
| Evidence | The « iCloud » section of the sidebar | « iCloud Drive » and « Photos iCloud », the state of each file, the menu, the onboarding card | IC-07, IC-09 |

## The sign-in, step by step

1. Control Room's form takes the Apple ID and the password and calls `SignIn`.
2. The service signs in with SRP (`signin/init`, `signin/complete`), with the trust token it
   kept, if any.
3. When Apple wants a second factor (409), the service asks the trusted devices for a code (`PUT
   verify/trusteddevice/securitycode`) and the state becomes `needs-code`, with the phone
   numbers Apple gives (partly hidden). The form shows six boxes, « Recevoir un SMS » under them.
4. `SendCode` sends the code (`verify/trusteddevice/securitycode` or `verify/phone/securitycode`),
   then `2sv/trust` gives the trust token.
5. `accountLogin` gives the cookies and the services' addresses; `requestWebAccessState` says
   whether the web access is allowed and whether ADP is on.
6. The session goes in the keyring; the state becomes `ready`; Evidence's places appear.

The errors and what each says are in ADR 0077, « Errors ».

## `icloud`, the client

A library without an interface or a thread (lot IC-02); every call blocks and the service runs
it off its bus's thread.

**SRP** (`srp.rs`). RFC 5054's 2048-bit group and SHA-256, in crypto-bigint's constant-time
arithmetic. The password's key is `PBKDF2-HMAC-SHA-256(SHA-256(password), salt, iterations)`,
the hash taken as bytes (`s2k`) or as lower-case hexadecimal text (`s2k_fo`); more than
1,000,000 rounds are refused. `x = H(salt | H(":" | key))` holds no account name;
`M1 = H(H(N) ^ H(g) | H(I) | salt | A | B | K)` and `M2 = H(A | M1 | K)`, every number padded
to 256 bytes, `I` the Apple ID in lower case. `B` outside 1..N-1, or a zero `u`, is refused.
The secrets (`a`, the key, `S`, `K`) are wiped when dropped. The tests check PBKDF2 against
RFC 7914's vector and the proofs against values computed in Python from rclone's `srp.go`.

**HTTPS** (`http.rs`). reqwest, blocking, over rustls on aws-lc-rs with the system's roots,
`https` only, no redirect followed, 15 s to connect and 30 s a call, every answer read within a
bound (1 MiB for the sign-in). `Endpoints::apple()` names Apple's three fixed hosts; a service's
address from `accountLogin` is kept only in `https` on `.icloud.com`, `.icloud-content.com`,
`.apple.com` or their `.cn` twins. The cookies are a jar of ours, by side: what Apple's sign-in
sets goes back to it only, what iCloud sets to iCloud only, nothing to a download's host. A
cookie with a control character, a `;` or past 8 KiB is dropped; a jar holds 128 at most.

**The steps** (`auth.rs`). `Client::sign_in` runs `authorize/signin`, `federate`,
`signin/init` (once more after Apple's transient `-900007`) and `signin/complete` with the trust
token kept, if any. A 409 asks for a second factor: `GET appleauth/auth` gives the phone
numbers (as Apple hides them, cleaned), then the trusted devices are asked for a code (`PUT
verify/trusteddevice/securitycode`), or, for an account without trusted devices and one
number, the text message is sent at once. `Client::send_code` sends six digits to the device's
or the phone's endpoint; a good code answered with a 409 and `securityCode.valid` or the
session's token is taken (Apple since mid-2026). `2sv/trust` gives the trust token,
`accountLogin` the cookies and the services, `requestWebAccessState` the web access and ADP.
`Client::resume` comes back to a kept session with `validate`, then `accountLogin` with its
tokens; `Client::sign_out` calls `logout` and forgets everything. The headers are the sign-in
page's, `X-Apple-Frame-Id` included (Apple answers 503 without it since December 2026).

**The session** (`session.rs`). `SessionData`: the Apple ID, the step values echoed to Apple
(`scnt`, `X-Apple-ID-Session-Id`, `X-Apple-Auth-Attributes`), the session and trust tokens,
the country, the jar, the `dsid` and the services' addresses, as one JSON document of 256 KiB at
most for the keyring. Its `Debug`, the jar's and the client's print no secret.

**iCloud Drive** (`drive.rs`, lot IC-03). `Client::list` reads a folder
(`drivews/retrieveItemDetailsInFolders`, 4 MiB at most, 100,000 items kept); `Client::download`
asks `docws/ws/<zone>/download/by_id` for the file's address, checks it, follows Apple's 330 or
another redirect at most 3 times, sends no cookie there, and writes at most the size the listing
gave: a longer or a shorter answer is an error. `Client::upload` makes the three steps:
`upload/web` (with the token of the `X-APPLE-WEBAUTH-VALIDATE` cookie, as pyicloud), the bytes
streamed as a form with one file, `update/documents` with Apple's checksums and the date in
milliseconds; a file of the same name is kept beside (Apple adds « 2 »), and `replace` writes a
document again. `create_folder`, `rename`, `move_to` and `trash` (iCloud's « Suppressions
récentes ») call `createFolders`, `renameItems`, `moveItems` and `moveItemsToTrash` with the
item's etag; a stale etag is `Conflict`. A transfer's time limit is its size at 32 KiB/s, two
minutes at least.

An item (`Item`) keeps Apple's identifiers only when they are plain ASCII without `/`
(`clean::identifier`), its name only when it can be a file name (`clean::file_name`: NFC, no
control or invisible character, `/` shown as « ∕ », not `.` nor `..`, 255 bytes with the
extension kept), its size bounded by 50 GB, its date between 1970 and 9999. An answer about
the PCS cookies is `Adp` (ADP's approval missing); a 401, 421, 423 or 450 is `Expired`: the
service renews the session with `resume` and calls again.

**iCloud Photos** (`photos.rs`, lot IC-08). CloudKit's `ckdatabasews`, database
`com.apple.photos.cloud`, zone `PrimarySync`, private database, as pyicloud and icloudpd call it
(`remapEnums` and iCloud.com's query). `Client::photo_albums` first asks `CheckIndexingState`
(three times: Apple may say `RUNNING` once for a ready library); a library still indexing is
`Indexing`. It then gives the smart albums (`AlbumKind`: the library, « Favoris », « Vidéos »,
« Live Photos », « Captures d'écran », panoramas, slow motion, time-lapse, bursts; not the
hidden photos, locked on the iPhone, nor the recently deleted) and the user's albums
(`CPLAlbumByPositionLive`, page after page by `continuationMarker`, folders walked and their
albums listed with the others, a folder not listed itself), each counted by
`HyperionIndexCountLookup` (`internal/records/query/batch`, 20 albums a batch).
`Client::photos` gives a page of an album, newest first: the library's list
(`CPLAssetAndMasterByAssetDateWithoutHiddenOrDeleted`), a smart album's
(`CPLAssetAndMasterInSmartAlbumByAssetDate` and its `smartAlbum`) or an album's
(`CPLContainerRelationLiveByAssetDate` and its `parentId`). Apple's lists go from the oldest by
rank (`startRank`, `ASCENDING`): the page is asked from the other end with the album's count, and
turned around; 100 photos a page at most.

A photo (`Photo`) is a master (the original: its name, its type, its resources) and an asset
(the dates, the favourite, the edit). Its name is the master's `filenameEnc` (Base64 of UTF-8),
cleaned like Drive's (`IMG_0042.HEIC`); without one, the identifier and the type's extension.
Its resources (`Resource`): the original, a Live Photo's video (`resOriginalVidCompl`, named
`IMG_0042.MOV`), the edited rendering (`resJPEGFull`, the asset's), and Apple's JPEG renderings,
medium (`resJPEGMed`) and thumbnail (`resJPEGThumb`). Each keeps its size (50 GB at most), its
type, its dimensions and its download address, only on Apple's hosts in `https`; `Debug` does
not print the address, which opens the file to whoever has it. A hidden or deleted photo, one
without an original or with a bad identifier, is left out. The dates are kept from 1900 to 9999.
`Client::download_resource` downloads as Drive's files do (the same code, `web.rs`): no cookie,
3 redirects at most, Apple's size exactly. The addresses expire: a refused one is `Gone`, and
`Client::photo` reads the photo again (`records/lookup` of its asset and master) with fresh
ones, or says `Gone` when it was deleted. An answer is read within 4 MiB; ADP's refusal
(« private db access disabled », a missing PCS cookie) is `Adp`, an expired web session
`Expired`, as for Drive.

**Advanced Data Protection's approval** (`pcs.rs`, lot IC-10). With ADP on,
`requestWebAccessState` says `isICDRSDisabled`, and iCloud Drive and Photos answer only with the
PCS cookies (`X-APPLE-WEBAUTH-PCS-Documents`, `X-APPLE-WEBAUTH-PCS-Photos`) that a trusted device
hands over once the user approved. As pyicloud and icloudpd ask them:

1. `Client::ask_approval` posts `enableDeviceConsentForPCS` (unless `isDeviceConsentedForPCS`
   says the consent is there already): Apple shows the request on the trusted devices and
   answers `isDeviceConsentNotificationSent`; false (no device to ask) is `AdpDenied`.
2. `Client::poll_approval`, one round each time, reads `requestWebAccessState` again until
   `isDeviceConsentedForPCS` is true: the user approved.
3. It then posts `requestPCS` with `{"appName": "iclouddrive" | "photos",
   "derivedFromUserAction": true}` (false after the first), for the services the account has,
   until each answers `status` `success`: the cookie comes with the answer. « Requested the device
   to upload cookies. » and « Cookies not available yet on server. » mean waiting; any other
   failure is `AdpDenied`. Apple gives the reason only as these English sentences, matched as
   pyicloud does.

Each round returns at once: the service polls and keeps the time limit. Apple says nothing of a
refusal on the device: it looks like no answer. The cookies are kept in the jar with the
session's others, so in the keyring only, never logged; `Debug` prints none. At each sign-in and
renewal with ADP on, `requestPCS` is asked again without bothering the user: when the consent
or the cookies are gone, the error is `AdpExpired` if the session held PCS cookies (an approval
given once is over), `Adp` otherwise. A Drive or Photos call refused for missing PCS cookies is
`Adp`.

**The errors** (`error.rs`). One case per thing the user must hear (ADR 0077's table), read from
the status, `serviceErrors`' codes (`-20101`, `-20751`, `-20209`, `-21669`) and the code's flags
(`securityCodeLocked`, `tooManyCodesSent`, `tooManyCodesValidated`). A wrong code more than 10
minutes after it was asked, or a 401 on the code's step, is « expired ». A library of Photos still
indexing is `Indexing`: its photos come later, without anything to do. `Error::pause` says
which ones leave Apple alone for a while; `Error::id` names each case on the bus. Anything else
is `Unexpected`: the step, the status and Apple's code, cleaned, for the log.

## `sherlockos-icloud`, the service

`desktop/icloud-agent` (lot IC-04). `sherlockos-session` starts and keeps it in the desktop
mode; a second one finds `org.sherlockos.ICloud1` taken and stops. Signed out, it asks nothing
of Apple.

**The bus.** `org.sherlockos.ICloud1` at `/org/sherlockos/ICloud1` on the session bus:

| Method | What it does |
| --- | --- |
| `SignIn(s apple_id, s password)` | Signs in; the password is dropped once Apple answered |
| `SendCode(s code, u phone)` | The code of a trusted device (`phone` 0) or of the text message sent to `phone` |
| `SendSms(u phone)` | Sends the code by text message to this number instead |
| `Retry()` | After ADP, the web access, Apple refusing or the network: asks again with the kept session |
| `Approve()` | ADP's approval asked on the trusted devices (lot IC-10), while ADP blocks the account (`adp`, `adp-denied`, `adp-expired`) |
| `SignOut()` | Forgets everything (below) |
| `Download(as paths)` | « Télécharger maintenant »: the files, or everything the folders hold, downloaded (lot IC-06) |
| `Keep(as paths, b on)` | « Toujours conserver sur cet appareil »: downloaded and never freed; a kept folder's new files too |
| `FreeUp(as paths)` | « Libérer de l'espace »: the contents removed from the cache, no longer kept; a file waiting to be sent stays |

The methods return at once; the answer comes as the properties change, each announced by
`PropertiesChanged`: `State` (`signed-out`, `signing-in`, `needs-code`, `ready`, `offline`,
`needs-password`, `blocked`, `approving`), `AppleId`, `Name`, `Error` (`icloud::Error::id`, empty for
none), `Phones` (`a(us)`, the numbers as Apple hides them), `CodeSent` (`device`, `sms:<id>`),
`Drive`, `Photos`, `PausedUntil` (seconds since the epoch: nothing is asked to Apple before),
`Kept` (the session is in the keyring). Read when asked, not announced: `DrivePath` (where iCloud
Drive is mounted, empty when it is not), `PhotosPath` (where Photos iCloud is, lot IC-09) and
`Pending` (the files waiting to be sent). The paths of `Download`, `Keep` and `FreeUp` are
absolute, in a mount; in Photos iCloud, `Download` and `FreeUp` only (nothing is kept there by
choice).

**The states.** A wrong password leaves `signed-out` with the error; a wrong or expired code
stays on `needs-code`. ADP, the web access off and new terms are `blocked`: the session is kept,
and « Réessayer » (`Retry`) comes back without the password once the user changed the setting.
Apple refusing pauses every call for 15 minutes (`PausedUntil`); a sign-in in that time is
answered `refused` without asking Apple.

**ADP's approval** (lot IC-10). Blocked by ADP (`Error` `adp`, `adp-denied` or `adp-expired`),
`Approve` sends the request to the trusted devices and the state becomes `approving`; the
service asks Apple every 5 seconds whether the user approved and the cookies came, then renews
the session and is `ready`. After 5 minutes without them, it gives up: `blocked` with
`adp-denied`, and `Approve` can be called again. A renewal meanwhile is left aside. The
approval's end is found at the renewal (every 6 hours, after a sleep, `Retry`), and by iCloud
Drive's file system: a call refused for missing PCS cookies fails at once and asks the renewal,
which gets the cookies again or says `adp-expired` (`blocked`, the drive offline), and Control
Room offers the approval again.

**The session in the keyring.** One item of schema `org.sherlockos.ICloud` (attributes
`xdg:schema`, `service=icloud`) in the default collection, labelled « Compte Apple (iCloud) »:
the JSON of `SessionData` (the trust token, the session token, the cookies, the services'
addresses). Never the password. A locked keyring is not asked to open: the session then lives in
the service's memory (`Kept` false) and the next session asks the password again.

**The renewal.** At the start, after the computer wakes up (logind's `PrepareForSleep`), every
6 hours, and every 5 minutes while offline: `validate`, then `accountLogin` with the kept tokens
when the web session ended. When Apple refuses the tokens too, the state becomes
`needs-password` and a notification says « Reconnecte-toi à ton compte Apple »; a click opens
Control Room on « Appareils Apple ». The password alone is enough: the trust token spares the
code.

**« Se déconnecter ».** `logout` to Apple when it can be reached, the keyring item deleted, the
cache `~/.cache/sherlockos/icloud` deleted, the memory emptied. The next sign-in asks the code
again.

**« Se déconnecter »** unmounts iCloud Drive and Photos iCloud too, before their cache is
deleted; a file written and not sent yet is lost with it.

**The log.** The state and the error's identifier, never the Apple ID, a password, a code or a
token: `tests/log.rs` signs in, renews, fails and signs out under a subscriber that records
everything, and looks for each.

## iCloud Drive's file system

`desktop/icloud-agent/src/drive` and `fuse.rs` (lot IC-06). While an account is there (ready,
offline, blocked or waiting for its password), the service mounts iCloud Drive with FUSE at
`$XDG_RUNTIME_DIR/sherlockos-icloud/iCloud Drive`: `fuser` speaks the protocol without
libfuse, `fusermount3` (package `fuse3`) mounts, and unmounts once the service is gone
(`auto_unmount`; with a fusermount3 older than 3.15, which cannot do it without `allow_other`, the service unmounts as it stops, and a mount left by a crash is detached at the next start). The mount is the user's alone (`default_permissions`, folders 0700, files
0600, no `allow_other`), without devices nor set-user-ID; four threads serve it, so that a
download blocks one of them only. Apple is asked only while the account is `ready`.

**The cache** is the account's folder of `~/.cache/sherlockos/icloud` (a hash of the Apple ID,
0700): `listings/` (each folder's listing, named by a hash of its identifier), `files/` (the
contents, under numbers of ours, never Apple's names) and `index.json` (each file's content,
whether it is whole, kept, waiting to be sent, when it was last used; the kept folders; the files
made here not sent yet). Each is written to a temporary file then renamed.

| What a program does | What happens |
| --- | --- |
| Lists a folder | From Apple when its copy is older than 30 s, from the cache otherwise or offline; a folder never listed offline is `ENETUNREACH` |
| Opens a file in iCloud only | Downloaded into the cache first (`downloading`), then read from it; offline, `ENETUNREACH` at once |
| Opens a downloaded file | Read from the cache, online or not; a newer content on iCloud (another etag) is downloaded again |
| Writes and closes | Written to the cache, sent 2 s after it is closed (`waiting-upload`, `uploading`), the same document when it is one of iCloud's; offline, it waits, even across a restart |
| Makes a file | Made in the cache and sent once closed, offline too |
| Writes a copy and renames it over a file (an editor's save) | The copy becomes the file's new content, sent as the same document: no « Notes 2.txt », no copy left on iCloud |
| Makes a folder, renames, moves, deletes | Done on iCloud (`createFolders`, `renameItems`, `moveItems`, `moveItemsToTrash`, « Suppressions récentes »); offline, `ENETUNREACH`; a folder with something in it is not removed (`ENOTEMPTY`) |
| Reads `user.sherlockos.icloud.state` | `cloud`, `local`, `kept`, `downloading`, `waiting-upload`, `uploading` or `error`; a folder says `kept` when it or one above it is kept |
| `stat` | Apple's size and date; a file in iCloud only takes no block, so `du` says 0 |
| `statfs` | The cache's disk: what can be written before it is sent |

Two items whose names are one once cleaned (NFD and NFC, a `/` shown as « ∕ ») are told apart:
« Café (2).txt ». A file deleted on iCloud leaves the tree and the cache when its folder is
listed again; one written here and deleted on iCloud is sent again as a new file. A file sent
while a listing already showed it is not shown twice.

**The cache's room**: downloaded files not kept are freed oldest first once the cache passes 10 %
of the disk's free room (at least 1 GiB, at most 50 GiB). A kept file, a file waiting to be sent
and an open file are never freed.

**The session**: the file system's calls use clients made from the session the agent keeps,
handed over each time it changes. A call Apple answers « session ended » asks the agent to renew
it (once a minute at most), waits for the new session up to 20 s and calls once more.

## iCloud Drive in Evidence

`desktop/evidence/src/icloud.rs`, `app/icloud.rs` and `view/icloud.rs` (lot IC-07). Evidence never
speaks to Apple: it reads the mount and follows `org.sherlockos.ICloud1` on the session bus (its
`State` and `Pending`, again after each of its signals and when the service starts or stops).

- **The sidebar** has an « iCloud » section after the favourites, as in the Finder, with
  « iCloud Drive » always there. Offline, its icon is the network crossed out; the files waiting
  to be sent are counted beside it.
- **Without an account** (or without the service), « iCloud Drive » shows a card in the listing's
  place: what it is, and « Se connecter au compte Apple », which opens Control Room's « Compte
  Apple » (`control-room --page apple`). While a sign-in goes on, the card says it continues there.
- **The path bar** starts at « iCloud Drive », and the window's title names it.
- **Each file** shows its state beside its name, in the four presentations: a cloud while it is
  in iCloud only, a turning circle while it downloads, an arrow up while it waits to be sent or
  goes, a salmon cloud after a failure; nothing once it is here. The state is the extended
  attribute `user.sherlockos.icloud.state`. A file in iCloud only is not downloaded for its
  preview nor its thumbnail, and a folder is not opened to count its items.
- **The menu** of a selection in iCloud Drive has, after « Demander à Sherlock » : « Télécharger
  maintenant » (while one is in iCloud only and Apple is in reach), « Conserver le
  téléchargement » (ticked when all are kept; it takes them back), « Libérer de l'espace » (while
  one is downloaded). A folder gets all three. They call `Download`, `Keep` and `FreeUp`.
- **The banner** above the listing, in iCloud Drive: offline (the downloaded files open, the
  changes leave once the connection is back, how many wait), the session ended (« Se
  reconnecter »), iCloud refusing (« Voir pourquoi »), both buttons opening Control Room.
- **Deleting** asks first, as on a server, rather than downloading everything into the trash
  here: « Supprimer d'iCloud Drive ? », the items staying 30 days in « Suppressions récentes ».
- The folder shown is read again every 3 s: the mount sends no inotify event, and the states
  change as files come and go.

## Photos iCloud's file system

`desktop/icloud-agent/src/photos` (lot IC-09). Beside iCloud Drive, while an account is there,
the service mounts the photo library read only at `$XDG_RUNTIME_DIR/sherlockos-icloud/Photos
iCloud` (`ro`, folders 0500, files 0400, the user's alone), and unmounts it at sign-out. Apple is
asked only while the account is `ready` and has iCloud Photos (`Photos`). The tree is the one
iCloud for Windows and the Finder give a library, with the Photos app's names:

| Folder | What it holds |
| --- | --- |
| « Photothèque/<année>/<année>-<mois> <nom> » | Every photo, by the month it was taken in the computer's time zone (« 2026-12 décembre »: sorted by name, the months are in order); « Photothèque/Sans date » for those Apple gives no date |
| « Favoris » | Always there, as in Photos |
| « Vidéos », « Live Photos », « Captures d'écran », « Panoramas », « Ralentis », « Accélérés », « Rafales » | Apple's smart albums, each shown while it holds something |
| « Albums/<nom> » | The user's albums, those of folders with the others; two of one name told apart (« Famille (2) ») |

**A photo** is a file named as on the iPhone (`IMG_0042.HEIC`), cleaned as Drive's names; two of
one name in a folder are told apart from the oldest, so that a new photo never renames one already
there. Its size is the original's, its date the day it was taken. A Live Photo's video is beside
it (`IMG_0042.MOV`). The original is the file, never an edit.

**The months need every photo's date.** The service walks the library once in the background, a
page of 100 at a time (`CPLAssetAndMasterByAssetDateWithoutHiddenOrDeleted`), and keeps the walk
in the cache. Until the first walk ends, « Photothèque » shows what is walked, the newest months
first, and the root's attribute `user.sherlockos.icloud.library` says `loading:<walked>/<photos>`.
Then it checks Apple's count every 5 minutes: new photos are read from the newest page down to the
first page already known; a count lower than the walk (a deletion), a walk older than a day or a
walk stopped half-way walk the whole library again, the old walk shown meanwhile. A library iCloud
still indexes (`Error::Indexing`) says `indexing`, and is asked again at the next check. The
albums and their counts are asked at most once a minute; an album is read when it is opened, again
when Apple counts another number or after 30 minutes; from the cache offline.

**Downloads.** An original or a video is downloaded into the cache when it is opened, its download
addresses asked again (`records/lookup`) when they are older than 30 minutes, never kept on disk,
or when Apple refuses them; a photo deleted meanwhile is `ENOENT` and its state `error`. Offline,
what is here opens and the rest fails at once (`ENETUNREACH`). Whatever writes is `EROFS`.
`user.sherlockos.icloud.state` says `cloud`, `local`, `downloading` or `error`, as Drive's.

**Apple's renderings.** Each photo's attributes `user.sherlockos.icloud.thumbnail` and
`user.sherlockos.icloud.preview` name, relative to the mount, Apple's JPEG renderings
(`resJPEGThumb`, `resJPEGMed`): hidden files of `.renderings`, named by a hash of the photo's
identifier, not listed, downloaded when read. A HEIC, a video, a RAW or a photo in iCloud only is
shown from them, without its original. The thumbnails of a folder opened are downloaded in the
background (2,000 at most, the folder opened last first).

**The cache** is the account's `photos/` folder: `albums.json`, `lists/` (each album's photos and
the library's walk, named by a hash of the album's identifier), `files/` (originals, videos and
renderings under numbers of ours) and `index.json`. Its room is Drive's rule, counted apart: the
oldest content is freed first past 10 % of the disk's free room (at least 1 GiB, at most
50 GiB). « Libérer de l'espace » frees the originals and videos and keeps the renderings, so that
the library still shows offline.

## Photos iCloud in Evidence

`desktop/evidence/src/icloud.rs`, `app/icloud.rs`, `view/icloud.rs` (lot IC-09).

- **The sidebar's « iCloud »** has « Photos iCloud » under « iCloud Drive », always there, with
  the eight petals of Photos; the path bar starts at « Photos iCloud ».
- **The grid** is the presentation of every folder there until the user chooses another one, as
  Photos shows a library. The thumbnails and the preview (the gallery's large picture, Quick
  Look) come from Apple's renderings: a HEIC needs no decoder, a video shows its picture, and
  nothing downloads the original.
- **The menu** keeps what reads and what copies out: « Ouvrir », « Ouvrir avec », « Demander à
  Sherlock », « Télécharger maintenant », « Libérer de l'espace », « Copier », « Copier dans
  Images » (the selection copied into the Pictures folder through the transfers, as iCloud for
  Windows downloads), « Copier le chemin », « Propriétés ». Cut, paste, rename, duplicate,
  compress, tags, a new folder and delete are not offered; their keys, and a drop there, say
  « Photos iCloud est en lecture seule : copie une photo ailleurs pour la modifier. ». A photo
  dragged out is copied, never moved.
- **The banner**: offline (the photos downloaded open, the others come back with the
  connection), while iCloud indexes the library (« iCloud prépare encore ta photothèque… »), and
  during the first walk (« Chargement de ta photothèque : 1 200 photos sur 15 000… »), read from
  the root's attribute with each listing.
- **Without an account**, the card « Tes photos iCloud, dans Evidence » and « Se connecter au
  compte Apple ».

## Control Room, « Compte Apple »

Lot IC-05. « Appareils Apple » is always in the sidebar now; its first card is the account
(`desktop/control-room/src/icloud.rs`, the view in `pages/apple.rs`, the texts in
`sherlock_ui::icloud`). It reads `org.sherlockos.ICloud1`'s properties as the page opens and
every few seconds while it shows, never starts the service, and says:

- **Signed out**: what the account brings, « Identifiant Apple », « Mot de passe » (hidden),
  that the password is never stored, the last error in salmon, « Se connecter ». The password
  leaves the form when it is sent, and is zeroed.
- **A code awaited**: where it was sent (the trusted devices, or the number of the text
  message), one field that keeps six digits and sends itself at the sixth, « SMS au … » per
  number Apple gave, « Annuler » (which drops the sign-in), « Valider ».
- **Signed in**: the name and the Apple ID, « Connecté », that Evidence shows iCloud Drive and
  Photos iCloud; offline, that iCloud comes back with the network; a locked keyring, that the
  connection lasts until the end of the session. « Se déconnecter » asks first what it deletes.
- **Blocked**: ADP, the web access off or new terms said with the steps on the iPhone, and
  « Réessayer »; Apple refusing, with the 15 minutes.
- **ADP** (lot IC-10): what it blocks, « Demander l'approbation sur l'iPhone » (on a line of
  its own in a narrow window), and the other way out, ADP turned off on the iPhone then
  « Réessayer », with the web access kept on either way. While the approval is awaited:
  « Approuve la demande sur ton iPhone… » with what to touch there and the five minutes. Not
  approved in time, « La demande n'a pas été approuvée »; an approval Apple ended, that it
  expired. Both offer the request again.
- **The session ended**: the password alone, no code.

The search finds the card with « icloud », « compte », « apple »… (`Setting::AppleAccount`).
`scenarios::captures_of_the_apple_account` draws the four states, then ADP's: blocked, the
approval awaited, not given and expired (`apple-account-adp-*`).

## Calendars (CalDAV)

Lot IC-11. iCloud's calendars are the one official path Apple keeps open to other programs:
CalDAV at `caldav.icloud.com`, signed in with the Apple ID and an **app-specific password**
made at account.apple.com (« Connexion et sécurité › Mots de passe pour app »). Not the
account's password, not the web session: the calendars work with ADP on, with the web access off,
and while the web session waits for its password. They are not end to end encrypted, even with
ADP. **Read-only** for now: nothing is created, changed or deleted on Apple's side.

**What the user does.** Signed in, the « Compte Apple » card has a row « Calendriers et
contacts »: one sentence says why Apple wants an app-specific password, « Créer un mot de passe
pour app » opens Apple's page in the browser (`xdg-open`), a hidden field takes the password
as Apple shows it (`xxxx-xxxx-xxxx-xxxx`; spaces, capitals and missing dashes forgiven), and
« Connecter » checks it with Apple before it is kept. Connected, the row says « Connecté,
3 calendriers », the calendars each after a dot of their colour, that the events appear under
the bar's calendar, and « Déconnecter ». A wrong password, one revoked since, Apple refusing
and the network are said in French. The search finds the row with « calendrier », « agenda »,
« contacts », « caldav »… (`Setting::AppleCalendars`).

**The bar.** Under the month, « Agenda » shows « Aujourd'hui », « Demain », then the next days
of the week that have events: each event after a bar of its calendar's colour, its title, its
hours (« 19:30 – 22:00 ») or « Journée »; what ended today is gone, a day's event that goes on
stays first. Eight lines at most, the last days left out. Without calendars: « Aucun calendrier
connecté. » and « Calendriers », which opens Control Room on « Appareils Apple ». The bar reads
the service when it starts, when the panel opens and every five minutes, and keeps the lines of
the last read for the panel it opens (the panel's height does not jump).

**The client** (`icloud::dav`, `caldav`). The discovery is the standard one:
`PROPFIND` of `current-user-principal` at `caldav.icloud.com/`, of `calendar-home-set` at the
principal (Apple answers a home on a host of its own, `p42-caldav.icloud.com`), then the home's
collections at depth 1 with their names, Apple's `calendar-color` and `calendar-order`, the
components they hold and `getctag`. The inbox, the outbox, the notifications and the lists of
reminders (`VTODO` only) are left out. Each calendar's events are a `REPORT calendar-query`
with a `time-range`. Every address is checked as the web services' (`https` on Apple's hosts);
3 redirects at most, each checked; 401 and 403 are the password refused, 429 and 503 Apple
refusing. Answers are read within 4 MiB (16 MiB for a report) and parsed by roxmltree, which
refuses a DTD. The password goes out only in the `Authorization` header, from a buffer wiped
when dropped; `Debug` prints `[redacted]`.

**iCalendar** (`icloud::ical`, `rrule`). Lines unfolded, values unescaped, every number checked;
what cannot be read is left out. `DTSTART`, `DTEND` or `DURATION`, dates for a day's events,
`RRULE` (daily, weekly, monthly, yearly; `INTERVAL`, `COUNT`, `UNTIL`, `BYDAY` with its ordinal,
`BYMONTHDAY` negative from the end, `BYMONTH`, `BYSETPOS`, `WKST`), `RDATE`, `EXDATE`, the
occurrences moved or cancelled by a `RECURRENCE-ID`, `STATUS:CANCELLED`. A rule with `BYHOUR`,
`BYMINUTE`, `BYWEEKNO` or `BYYEARDAY` gives its first occurrence only. The occurrences are made on
the wall clock of the event's zone, then turned into instants: an hour stays an hour across a
change to summer time. A `TZID` is read in the computer's zones (`/usr/share/zoneinfo`), else in
the object's own `VTIMEZONE` (Outlook's « Romance Standard Time »), else taken as floating; a
floating time is in the user's zone (`/etc/localtime`, read when the service starts).

**The service** (`desktop/icloud-agent/src/dav.rs`, `dav_bus.rs`). A worker on a thread of its
own follows the account (signed in, signed out, another account). It reads the calendars and
their events from a month before today to three months after when « Connecter » is pressed, at
the start, every 15 minutes, every 5 minutes while offline, when NetworkManager says the
computer is online again and after a sleep. A calendar whose `getctag` did not change keeps the
events read before. After Apple refuses, nothing is asked for 15 minutes. The events are kept in
`~/.cache/sherlockos/icloud/calendars.json` (0600, written whole then renamed) with the account
they belong to, so that the bar shows them offline and at the start.

`org.sherlockos.ICloud1.Dav`, at `/org/sherlockos/ICloud1` beside the account's interface:

| Member | What it does |
| --- | --- |
| `Connect(s password)` | Checks the app-specific password with Apple; kept only when Apple opened the calendars |
| `Disconnect()` | Forgets the password and the events |
| `Refresh()` | Reads again now |
| `Calendars() → a(sss)` | Identifier, name, colour `#RRGGBB` |
| `Events(x from, x to) → a(ssssxxb)` | Calendar, uid, title, place, start, end, day's event: the occurrences that meet `[from, to)`, by start; a day's event at 00:00 UTC of its first day and of the day after its last, met by the user's own days |
| `State` (s) | `off`, `connecting`, `ready`, `offline` |
| `Error` (s) | `wrong-password`, `revoked`, `refused`, `offline`, `unexpected`, or empty |
| `Updated` (t) | When the events were read from Apple |
| `Changed()` | The calendars or the events changed |

**The password.** In the keyring only: one item of schema `org.sherlockos.ICloud`, attribute
`service=icloud-dav`, labelled « Compte Apple (calendriers et contacts iCloud) », holding the
Apple ID and the password. An item of another account is deleted rather than used. It is
forgotten by « Déconnecter », by « Se déconnecter » (with the events' cache), and when Apple
refuses it (revoked at account.apple.com: the row then asks a new one). A locked keyring keeps
nothing: the calendars last until the service stops.

## Contacts (CardDAV)

Lot IC-12. The same app-specific password opens the contacts: CardDAV at
`contacts.icloud.com`, read with the calendars, kept with them, forgotten with them. **Read-only**
as well.

**What the user sees.** The row « Calendriers et contacts » says « Connecté, 3 calendriers ·
214 contacts ». The launcher's search finds a contact by its name, its organisation, an address
or a number (« 06 12 » finds `+33 6 12…`), in a section « Contacts » after the open windows:
Enter writes to the first address, Ctrl + K offers to write, call (`mailto:` and `tel:` by
`xdg-open`) or copy each address and number (`docs/launcher.md`).

**The client** (`icloud::carddav`, `vcard`). `PROPFIND` of `current-user-principal` at
`contacts.icloud.com/`, of `addressbook-home-set` at the principal (a home on a host of Apple's,
`p42-contacts.icloud.com`), of the home's address books at depth 1 with their `getctag`; then,
for each book, the cards' addresses (`PROPFIND` depth 1) and the cards by
`addressbook-multiget`, 100 at a time, 20,000 at most. vCard 3.0 and 4.0: lines unfolded,
Apple's groups of lines (`item1.EMAIL`), `FN`, else `N`'s given and family names, else the
organisation; `ORG`, `EMAIL` (one `@`, no space, 254 characters), `TEL` (3 to 20 digits and the
signs of a number), 8 of each, 128 characters each, control and bidirectional characters
dropped. Apple's groups (`X-ADDRESSBOOKSERVER-KIND:group`) and a card without an address or a
number are not contacts.

**The service.** The contacts are read with the calendars, by the same worker, at the same
moments; an address book whose `getctag` did not change keeps the contacts read before. A
failure of the contacts alone (no address book, an unexpected answer) keeps those read before
and the calendars; the password refused, Apple refusing or the network gone stop both. The
contacts are kept in the same cache file (`calendars.json`, 0600), by name. On the bus:

| Member | What it does |
| --- | --- |
| `Contacts() → a(sssasas)` | Uid, name, organisation, addresses, numbers, by name |
| `ContactCount` (u) | How many contacts, for Control Room |

`Changed()` also says the contacts changed.

## Tests

No test contacts Apple. The fake server (`icloud::fake`, feature `fake`) listens on
`127.0.0.1` in plain HTTP, which only `Endpoints::local` accepts, and answers the calls the
client makes with the shapes rclone, pyicloud and icloudpd document. It keeps the password's
SRP value, never the password, checks the proofs, echoes the step's `scnt` and session, and
answers 503 without `X-Apple-Frame-Id`. It plays every case a test sets: a good and a wrong
password, an unknown account, the two SRP protocols, an account with and without a second
factor, trusted devices or a text message only, a good, a wrong and an expired code, a good one
answered with a 409, too many tries, a locked account, a security key only, new terms, ADP, the
web access off, Apple refusing, a web session and tokens that expire. It records every request.
ADP's approval (`FakeConsent`): the request sent or not to a device, the user approving after a
few polls, refusing or not answering, the cookies uploaded after a few `requestPCS`, a failure
it does not explain, and the approval ended (`expire`); with ADP on, the fake drive and library
answer only with the cookies given. `tests/approval.rs` covers each, and `icloud-agent`'s
`tests/approval.rs` the service: asked, awaited, approved, given up after 5 minutes, expired at
the renewal and asked again, a Drive call that meets the end.

The fake drive (`fake_drive.rs`) holds a tree in memory (« Documents/Notes.txt », and
« Café.txt » named in NFD), answers the listing, the download's address and bytes, the three
steps of an upload (with the form's bytes checked), and the folder, rename, move and trash
calls with etags; it can flood a listing, send a download longer than announced and answer as
without ADP's approval. `tests/drive.rs` covers each.

The fake library (`fake_photos.rs`) holds five photos, newest first: « IMG_0044.PNG », a
screenshot; « IMG_0043.MOV », a video; « IMG_0042.HEIC », a favourite Live Photo with its video;
« Café/Plage.JPG », named in NFD with a `/`, edited; and a photo without a name. Their masters
are `MASTER-0042` to `MASTER-0046` and their assets `ASSET-0042` to `ASSET-0046`, after the
photos' numbers (« Café/Plage.JPG » is 0045, the unnamed one 0046). The album « Été 2026 »
(`ALBUM-1`, NFD) in the folder « Voyages » holds the Live Photo and « Café/Plage.JPG »;
« Famille » (`ALBUM-2`) holds the video; « Ancien » is deleted. It answers the indexing state,
the albums by pages, the lists by rank, the counts, the lookups and the resources' bytes at
addresses that end with Apple's `${f}`; it can say the library is still indexing, refuse as with
ADP, expire the addresses given and delete a photo. `tests/photos.rs` covers each.

The fake CalDAV and CardDAV (`fake_dav.rs`) hold the calendars « Maison » and « Travail », a
list of reminders, and an address book of « Léa Martin » (an organisation, an address in an
`item1.` group, a mobile number), Marc Dubois (a number only), Grace Hopper (an address only)
and Apple's group « Famille »; `tests/calendars.rs` and `tests/contacts.rs` cover them, and
`icloud-agent`'s `tests/calendars.rs` the worker: the contacts read with the calendars, again
only when their tag changes, forgotten by « Déconnecter ».

`desktop/icloud-agent/tests/agent.rs` runs the service's states against the fake server with
the keyring in memory (a code, a text message, a wrong password, Apple refusing and the pause,
ADP then « Réessayer », the session ended by Apple, offline, a locked keyring, « Se
déconnecter »); `tests/bus.rs` signs in and out through `org.sherlockos.ICloud1` on a private
`dbus-daemon`, never the user's bus nor keyring.

`desktop/icloud-agent/tests/drive.rs` runs the file system's calls against the fake drive
without mounting: the tree from Apple then from the cache offline, a download once then the
cache, a newer content downloaded again, a write sent once settled as the same document, a new
file, an editor's save, folders made, items renamed, moved and trashed, everything refused
offline with `ENETUNREACH`, what is written offline sent after a restart, « Toujours
conserver » and « Libérer de l'espace », the room, an upload Apple refuses, a file deleted on
iCloud. `tests/fuse.rs` mounts the drive in a folder of the test and goes through the kernel:
the listing, the modes, the size without blocks, the state attribute, a file read, written and
sent, a folder made, a move, offline; it needs `/dev/fuse` and `fusermount3`, which SherlockOS
and the CI have, and says so without them.

`desktop/icloud-agent/tests/photos.rs` runs Photos iCloud's file system against the fake
library without mounting: the tree by month, the smart albums and the albums, a download once then
the cache, the renderings without the original, the thumbnails of a folder opened, offline from
the cache after a restart, an address expired and photos deleted, a new photo named apart, a
library still indexing, « Télécharger maintenant » on an album, « Libérer de l'espace » and the
room. `tests/fuse.rs` mounts it read only and goes through the kernel: the listing, the modes,
the attributes, a rendering and an original read, `EROFS` on every write, offline.

The fake CalDAV (`fake_dav.rs`) answers as iCloud does: the principal under `/caldav/`, the
home on another « host » (`/caldav-p42/1234567890/calendars/`), unprefixed `DAV:` elements,
colours with their opacity, `calendar-data` escaped. It holds « Maison » (a dinner on
18 December 2026 in Paris, days of leave from the 24th to the 26th), « Travail » (a stand-up on
Mondays and Thursdays at 09:30 in Paris, a review on the 19th in UTC), and a list of reminders;
the inbox, the outbox and the notifications beside them. Only `ada@example.org` with
`abcd-efgh-ijkl-mnop` opens it; it can answer 503. `desktop/icloud/tests/calendars.rs` runs the
discovery, the window, a wrong password, Apple refusing and the network gone;
`ical.rs` and `rrule.rs` test the rules (summer time, the last working day, the 29 February,
`BYSETPOS`), the zones (an object's own `VTIMEZONE`) and broken objects.
`desktop/icloud-agent/tests/calendars.rs` runs the worker: connecting, the cache (0600, without
the password), offline, a calendar changed, a password revoked, « Se déconnecter », another
account; `tests/bus.rs` the interface on a private bus; `tests/log.rs` looks for the password and
the events in the log. The captures: `control-room-apple-calendars-*` and the bar's
`calendar-icloud*`.

`desktop/icloud/tests/sign_in.rs` runs each case end to end, and checks what must never
travel: the password in any request, Apple's sign-in cookies sent to iCloud, iCloud's sent to
the sign-in.

What only a real account can confirm is in `docs/icloud-test-plan.md` (lot IC-13), the owner's
steps.

`desktop/evidence/src/scenarios.rs` (`icloud_drive_shows_its_states_its_menu_its_banner_and_its_card`)
plays a folder named as the mount, its states given by the test: the section, the path bar, the
marks, the menu as the states allow, the question before deleting, the banner offline and the card
without an account; captures `evidence-icloud-{drive,menu,offline,card}-{dark,light}`.
`icloud_photos_shows_its_grid_its_menu_its_banners_and_its_card` plays Photos iCloud with
renderings drawn by the test: the grid by default, the thumbnails of photos in iCloud only, the
gallery's large picture of a HEIC, the menu without what writes, a deletion refused, the banner
of the first walk and the card; captures
`evidence-icloud-photos-{grid,menu,gallery,loading,card}-{dark,light}`.
