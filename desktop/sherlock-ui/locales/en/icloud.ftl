# iCloud (ADR 0077, docs/icloud.md): the session service, Control Room's « Compte Apple », Evidence's places.

icloud-app = iCloud
icloud-keyring-label = Apple Account (iCloud)
icloud-keyring-dav-label = Apple Account (iCloud calendars and contacts)
icloud-needs-password = Sign in to your Apple Account again
icloud-needs-password-body = iCloud Drive and iCloud Photos are paused. Your password is enough: no code needed.
icloud-open = Open

# Control Room › Apple Devices › « Apple Account » (lot IC-05).
icloud-account = Apple Account
icloud-account-about = Sign in to your Apple Account to find iCloud Drive and iCloud Photos in Evidence.
icloud-account-words = icloud apple account id sign in drive photos password code
icloud-apple-id = Apple ID
icloud-password = Password
icloud-sign-in = Sign In
icloud-signing-in = Signing in to Apple…
icloud-password-note = Your password is never stored: it is used once, then the session is kept in your session's keyring.
icloud-code = Verification code
icloud-code-device = Enter the six-digit code shown on your iPhone, iPad or Mac.
icloud-code-sms = Enter the six-digit code sent by text message to { $number }.
icloud-code-choose = Choose the number that will get the code by text message.
icloud-check-code = Verify
icloud-sms-to = Text { $number }
icloud-cancel = Cancel
icloud-signed-in = Signed in
icloud-in-evidence = iCloud Drive and iCloud Photos show in Evidence's sidebar.
icloud-offline = No Internet connection. iCloud comes back as soon as the network does.
icloud-session-ended = The session expired. Your password is enough to resume it: no code needed.
icloud-sign-out = Sign Out
icloud-sign-out-ask = Signing out deletes the session and the iCloud files kept on this computer. Your files stay in iCloud.
icloud-retry = Try Again
icloud-not-running = The iCloud service could not start.
icloud-starting = Starting the iCloud service…
icloud-not-kept = The keyring is locked: you will stay signed in until the end of this session only.
icloud-error-wrong-password = The Apple ID or the password is incorrect.
icloud-error-wrong-code = This code is not the right one. Check it or ask for another.
icloud-error-code-expired = This code expired. Ask for a new one.
icloud-error-too-many-attempts = Too many attempts. Wait a few minutes before trying again.
icloud-error-locked = This Apple Account is locked for security reasons. Unlock it at iforgot.apple.com, then sign in again.
icloud-error-security-key = This account asks for a security key, which SherlockOS cannot use yet.
icloud-error-refused = Apple refuses the sign-in for now. Try again in 15 minutes.
icloud-error-offline = No Internet connection.
icloud-error-terms = Apple asks you to accept new terms. Open icloud.com in a browser, accept them, then press « Try Again ».
icloud-error-web-access-off = Access to iCloud data on the web is off. Turn it on on your iPhone (Settings › your name › iCloud › Access iCloud Data on the Web), then press « Try Again ».
icloud-error-adp = Advanced Data Protection is on for this account: iCloud Drive and iCloud Photos open here only once the access is approved on one of your Apple devices.
icloud-error-adp-denied = The request was not approved. Ask again, then press « Allow » on your iPhone within five minutes.
icloud-error-adp-expired = The approval given on your iPhone expired: iCloud Drive and iCloud Photos wait for a new approval.
icloud-approve = Ask for Approval on the iPhone
icloud-approving = Approve the request on your iPhone…
icloud-approving-note = A request to access your iCloud data shows on your iPhone and your other Apple devices. Unlock one and press « Allow »: SherlockOS waits for your answer for five minutes.
icloud-adp-off = Another way: turn Advanced Data Protection off on your iPhone (Settings › your name › iCloud › Advanced Data Protection), then press « Try Again ». Access to iCloud data on the web must stay on either way.
icloud-error-not-signing-in = The sign-in was interrupted. Start it again.
icloud-error-unexpected = iCloud answered in an unexpected way. Try again later.

# Control Room › Apple Devices › « Apple Account » › « Calendars and Contacts » (lot IC-11).
icloud-calendars = Calendars and Contacts
icloud-calendars-words = calendar calendars agenda events appointments contacts caldav carddav app-specific password
icloud-calendars-about = Apple opens your calendars and contacts only with an app-specific password: create one in your Apple Account, then paste it here. Your Apple password is not used here.
icloud-calendars-create = Create an App-Specific Password
icloud-calendars-field = App-specific password (xxxx-xxxx-xxxx-xxxx)
icloud-calendars-connect = Connect
icloud-calendars-connecting = Connecting to your calendars…
icloud-calendars-count = { $count ->
    [0] Connected, no calendar
    [one] Connected, 1 calendar
   *[other] Connected, { $count } calendars
}
icloud-contacts-count = { $count ->
    [one] 1 contact
   *[other] { $count } contacts
}
icloud-calendars-ready = Your events appear under the bar's calendar and your contacts in the launcher, read-only. The app-specific password is kept in the keyring.
icloud-calendars-offline = No Internet connection: the bar shows the events kept on this computer.
icloud-calendars-disconnect = Disconnect
icloud-calendars-error-wrong-password = Apple does not accept this app-specific password. Check it or create a new one.
icloud-calendars-error-revoked = This app-specific password was revoked. Create a new one, then paste it here.

# iCloud Photos (lot IC-09): the folders of the mount, what Evidence says of the library.
icloud-photos-library = Library
icloud-photos-favorites = Favorites
icloud-photos-videos = Videos
icloud-photos-live = Live Photos
icloud-photos-screenshots = Screenshots
icloud-photos-panoramas = Panoramas
icloud-photos-slow-motion = Slo-mo
icloud-photos-time-lapse = Time-lapse
icloud-photos-bursts = Bursts
icloud-photos-albums = Albums
icloud-photos-undated = No Date
icloud-photos-month = { $month ->
    [1] January
    [2] February
    [3] March
    [4] April
    [5] May
    [6] June
    [7] July
    [8] August
    [9] September
    [10] October
    [11] November
   *[12] December
}
icloud-error-indexing = iCloud is still preparing your photo library. Your photos will appear here as soon as it is ready, with nothing to do.
