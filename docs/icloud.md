# iCloud

iCloud Drive and iCloud Photos in Evidence, signed in from Control Room's « Compte Apple ». The
decisions are ADR 0077; the threat model is `docs/icloud-threat-model.md`; the lots are IC-01 to
IC-13 (`ROADMAP.md`). iCloud, iCloud Drive, Apple and iPhone are trademarks of Apple Inc.;
SherlockOS is not affiliated with Apple, and names iCloud only to say what it works with.

## The pieces

| Piece | Where | What it does | Lot |
| --- | --- | --- | --- |
| `icloud` | `desktop/icloud` | The client of iCloud.com's web services: the sign-in (SRP, the second factor, the trust), Drive's and Photos' calls, the errors; no interface, no thread of its own | IC-02, IC-03, IC-08 |
| The fake iCloud server | `desktop/icloud/src/fake.rs` (feature `fake`) | Apple's side for the tests, on `127.0.0.1`: accounts, codes, ADP, refusals, a drive, a library | IC-02 onwards |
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

## Tests

No test contacts Apple. The fake server answers the calls the client makes with the shapes
rclone, pyicloud and icloudpd document, and plays every case: a good and a wrong password, the
two SRP protocols, an account with and without a second factor, a good, a wrong and an expired
code, SMS, a locked account, ADP, the web access off, Apple refusing.

What only a real account can confirm is in `docs/icloud-test-plan.md` (lot IC-13), the owner's
steps.
