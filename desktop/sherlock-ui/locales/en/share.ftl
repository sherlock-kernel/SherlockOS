# The texts of the sharing agent, files with Apple devices (ADR 0072, lot AD-04) and Android devices
# (ADR 0079, lot AN-13). AirDrop and Quick Share are their owners' trademarks: they are named only to
# say what the feature is compatible with.

share-app = Nearby sharing
share-received = { $count ->
    [one] File received
   *[other] { $count } files received
}
share-show = Show in Evidence
share-links = { $count ->
    [one] Link received
   *[other] { $count } links received
}
share-links-not-opened = Links are not opened automatically.
# Under the names listed in a notification.
share-more = { $count ->
    [one] and { $count } more
   *[other] and { $count } more
}
share-failed = Receiving interrupted
share-failed-body = The file was not received in full. Ask the device to send it again.
share-not-started = Cannot receive files
share-not-started-body = The Wi-Fi card did not answer. Try again in a moment.
share-interrupted = Receiving stopped
share-interrupted-body = Receiving stopped before the end. The file under way was not received.
share-wifi-back = Wi-Fi restored
share-wifi-back-body = Receiving is over and the Wi-Fi is connected again.
share-wifi-not-back = The Wi-Fi did not reconnect
share-wifi-not-back-body = Receiving is over. Choose your network in the top bar to reconnect.

# The sheet before a window that cuts the Wi-Fi.
share-confirm-title = Receive from an Apple device?
share-confirm-body = { $minutes ->
    [one] Your Wi-Fi card cannot do both at once: the Wi-Fi will be off while receiving, one minute for a device to send you something, then it reconnects by itself.
   *[other] Your Wi-Fi card cannot do both at once: the Wi-Fi will be off while receiving, { $minutes } minutes for a device to send you something, then it reconnects by itself.
}
share-cancel = Cancel
share-activate = Turn on
# A request. $sender is the name the device gives.
share-request-title = { $count ->
    [one] { $sender } wants to send you an item
   *[other] { $sender } wants to send you { $count } items
}
share-request-someone = An Apple device
share-request-where = Accepted files go to Downloads.
share-no-preview = No preview
share-refuse = Decline
share-accept = Accept
# Stopping while a file is under way.
share-stop-title = Stop receiving?
share-stop-body = The file under way will be lost.
share-continue = Continue
share-stop = Stop

# The bar (lot AD-05): the tile of the control centre, its line, the indicator, the Wi-Fi.
share-tile = Receive
share-tile-off = Off
share-tile-asking = Confirming…
share-tile-starting = Turning on…
# $time is what is left of the window, as 0:42.
share-tile-open = Visible · { $time }
share-tile-receiving = Receiving…
share-tile-restoring = Reconnecting Wi-Fi…
share-indicator = Receiving · { $time }
share-indicator-starting = Receiving
share-indicator-stop = Stop receiving
share-wifi-cut = Wi-Fi off while receiving
share-wifi-cut-short = Off while receiving

# Sending (lot AD-06): the menus, the picker, the progress, the notifications.
share-send-to = Send to a device…
share-send-title = { $count ->
    [one] Send a file to a device
   *[other] Send { $count } files to a device
}
share-send-searching = Looking for devices nearby…
share-send-none = No device found. Unlock the device: on an Android phone, make Quick Share visible to everyone; on an iPhone, open its AirDrop sharing. Then look again.
share-send-wifi = The Wi-Fi is off while sending, then reconnects by itself.
share-search-again = Look again
# With an Android phone linked, when looking for Apple devices cuts the Wi-Fi (lot AN-10).
share-search-apple = Look for Apple devices
share-search-apple-cuts = Looking for Apple devices cuts the Wi-Fi, and so the phone, while sending.
share-progress-title = Sending to { $name }
share-progress-waiting = Waiting for { $name } to accept…
share-progress-sending = Sending…
share-sent = Sent to { $name }
share-sent-body = The device received the files.
share-declined = { $name } declined
share-declined-body = The files were not sent.
share-send-failed = Could not send
share-send-failed-body = The device did not answer. Check that it is unlocked and near the computer, then try again.
share-indicator-sending = Sending…

# Receiving from Android devices (lot AN-13): the sheet that asks which devices when one card cannot
# do both, a request with its four digits, the notifications.
share-choose-title = Receive from which device?
share-choose-body = Your Wi-Fi card cannot receive from both at once.
share-choose-android = Android phone or tablet
share-choose-android-line = The Wi-Fi stays connected, for 10 minutes
share-choose-apple = iPhone, iPad or Mac
share-choose-apple-line = { $minutes ->
    [one] The Wi-Fi is cut for one minute
   *[other] The Wi-Fi is cut for { $minutes } minutes
}
share-nearby-someone = An Android device
share-code-check = Check that the device shows the same code.
share-text-received = Text received
share-no-room = Not enough space
share-no-room-body = The files were not received: the disk does not have enough free space.

# Lot AN-15: the QR code a phone scans to receive by Quick Share (Galaxy phones, and any phone
# that does not show the computer).
share-code-row = Show a QR code
share-code-row-line = For a Galaxy, or a phone that does not appear
share-code-title = { $count ->
    [one] Send the file by QR code
   *[other] Send the { $count } files by QR code
}
share-code-how = On the phone, open the camera and point it at this code: sending starts as soon as it reads it. The phone must be on the same Wi-Fi.
share-code-waiting = Waiting for the phone…
share-code-back = Back
