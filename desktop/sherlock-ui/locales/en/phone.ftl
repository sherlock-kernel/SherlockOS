# Phone Link (ADR 0078): the iPhone's notifications, messages, calls and contacts.

phone-messages = Messages
phone-reply = Reply
phone-unknown = Unknown
phone-app = Phone
phone-incoming-call = Incoming call
phone-answer = Answer
phone-decline = Decline
phone-hidden-number = Hidden number

# « Téléphone », the application (lot PL-07).
phone-app-name = Phone
phone-app-tagline = Your iPhone on the computer
phone-app-minimize = Minimize
phone-app-maximize = Maximize
phone-app-close = Close
phone-app-messages = Messages
phone-app-calls = Calls
phone-app-contacts = Contacts
phone-app-key-section-1 = Ctrl + 1
phone-app-key-section-2 = Ctrl + 2
phone-app-key-section-3 = Ctrl + 3
phone-app-settings = Phone settings
phone-app-open-settings = Open the phone settings
phone-app-iphone = iPhone
phone-app-reading = Reading the phone…
phone-app-connected = Connected
phone-app-not-connected = Not connected
phone-app-state-absent = Service stopped
phone-app-state-no-phone = No phone set up
phone-app-absent = The phone service is not answering
phone-app-absent-line = It starts with your session. Log out and back in; if it still does not answer, check the phone settings.
phone-app-no-phone = No phone set up
phone-app-no-phone-line = Pair your iPhone over Bluetooth, or your Android phone with the KDE Connect application, then choose it in Control Room, Phone page.
phone-app-away = { $phone } is not connected
phone-app-away-line = Keep it near the computer, unlocked, with Bluetooth on: it reconnects by itself.
phone-app-away-note = { $phone } is not connected: this session's conversations stay here, sending and calls wait for it.
phone-app-off-line = Turn them on in the phone settings.
phone-app-unavailable-line = This computer cannot receive them: no Bluetooth adapter, or a system service is missing.
phone-app-messages-off = Messages are off
phone-app-calls-off = Calls are off
phone-app-contacts-off = Contacts are off
phone-app-messages-unavailable = Messages unavailable
phone-app-calls-unavailable = Calls unavailable
phone-app-calls-unavailable-line = PipeWire's call service does not answer on this computer; messages and contacts work.
phone-app-contacts-unavailable = Contacts unavailable
phone-app-contacts-refused = The iPhone does not share its contacts
phone-app-contacts-refused-line = On the iPhone: Settings › Bluetooth › (i) next to this computer, turn on “Sync Contacts”.
phone-app-messages-waiting = Waiting for the iPhone's messages
phone-app-messages-waiting-line = On the iPhone: Settings › Bluetooth › (i) next to this computer, turn on “Show Notifications”.
phone-app-calls-waiting = Waiting for the calls link
phone-app-calls-waiting-line = The iPhone links its calls to the computer a few seconds after it connects over Bluetooth.
phone-app-contacts-waiting = Reading the iPhone's contacts
phone-app-contacts-waiting-line = If the iPhone asks, allow sharing its contacts with this computer.
phone-app-new-message = New message
phone-app-no-conversation = No messages yet. Those the iPhone receives while it is connected arrive here.
phone-app-limits-short = Only messages received while the iPhone is connected appear.
phone-app-limits = Only messages received while the iPhone is connected appear: no history, no group conversations, no photos, videos or voice messages, which stay on the iPhone.
phone-app-limits-thread = Messages from before the connection, photos and videos stay on the iPhone.
phone-app-limits-group = One recipient only: the iPhone does not open group conversations to the computer. It chooses iMessage or SMS itself.
phone-app-choose = Choose a conversation
phone-app-you = You: { $text }
phone-app-write = Write a message
phone-app-send = Send
phone-app-sending = Sending…
phone-app-sent = Sent
phone-app-failed = Failed
phone-app-retry = Retry
phone-app-send-invalid = This number cannot receive messages.
phone-app-send-silent = The message did not leave: the phone service did not answer.
phone-app-to = To
phone-app-to-placeholder = Name or number
phone-app-unchoose = Change recipient
phone-app-write-to = Write to { $number }
phone-app-name-number = { $name } · { $number }
phone-app-type-number = Type a number: the iPhone's contacts are not read.
phone-app-yesterday = Yesterday
phone-app-weekday = { $weekday ->
    [1] Mon
    [2] Tue
    [3] Wed
    [4] Thu
    [5] Fri
    [6] Sat
   *[7] Sun
}
phone-app-date = { $month } { $date }
phone-app-stamp = { $day }, { $time }
phone-app-call = Call
phone-app-number-placeholder = Number
phone-app-erase = Erase
phone-app-no-history = No call history: iOS does not share it with the computer.
phone-app-dial-invalid = This number cannot be called.
phone-app-dial-silent = The call did not start: the phone service did not answer.
phone-app-incoming = Incoming call
phone-app-dialing = Calling…
phone-app-alerting = Ringing…
phone-app-active = On a call
phone-app-held = On hold
phone-app-ended = Call ended
phone-app-answer = Answer
phone-app-decline = Decline
phone-app-hang-up = Hang up
phone-app-mute = Mute
phone-app-keypad = Keypad
phone-app-audio-here = Audio on the computer
phone-app-tones = The keys are sent to the call.
phone-app-show-call = Show the call
phone-app-call-silent = The phone service did not answer.
phone-app-search = Search contacts
phone-app-contacts-count = { $count ->
    [one] { $count } contact from the iPhone
   *[other] { $count } contacts from the iPhone
}
phone-app-contacts-note = Read from the iPhone at each connection and kept in memory only: nothing is written on the computer.
phone-app-no-contact = No contact matches.
phone-app-contacts-none = No contact on the phone yet.
phone-app-phone-label = phone
phone-app-email-label = email
phone-app-write-email = Email
phone-app-message = Message
# The Android phone in « Téléphone » (lot AN-08): its words where the iPhone's say iOS' limits.
phone-app-tagline-android = Your Android phone on the computer
phone-app-android-away-line = Keep it on the same Wi-Fi as the computer, with KDE Connect installed: it reconnects by itself.
phone-app-android-away-note = { $phone } is not connected: its conversations stay shown, sending waits for it.
phone-app-android-messages-waiting = Waiting for the phone's SMS
phone-app-android-messages-waiting-line = On the phone, open KDE Connect, tap this computer and grant « SMS » the permissions it asks for.
phone-app-android-contacts-waiting = Reading the phone's contacts
phone-app-android-contacts-waiting-line = On the phone, open KDE Connect, tap this computer and turn on contacts synchronisation: only names, numbers and email addresses are read.
phone-app-android-calls = Calls over Bluetooth
phone-app-android-calls-line = KDE Connect can neither dial nor answer. Pair the phone over Bluetooth too to call from the computer.
phone-app-android-no-conversation = No conversation on the phone yet.
phone-app-android-history = The phone's SMS and MMS, with their history, group conversations and photos.
phone-app-android-type-number = Type a number: the phone's contacts are not read yet.
phone-app-android-contacts-note = Read from the phone at each connection and kept in memory only: nothing is written on the computer.
phone-app-save = Save
phone-app-save-silent = The attachment was not asked for: the phone is not connected.
phone-app-android-contacts-count = { $count ->
    [one] { $count } contact from the phone
   *[other] { $count } contacts from the phone
}
# « Téléphone »'s calls of the Android phone (lot AN-09).
phone-app-recent = Recent calls
phone-app-recent-note = Since the phone connected: KDE Connect does not share its call history.
phone-app-recent-none = No calls since the phone connected.
phone-app-missed = Missed
phone-app-received = Answered
phone-app-dialled = Outgoing
phone-app-silence = Silence ringer
phone-app-silenced = Ringer silenced
phone-app-on-phone = In a call on the phone
phone-app-answer-on-phone = Answer on the phone. To answer from the computer, pair it over Bluetooth too.
