# Android phones through KDE Connect (ADR 0079): the service's notifications and the names it
# gives the keyring's items.

# The pairing asked by a phone (lot AN-03): a notification with its eight characters.
android-pair-asked = “{ $name }” wants to pair
android-pair-asked-body = Check that the phone shows the same code: { $key }
android-pair-accept = Pair
android-pair-refuse = Refuse
# The keyring's items, as Seahorse or KeePassXC lists them.
android-keyring-own = SherlockOS: this computer's key for KDE Connect
android-keyring-phone = SherlockOS: Android phone “{ $name }”

# Files with the phone (lot AN-10): what it shares, what is sent to it. The phone's name is the
# notification's application.
android-receiving = Receiving a file…
android-file-received = File received
android-text-received = Text received
android-link-received = Link received
android-open-link = Open link
android-show = Show in Evidence
android-receive-failed = File not received
android-receive-failed-body = “{ $file }” did not arrive whole. Send it again from the phone.
android-sending = Sending to “{ $name }”…
android-sent = Sent to “{ $name }”
android-send-failed = Couldn't send to “{ $name }”
android-send-failed-body = The phone didn't answer. Check that it's on the same Wi-Fi with KDE Connect open, then try again.
android-files = { $count ->
    [one] { $count } file
   *[other] { $count } files
}
# The name of a file the phone sent without one.
android-file = file
# An MMS without text, in the list of conversations of « Téléphone » (lot AN-08).
android-sms-photo = Photo
android-sms-video = Video
android-sms-audio = Audio
android-sms-attachment = Attachment
# A call of the Android phone that rings (lot AN-09): its notification, under the caller's name.
android-call-ringing = Incoming call on “{ $phone }”
android-call-silence = Silence ringer
android-call-silenced = Ringer silenced
# The top of phone-commands.conf, made when the phone asks to add a command: each line becomes
# a comment.
android-commands-file =
    The commands your phone can run on this computer from KDE Connect.
    One a line: the name the phone shows = the command.
    To try it, remove the # at the start of the next line, then save.
android-commands-example = Lock the screen
