# iCloud: the threat model

What SherlockOS's iCloud client (ADR 0077, `docs/icloud.md`) protects, from whom, and how. Each
row of « Defences » names the lot that brings it; a lot that changes the client checks its rows
again.

## What is protected

| Asset | Why it matters |
| --- | --- |
| The Apple ID's password | With a code, it opens the whole account: mail, photos, devices, Find My |
| The app-specific password of calendars and contacts | Opens the calendars and the contacts (CalDAV, CardDAV), and mail, until revoked at account.apple.com; not Drive nor Photos, not the account's settings, and it cannot make another password |
| The session: the session token, the trust token, the `icloud.com` cookies | Without the password, they read and change iCloud Drive and Photos until Apple ends them; the trust token spares the second factor |
| A second-factor code | One sign-in, for a few minutes |
| The files and photos | The user's private data, in the cache and on the way |
| The account's identity: Apple ID, name, phone numbers (partly hidden by Apple) | Personal data |
| The rest of the computer | A bug in a parser of Apple's answers must not become code run in the session |

## Who and what we defend against

1. **Another program of the same user.** It can read the user's files and talk on the session
   bus. We cannot stop a program that runs as the user from reading what the user can, but we do
   not make it easy: nothing secret in a file, a log, an environment variable or a command line.
2. **Another user of the computer.** File modes: the cache is 0700, the mount is the user's
   alone (FUSE without `allow_other`).
3. **The network** between the computer and Apple: someone on the Wi-Fi, a captive portal, a
   proxy.
4. **Apple's servers, or someone posing as them**, sending answers we do not expect: names
   with `/` or `..`, huge listings, sizes that lie, addresses that point elsewhere.
5. **Leaks by accident**: logs, crash reports, the CI, a bug report pasted by the owner.
6. **Locking the user out**: Apple locks an account that signs in too often.
7. **The device being lost or the account being given up**: « Se déconnecter » must leave
   nothing behind.

Out of scope: a compromised kernel or root, a compromised Apple, a user who gives his password
away. A malicious program of the same user can wait for the keyring to be unlocked and ask it
(the Secret Service has no per-program rule on GNOME Keyring); this is the same for every secret
of the desktop (`docs/sherlock-capabilities.md`).

## Defences

### Secrets

