# Control Room › Phone (lot PL-08, ADR 0078): the guided set-up of Phone Link, the state and
# switch of each part, the iPhone's applications, "Clear all", iOS' limits.

phone-settings-page = Phone
phone-settings-page-about = The notifications, messages, calls and contacts of your iPhone or your Android phone.
phone-settings-words = phone iphone android samsung galaxy pixel kde connect mobile cell phone link smartphone notifications messages sms imessage calls contacts bluetooth clear erase pair ring clipboard ip address screen scrcpy mirroring samsung flow dex one ui

# The guided set-up.
phone-settings-setup = Set-up
phone-settings-step-choose = Choose your iPhone
phone-settings-step-choose-help = Among the phones paired with this computer.
phone-settings-no-phone = No phone paired. Pair your iPhone in Bluetooth first.
phone-settings-open-bluetooth = Open Bluetooth
phone-settings-step-iphone = Allow this computer on the iPhone
phone-settings-step-iphone-help = On the iPhone, open Settings › Bluetooth and tap the info button next to "{ $computer }". Turn on "Show Notifications" and "Sync Contacts".
phone-settings-step-iphone-ask = At the first connection, the iPhone also asks to allow notifications. Tap "Allow".
phone-settings-step-link = Connection
phone-settings-step-link-help = Each part turns on as soon as the iPhone is connected.
phone-settings-step-done = Done
phone-settings-step-todo = To do
phone-settings-step-waiting = Waiting

# The phone and its parts.
phone-settings-phone = iPhone
phone-settings-phone-help = The phone whose notifications, messages, calls and contacts the computer shows.
phone-settings-connected = Connected over Bluetooth.
phone-settings-not-connected = Not connected. Bring the iPhone near the computer and unlock it.
phone-settings-open-app = Open Phone
phone-settings-parts = Parts
phone-settings-notifications = Notifications
phone-settings-messages = Messages
phone-settings-calls = Calls
phone-settings-contacts = Contacts
phone-settings-notifications-search = iPhone notifications
phone-settings-messages-search = iPhone messages
phone-settings-calls-search = iPhone calls
phone-settings-contacts-search = iPhone contacts
phone-settings-state-off = Off.
phone-settings-state-switched-on = On.
phone-settings-state-waiting = Waiting for the iPhone.
phone-settings-state-pairing = Confirm the code shown on the iPhone and on the computer.
phone-settings-state-on = Active.
phone-settings-state-contacts-on = { $count ->
    [one] Active. { $count } contact read from the iPhone.
   *[other] Active. { $count } contacts read from the iPhone.
}
phone-settings-state-unavailable = Unavailable. This computer has no Bluetooth adapter turned on.
phone-settings-state-calls-unavailable = Unavailable. PipeWire does not handle Bluetooth calls on this computer.
phone-settings-state-contacts-refused = Refused by the iPhone. Turn on "Sync Contacts" in its Bluetooth settings.
phone-settings-state-refused = Refused by the iPhone.
phone-settings-state-classic = Not received yet: the iPhone is paired over classic Bluetooth only, and it sends its notifications over Bluetooth Low Energy only. On the iPhone, in Settings › Bluetooth, tap ⓘ next to this computer, then "Forget This Device". Then tap this computer under "Other Devices", confirm the code on both sides and turn on "Share System Notifications".
phone-settings-state-allow = Linked to the iPhone, which does not send its notifications yet. On the iPhone, in Settings › Bluetooth, tap ⓘ next to this computer and turn on "Share System Notifications".
phone-settings-service-stopped = The Phone service does not answer. Log out, then log in again.

# The iPhone's applications.
phone-settings-apps = iPhone apps
phone-settings-apps-help = Those the iPhone sent a notification from. A muted app no longer shows its notifications on the computer.
phone-settings-apps-none = No app yet. Each one appears here with its first notification.
phone-settings-mute = Mute
phone-settings-app-shown = Notifications shown.
phone-settings-app-muted = Notifications hidden.

# "Clear all".
phone-settings-data = iPhone data
phone-settings-clear = Clear all
phone-settings-clear-help = Forgets the messages, contacts and notifications the computer keeps in memory. Nothing is erased on the iPhone.
phone-settings-clear-question = Clear the iPhone's messages, contacts and notifications kept in memory? Cleared messages do not come back. Contacts come back at the next connection.
phone-settings-clear-confirm = Clear
phone-settings-cancel = Cancel
phone-settings-cleared = The iPhone's messages, contacts and notifications are cleared from the computer.

# iOS' limits.
phone-settings-limits = iOS limits
phone-settings-limit-messages = Only the messages received while the iPhone is connected arrive here, without the history.
phone-settings-limit-groups = Group conversations, photos, videos and voice messages stay on the iPhone.
phone-settings-limit-notifications = Notifications arrive without pictures.
phone-settings-limit-calls = FaceTime video calls stay on the iPhone.
phone-settings-limit-contacts = Contacts name the messages and calls, without photos. Nothing is written to the iPhone.

