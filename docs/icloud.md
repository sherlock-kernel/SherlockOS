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
| `SignOut()` | Forgets everything (below) |
| `Download(as paths)` | « Télécharger maintenant »: the files, or everything the folders hold, downloaded (lot IC-06) |
| `Keep(as paths, b on)` | « Toujours conserver sur cet appareil »: downloaded and never freed; a kept folder's new files too |
| `FreeUp(as paths)` | « Libérer de l'espace »: the contents removed from the cache, no longer kept; a file waiting to be sent stays |

The methods return at once; the answer comes as the properties change, each announced by
`PropertiesChanged`: `State` (`signed-out`, `signing-in`, `needs-code`, `ready`, `offline`,
`needs-password`, `blocked`), `AppleId`, `Name`, `Error` (`icloud::Error::id`, empty for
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
(`auto_unmount`). The mount is the user's alone (`default_permissions`, folders 0700, files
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