| Defence | Lot |
| --- | --- |
| The password crosses the session bus once (`SignIn`), lives in a buffer zeroed when dropped (`Zeroizing`), is dropped once Apple answered, and is never kept | IC-02, IC-04 |
| The session lives in the Secret Service keyring only, one item of schema `org.sherlockos.ICloud`; without an unlocked keyring it lives in the service's memory and dies with it (a locked keyring is never asked to open) | IC-04 |
| The service's log is checked by a test (`desktop/icloud-agent/tests/log.rs`) for the password, the code, the Apple ID and every token the fake server gave | IC-04 |
| The trust token, session token and cookies never appear in a log, a `Debug` output, an error message or a D-Bus property: their types print `[redacted]` | IC-02 |
| The code is sent once, never logged, and the field is emptied after | IC-02, IC-05 |
| Logs name the step and Apple's error code, never a header value, a cookie, a body or the Apple ID (the account is « the account ») | IC-02 |
| `SignIn`, `SendCode` and `SignOut` are refused from another user (the session bus is the user's) and from a caller once a sign-in is under way | IC-04 |
| « Se déconnecter » deletes the keyring item, unmounts iCloud Drive and Photos iCloud, deletes the cache (files, listings, the library's walk, Apple's renderings), forgets everything in memory, then tells Apple when the network is there | IC-04, IC-06, IC-09 |
| A photo's download addresses, which open the photo to whoever has them until they expire, live in the service's memory only: the cache's lists keep names, sizes and dates, never an address | IC-09 |
| The app-specific password crosses the session bus once (`Connect`), is checked with Apple before it is kept, lives in the keyring only (an item of its own, `service=icloud-dav`, with the account it belongs to), goes out only in the `Authorization` header over HTTPS to Apple's hosts, and is never a property, a log line or a `Debug` output (`tests/log.rs`, `dav::tests`) | IC-11 |
| The app-specific password is forgotten by « Déconnecter », by « Se déconnecter », when another account signs in, and when Apple refuses it (revoked); the calendars' cache goes with it | IC-11 |

### The network

| Defence | Lot |
| --- | --- |
| HTTPS only, TLS through rustls, certificates checked against the system's roots; no switch to turn the check off in a shipped program | IC-02 |
| The fixed hosts are `idmsa.apple.com`, `setup.icloud.com` and `www.icloud.com`; a service's address from `webservices`, or a download address, is used only in `https` on a host ending in `.icloud.com`, `.icloud-content.com`, `.apple.com` or their `.cn` twins | IC-02, IC-03, IC-08 |
| The session's cookies are sent only to `icloud.com`'s hosts, never to a download host | IC-02 |
| Redirects are not followed blindly: at most 3, each checked against the list above | IC-02 |
| Every call has a time limit (30 s; 10 min for a transfer, which must keep moving) | IC-02, IC-03 |
| The fake server of the tests listens on `127.0.0.1` in plain HTTP; the client accepts it only through a constructor built for the tests (`Endpoints::local`), absent from the shipped program's paths | IC-02 |

### What Apple sends

| Defence | Lot |
| --- | --- |
| CalDAV's answers parsed by roxmltree, which refuses a DTD: no entity is expanded; iCalendar read with every value bounded (2 MiB an object, 2,000 events, 256 characters a title), a rule walked 200,000 periods and 5,000 occurrences at most | IC-11 |
| The calendars' cache is 0600 in the 0700 cache, holds the events and the account, never the password | IC-11 |
| vCards read with every value bounded (256 KiB a card, 8 addresses and numbers, 128 characters each, 20,000 contacts), control and bidirectional characters dropped; an address or a number that does not look like one is left out | IC-12 |
| A contact's `mailto:` and `tel:` links hold the address or the number alone (`?`, `#`, `&`, spaces dropped): a card cannot add a recipient, a subject or a body; they go to `xdg-open` as one argument, never through a shell | IC-12 |
| The contacts are kept in the same 0600 cache and forgotten with the events; the launcher reads them on the user's own bus, never from Apple, and logs neither names nor numbers | IC-12 |
| Every answer read with a bound before it is parsed: 1 MiB for the sign-in's, 4 MiB for a listing or a query (16 MiB for a calendar's report); a download is written with its announced size as a bound, and stops past it | IC-02, IC-03, IC-08 |
| JSON parsed into typed structures; unknown fields ignored, missing ones an error of the call, never a panic | IC-02 |
| Names cleaned before they become file names: NFD made NFC, no `/`, NUL, control or bidirectional character, not `.` nor `..`, at most 255 bytes; two names equal after cleaning get a suffix | IC-03, IC-06 |
| Files of the cache named by numbers of ours and listings by a hash of the folder's identifier, never by Apple's name; the cache's paths are built by us | IC-06 |
| Photos iCloud is mounted read only (`ro`, folders 0500, files 0400): nothing a program does there reaches Apple but a download; a rendering's hidden file is named by a hash of the photo's identifier, and Evidence follows a rendering's attribute only to a plain path inside the mount | IC-09 |
| The cache's copies are checked again when read back: plain identifiers, clean names, bounded sizes; a list past 128 MiB is not read and the library is walked again | IC-09 |
| Sizes and dates bounded (no negative size, no date past 9999); counts bounded (100,000 items in a folder) | IC-03, IC-06 |
| Text shown to the user (the account's name, a phone number, an album's name) cleaned as AirDrop's names are (`owly_session::clean`) | IC-04, IC-09 |
| Pictures from Apple (renderings) are decoded in a time-limited subprocess for HEIC, as Q-307 does, and by `image` with size limits for JPEG | IC-09 |

### Locking the user out, and Apple's rules

| Defence | Lot |
| --- | --- |
| A sign-in with the password happens only when the user asks; never retried by itself | IC-02, IC-04 |
| After Apple refuses (503, a bare 403, 429), nothing is tried for 15 minutes; after `-20209` (locked), nothing until the user signs in again | IC-02, IC-04 |
| A code is asked to the device once per sign-in; « Recevoir un SMS » at most once a minute | IC-04, IC-05 |
| The session is renewed with what is kept (`validate`, then `accountLogin`), at most every 6 hours and after a sleep | IC-04 |
| Listings read when a folder is opened, not crawled; the library of Photos walked once in the background, a page of 100 at a time, kept in the cache, its count checked every 5 minutes (new photos read from the newest page down, the whole walked again after a deletion or once a day); an album read when opened, again only when Apple counts another number or after 30 minutes | IC-06, IC-09 |

### Tests and the CI

| Defence | Lot |
| --- | --- |
| No test contacts Apple: every test speaks to the fake server on `127.0.0.1`, and the shipped client refuses `http` | IC-02 |
| The fake server's accounts, passwords and codes are made up (`ada@example.org`), never a real one | IC-02 |
| A test checks the service's log of a whole sign-in for the password, the code and the tokens | IC-04 |

## What remains

- A program of the same user can read the cache's files and call the keyring: as for every other
  secret of the desktop.
- Apple's servers are trusted to tell the truth about the user's own data; a malicious Apple is
  out of scope.
- The protocol is Apple's web site's, not a published interface: a change on Apple's side can
  stop the feature until the client follows (ADR 0077, « What it costs »).
