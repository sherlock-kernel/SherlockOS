# The texts of the password sheet (lot UX-01): polkit's questions in the desktop session.

auth-title = Password needed
auth-needed = Your password is needed to continue.
auth-needed-by = { $app } needs your password.
auth-account = For the account: { $user }
auth-password = Password
auth-show = Show the password
auth-hide = Hide the password
auth-cancel = Cancel
auth-allow = Allow
auth-details = Details
# The line under the field.
auth-wrong = Wrong password. Try again.
auth-checking = Checking…
auth-fingerprint = Or place your finger on the fingerprint reader.
auth-fingerprint-failed = Fingerprint not recognized. Type your password.
auth-allowed = Allowed.
# The details.
auth-detail-action = Action
auth-detail-command = Command
auth-detail-unit = Service
auth-detail-message = System message
# What is asked, in one plain sentence: the title of the sheet.
auth-action-update-settings = Change the settings of the automatic updates
auth-action-drivers = Install the drivers of your computer
auth-action-charge-limit = Limit how far the battery charges
auth-action-login-screens = Keep the arrangement of the screens for the login screen
auth-action-login-numlock = Keep Num Lock for the login screen
auth-action-secure-boot = Change how this computer starts
auth-action-wifi-password = Show a Wi-Fi network's password
auth-action-run = Run a command as the administrator
auth-action-units = Manage the system's services
auth-action-unit-files = Turn a system service on or off
auth-action-unit-start = Start the service { $unit }
auth-action-unit-stop = Stop the service { $unit }
auth-action-unit-restart = Restart the service { $unit }
auth-action-unit-reload = Reload the service { $unit }
auth-action-update = Update the system
auth-action-app-add = Install an application
auth-action-app-remove = Remove an application
auth-action-module-add = Install a module
auth-action-module-remove = Remove a module
auth-action-mount = Open a disk
auth-action-unlock = Unlock an encrypted disk
auth-action-eject = Eject a disk
auth-action-disk = Change a disk
auth-action-network-all = Change the network settings for every account
auth-action-network = Change the network settings
auth-action-accounts = Manage the accounts of this computer
auth-action-account = Change an account's information
auth-action-time = Change the date and the time
auth-action-hostname = Change the name of this computer
auth-action-locale = Change the system's language or keyboard
auth-action-power = Turn off or restart while other accounts are logged in
auth-action-software = Install, update or remove applications
auth-action-firmware = Update the firmware
auth-action-thunderbolt = Authorize a Thunderbolt device
auth-action-printers = Change the printing settings
auth-action-fingerprints = Manage the fingerprints
# The questions of NetworkManager (lot UX-05): the password of a VPN or of a wired network.
auth-network-enterprise = Enterprise network password
auth-network-vpn = VPN password
auth-network-other = Connection password
auth-network-needed-enterprise = The network “{ $name }” asks for your account's password.
auth-network-needed-vpn = The VPN “{ $name }” asks for its password to connect.
auth-network-needed-other = The connection “{ $name }” asks for its password.
auth-network-needed-secret = “{ $name }” asks for: { $secret }
auth-network-connect = Connect
auth-network-wrong = The password was refused. Try again.
auth-network-detail-connection = Connection
auth-network-detail-secret = Secret asked
# The questions of the Bluetooth agent (lot UX-06): a device that asks to pair, a service.
auth-bluetooth-pair = Bluetooth pairing
auth-bluetooth-service = Bluetooth connection
auth-bluetooth-needed-confirm = “{ $name }” asks to pair. Check that it shows the same code.
auth-bluetooth-needed-type = “{ $name }” asks to pair. Type this code on the device, then confirm.
auth-bluetooth-needed-show = To pair “{ $name }”, type this code on the device, then press Enter.
auth-bluetooth-service-audio = “{ $name }” asks to connect for sound.
auth-bluetooth-service-input = “{ $name }” asks to connect as a keyboard or a mouse.
auth-bluetooth-service-files = “{ $name }” asks to exchange files.
auth-bluetooth-service-network = “{ $name }” asks to share a network connection.
auth-bluetooth-service-phone = “{ $name }” asks for access to contacts and messages.
auth-bluetooth-service-other = “{ $name }” asks to use a Bluetooth service.
auth-bluetooth-caution = Accept only if this request comes from you.
auth-bluetooth-confirm = Confirm
auth-bluetooth-refuse = Refuse
auth-bluetooth-close = Close
auth-bluetooth-detail-device = Device
auth-bluetooth-detail-address = Address
auth-bluetooth-detail-service = Service

## The keyring's prompter (lot UX-04): what the keyring and GnuPG ask. The title and the
## sentence are the caller's; these fill what it leaves empty.
auth-keyring-title = Password requested
auth-keyring-title-new = New password
auth-keyring-title-confirm = Confirmation requested
auth-keyring-needed = A program of the session is waiting for your answer.
auth-keyring-needed-by = “{ $program }” is waiting for your answer.
auth-keyring-field-new = New password
auth-keyring-field-again = Once more
auth-keyring-different = The two passwords are not the same.
auth-keyring-wrong = The password was refused. Try again.
auth-keyring-unlock = Unlock
auth-keyring-continue = Continue
auth-keyring-detail-caller = Asked by
auth-keyring-detail-title = Subject
