# iCloud: the manual test plan

What only a real Apple account can confirm (ADR 0077, `docs/icloud.md`), on SherlockOS after the
update that brings every IC lot, with an iPhone signed in to the same account. Every step says
what to do and what to see. Write down what differs, with the time it took, and keep the logs
(`journalctl --user -b | grep -i icloud`): they hold the states and the errors' identifiers, never
the Apple ID, a password, a code or a token.

No test of the CI replaces this: the CI runs every case against a fake iCloud on 127.0.0.1 and
never contacts Apple. Apple's answers change without notice; what the fake server plays is what
pyicloud, icloudpd and rclone saw, and this plan checks it still holds.

The service's state, at any moment:

```
busctl --user get-property org.sherlockos.ICloud1 /org/sherlockos/ICloud1 org.sherlockos.ICloud1 State
busctl --user get-property org.sherlockos.ICloud1 /org/sherlockos/ICloud1 org.sherlockos.ICloud1 Error
busctl --user call org.sherlockos.ICloud1 /org/sherlockos/ICloud1 org.freedesktop.DBus.Properties Get ss org.sherlockos.ICloud1 DrivePath
```

## 0. « Evidence ne montre rien »

When the account is signed in and Evidence shows no iCloud, in this order:

1. `pacman -Q sherlockos` (the package that holds `sherlockos-icloud`): the version
   built after IC-07 merged. Before IC-06 there is no mount; before IC-07 Evidence has no
   « iCloud » section.
2. `busctl --user status org.sherlockos.ICloud1`: the service runs. If not, log out and back in:
   `sherlockos-session` starts it with the desktop.
3. `State` is `ready`. `blocked` with `Error` `adp` or `web-access-off` is section 6;
   `needs-password` is section 1.6.
4. `DrivePath` is `/run/user/1000/sherlockos-icloud/iCloud Drive`, and `ls` on it lists the
   folders. Empty with `ready`: `journalctl --user -b | grep -i fuse` says why (`/dev/fuse`
   missing, `fusermount3` refused).
5. Evidence's sidebar shows « iCloud » › « iCloud Drive » after the favourites, always, even
   signed out (then the card « Se connecter au compte Apple »).

## Before

- SherlockOS up to date; the network up. An iPhone on the same Apple ID, unlocked, nearby.
- iCloud Drive and Photos on, on the iPhone; a few folders and files in iCloud Drive, among them
  a file of more than 500 Mo, a Pages or Numbers document and a file whose name has accents.
- On the iPhone: « Réglages › ton nom › iCloud › Accéder aux données iCloud sur le Web » on;
  « Protection avancée des données » off (section 6 turns it on).

## 1. The sign-in (IC-02, IC-04, IC-05)

1. Control Room › « Appareils Apple » › « Compte Apple »: the form. A wrong password: « L'identifiant
   Apple ou le mot de passe est incorrect. », nothing sent to the iPhone.
2. The right password: the iPhone shows « Identifiant Apple utilisé pour se connecter », then the
   six-digit code; the six boxes take it (a paste of the six digits too). `ready` in a few
   seconds; the card shows the name and the address.
3. Sign out, sign in again with « Recevoir un SMS »: the code arrives by text message to the
   number Apple hides as `•• •• •• •• 42`; a wrong code: « Ce code n'est pas le bon. … ».
4. `secret-tool search service icloud` shows one item « Compte Apple (iCloud) »; its value holds no
   password. `journalctl --user -b | grep -ci '<your apple id>'` gives 0.
5. Restart the session: `ready` without any code (the trust token).
6. Leave the computer asleep for a night, or more than 6 hours: on waking, `ready` again without
   anything asked. If Apple ended the session: one notification « Reconnecte-toi à ton compte
   Apple », the password alone is enough, no code.
7. « Se déconnecter »: the mount gone (`ls "$XDG_RUNTIME_DIR/sherlockos-icloud"` empty),
   `~/.cache/sherlockos/icloud` deleted, the keyring item gone. The next sign-in asks the code.

## 2. iCloud Drive, the file system (IC-03, IC-06)

1. `ls -la "$DrivePath"`: the folders of the iPhone's « Fichiers › iCloud Drive », the names as
   there, accents included; sizes right; dates the iPhone's.
