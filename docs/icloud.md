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

The methods return at once; the answer comes as the properties change, each announced by
`PropertiesChanged`: `State` (`signed-out`, `signing-in`, `needs-code`, `ready`, `offline`,
`needs-password`, `blocked`), `AppleId`, `Name`, `Error` (`icloud::Error::id`, empty for
none), `Phones` (`a(us)`, the numbers as Apple hides them), `CodeSent` (`device`, `sms:<id>`),
`Drive`, `Photos`, `PausedUntil` (seconds since the epoch: nothing is asked to Apple before),
`Kept` (the session is in the keyring).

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

**The log.** The state and the error's identifier, never the Apple ID, a password, a code or a
token: `tests/log.rs` signs in, renews, fails and signs out under a subscriber that records
everything, and looks for each.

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
- **The session ended**: the password alone, no code.

The search finds the card with « icloud », « compte », « apple »… (`Setting::AppleAccount`).
`scenarios::captures_of_the_apple_account` draws the four states.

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

`desktop/icloud/tests/sign_in.rs` runs each case end to end, and checks what must never
travel: the password in any request, Apple's sign-in cookies sent to iCloud, iCloud's sent to
the sign-in.

What only a real account can confirm is in `docs/icloud-test-plan.md` (lot IC-13), the owner's
steps.
