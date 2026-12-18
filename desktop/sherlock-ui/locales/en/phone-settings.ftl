# Control Room › Phone (lot PL-08, ADR 0078): the guided set-up of Phone Link, the state and
# switch of each part, the iPhone's applications, "Clear all", iOS' limits.

phone-settings-page = Phone
phone-settings-page-about = Your iPhone's notifications, messages, calls and contacts, over Bluetooth.
phone-settings-words = phone iphone mobile cell phone link smartphone notifications messages sms imessage calls contacts bluetooth clear erase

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