2. `getfattr -n user.sherlockos.icloud.state` on a file never opened: `cloud`. Open it
   (`cat > /dev/null`): it downloads, the state becomes `local`. Time it for the 500 Mo file.
3. Edit a text file in the editor, save twice: one file on the iPhone, changed, no « (1) »
   duplicate. A Pages document opens read only as a package and is not corrupted.
4. `mkdir`, `mv` (rename, then into another folder), `rm`: each appears on the iPhone within a
   minute. The deleted file is in iCloud.com's « Suppressions récentes », not lost.
5. Unplug the network: the listing stays, a downloaded file opens, a file not downloaded fails at
   once with « réseau inaccessible », a file written is `waiting-upload`. Network back: it is sent
   (`uploading`, then `local`) without anything done.
6. A file changed on the iPhone: changed here within the next listing (a minute at most).

## 3. iCloud Drive in Evidence (IC-07)

1. « iCloud » › « iCloud Drive »: the listing, the path bar starting at « iCloud Drive ». A cloud
   beside the files not downloaded, nothing beside the downloaded ones.
2. Right-click a cloud file: « Télécharger maintenant »; the mark shows the download, then goes.
3. « Conserver le téléchargement » on a folder: ticked afterwards; its files download; a new file
   added on the iPhone downloads too. « Libérer de l'espace »: the cloud mark comes back, the
   space is freed (`du -sh ~/.cache/sherlockos/icloud`).
4. No thumbnail or preview downloads a cloud file by itself: browse a folder of photos not
   downloaded, `du` does not move.
5. Delete: Evidence asks first and says the items stay 30 days in « Suppressions récentes ».
6. Offline: the sidebar's icon is the network crossed out, the banner says how many files wait.
7. Signed out: the card « Se connecter au compte Apple » opens Control Room's page.

## 4. Photos (IC-08, IC-09)

1. « Photos iCloud » in Evidence: « Photothèque » by month, « Favoris », « Vidéos », the user's
   albums, the counts those of the iPhone's Photos.
2. The first walk of a large library (write down how many photos and how long). Months right
   around a change of time zone and for photos taken abroad.
3. Thumbnails come from Apple's renderings, quickly, without downloading the originals. Open a
   HEIC: the original downloads and shows. A Live Photo: its `.MOV` beside it, playable.
4. Leave Evidence open more than an hour, then open a photo not opened before: Apple's download
   addresses expire; it must still open (asked again), not fail.
5. Read only: no delete, rename or drop offered.

## 5. Calendars and contacts (IC-11, IC-12)

1. « Calendriers et contacts »: « Créer un mot de passe pour app » opens appleid.apple.com's
   page; the password pasted: « Connecté, N calendriers · M contacts ».
2. A wrong app-specific password: refused, said as such (401). Revoke it on appleid.apple.com:
   the row says it was revoked (403 or 401), the events go.
3. The bar's calendar: today's events, a weekly repeating one, an all-day one over several days,
   one in another time zone, at the right hours; a subscribed calendar (holidays) if the account
   has one.
4. Change an event on the iPhone: here after the next refresh; after sleep or the network coming
   back, without anything done.
5. The launcher: a contact's name finds it; Enter writes (`mailto:`), the phone action calls
   (`tel:`) with the right application. A contact with several numbers, a photo, an accent and a
   company only.

## 6. Advanced Data Protection and the web access (IC-04, IC-10)

1. On the iPhone, turn « Accéder aux données iCloud sur le Web » off, then « Réessayer »: `blocked`,
   `web-access-off`, the steps on the iPhone shown. Turn it back on, « Réessayer »: `ready`
   without the password.
2. Turn « Protection avancée des données » on (keep the web access on). « Réessayer »: the card
   « La Protection avancée des données est activée ». « Demander l'approbation sur l'iPhone »: the
   iPhone asks to approve; approve: iCloud Drive and Photos come back. Refuse, or wait: the card
   says so and offers again.
3. The next day, or after a sleep: if the approval expired, the card asks again; nothing is
   silently empty.
4. The calendars and contacts keep working with ADP on.
5. Turn ADP off again at the end.

## 7. Apple refusing

Not to cause on purpose. If Apple answers « trop de demandes » during the plan (`Error` `refused`,
`PausedUntil` set): nothing is asked for 15 minutes, the card says when it retries. Note when it
happened and what was being done.