# Android phones (lot AN-05, ADR 0079): the same page, the branch for a phone with KDE Connect.
phone-settings-branch-iphone = iPhone
phone-settings-branch-android = Android
phone-settings-android = Android phone
phone-settings-android-help = The Android phone whose notifications, texts, calls and clipboard the computer shows, through KDE Connect over Wi-Fi.
phone-settings-android-step-install = Install KDE Connect on the phone
phone-settings-android-step-install-help = KDE Connect is free and open source. Scan one of the two codes with the phone's camera, or look for "KDE Connect" in its app store.
phone-settings-android-fdroid = F-Droid
phone-settings-android-play = Google Play
phone-settings-android-step-open = Open KDE Connect on the same Wi-Fi
phone-settings-android-step-open-help = The phone and the computer must be on the same network. The phone shows up below: press "Pair". You can also tap "{ $computer }" in KDE Connect.
phone-settings-android-nearby-none = No phone found yet.
phone-settings-android-pair = Pair
phone-settings-android-requested = Request sent. Check the code, then accept on the phone.
phone-settings-android-asked = This phone asks to pair.
phone-settings-android-code = Code: { $code }
phone-settings-android-accept = Accept
phone-settings-android-refuse = Refuse
phone-settings-android-add-address = Add by IP address
phone-settings-android-address-help = If the phone does not show up, the network may block discovery. Its IP address is in its Wi-Fi settings, under the network's name.
phone-settings-android-address = The phone's IP address
phone-settings-android-address-add = Add
phone-settings-android-address-sent = Request sent. The phone shows up in the list if KDE Connect is open on it.
phone-settings-android-address-wrong = This is not an IP address. For example: 192.168.1.42.
phone-settings-android-step-code = Check the code
phone-settings-android-step-code-help = Both screens show the same eight characters. If they match, accept here and on the phone.
phone-settings-android-open-network = This Wi-Fi is open, without a password: the computer does not show itself to phones on it. Phones already paired still connect.
phone-settings-android-port-busy = Another program already runs KDE Connect on this computer (KDE Connect or GSConnect). Quit it, then log out and back in.
phone-settings-android-keyring-locked = The keyring is locked: the computer's key cannot be read. Unlock it in Security.
phone-settings-android-keyring-missing = No keyring answers: the computer's key cannot be kept.
phone-settings-android-stopped = The Android service does not answer. Log out, then log back in.
phone-settings-android-linked = Connected over Wi-Fi.
phone-settings-android-unlinked = Not connected. Open KDE Connect on the phone, on the same Wi-Fi as the computer.
phone-settings-android-signal = { $bars ->
    [one] { $network } · { $bars } bar of 4
   *[other] { $network } · { $bars } bars of 4
}
phone-settings-android-signal-mobile = Mobile network
phone-settings-android-ring = Ring
phone-settings-android-ring-search = Ring the phone
phone-settings-android-ring-help = The phone rings at full volume, even when silenced, until it is touched.
phone-settings-android-rung = The phone is ringing.
phone-settings-android-forget = Forget this phone
phone-settings-android-forget-search = Forget the Android phone
phone-settings-android-forget-help = It will have to be paired again to show up here.
phone-settings-android-forget-question = Forget "{ $phone }"? Its notifications leave the computer and it will have to be paired again.
phone-settings-android-forget-confirm = Forget
phone-settings-android-failed = The Android service could not do it. Try again.
phone-settings-clipboard = Clipboard
phone-settings-clipboard-search = The phone's clipboard
phone-settings-android-waiting = Waiting for the phone.
phone-settings-android-notifications-on = On. Every notification of the phone shows here.
phone-settings-android-messages-on = On. The texts are in Phone.
phone-settings-android-calls-on = On. The phone's calls ring on the computer.
phone-settings-android-clipboard-on = On. Text copied on one side pastes on the other.
phone-settings-android-apps = The phone's apps
phone-settings-android-apps-help = Those the phone sent a notification from since your session started. A muted app no longer shows its notifications on the computer.

# Samsung's extras (lot AN-16, ADR 0079): the phone's screen with scrcpy, One UI's advice, what
# is not possible.
phone-settings-android-screen = The phone's screen
phone-settings-android-screen-help = The phone shows in a window and is driven with the mouse and the keyboard, with scrcpy. Once and for all: turn on USB debugging in its developer options, plug it in over USB and tap "Allow" on the phone.
phone-settings-android-screen-show = Show the screen
phone-settings-android-screen-wireless = Wireless
phone-settings-android-screen-wireless-help = "Wireless": with the phone plugged in, the screen opens over Wi-Fi; the cable can then be unplugged.
phone-settings-android-screen-developer = For the developer options: Settings › About phone, tap "Build number" seven times. On a Galaxy: About phone › Software information › "Build number".
phone-settings-android-screen-missing = scrcpy is not installed on this computer. Install the updates, then try again.
phone-settings-android-screen-shown = The screen is opening. If nothing comes, unlock the phone and check the cable.
phone-settings-android-samsung = On a Galaxy, One UI puts KDE Connect to sleep and the link drops. Settings › Battery › Background usage limits › Never sleeping apps: add KDE Connect.
phone-settings-android-limits = What stays closed
phone-settings-android-limit-flow = Samsung Flow and Link to Windows are for Windows only: Samsung and Microsoft publish nothing of them.
phone-settings-android-limit-apps = One app of the phone does not open alone in a window: scrcpy shows the whole screen.
phone-settings-android-limit-dex = DeX for PC no longer exists: Samsung discontinued it.
phone-settings-android-limit-notes = Samsung Notes and Samsung Cloud open only on Samsung devices.
phone-settings-android-limit-google = Google's cross-device services need a Google account and stay between Google's own devices.
