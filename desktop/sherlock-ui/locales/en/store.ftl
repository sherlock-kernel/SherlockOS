# The texts of Supplies, the store (ADR 0065, lot ST-04, docs/store.md), in English.

store-name = Supplies
store-tagline = App store
store-minimize = Minimize
store-maximize = Maximize
store-close = Close
store-search = Search for an app
# The sections on the left.
store-discover = Discover
store-discover-line = The apps of Arch Linux and Flathub, by category.
store-categories = Categories
store-installed = Installed
store-installed-line = The apps of the catalog installed on this computer.
store-nothing-installed = No app of the catalog is installed.
store-updates = Updates
store-updates-line = The system and its apps are updated together.
store-updates-notice-line = Control Room updates the system, then the apps from Flathub. No app is updated alone.
store-open-control-room = Open Control Room
store-open-failed = Control Room did not open. Try again in a moment.
# The catalog: loading, missing, cut short.
store-loading = Loading the catalog…
store-empty = No app to show
store-empty-line = The catalogs of Arch Linux and Flathub cannot be found. They come with the system's updates, in Control Room.
store-truncated = Part of the catalog is not shown. It is larger than what Supplies reads.
# The cards.
store-more = Show more
store-installed-mark = Installed
store-source-sherlockos = SherlockOS
store-source-arch = Arch Linux
store-source-flathub = Flathub
store-count = { $count ->
    [one] { $count } app
   *[other] { $count } apps
}
# A search.
store-results = Results for "{ $query }"
store-no-result = No app matches "{ $query }".
# An application's sheet (lot ST-05).
store-back = Back
store-verified = Verified by Flathub
store-end-of-life = This application is no longer maintained by its authors.
store-from-sherlockos = Part of SherlockOS
store-from-arch = From Arch Linux, updated with the system
store-from-flathub = From Flathub, in a sandbox
store-for-you-only = For your account only
store-source = Source
store-licence = Licence
store-proprietary = Proprietary software
store-licence-unknown = Not given
store-developer = Developer
store-homepage = Website
store-details = Details
store-description-none = The catalog does not describe this application.
store-screenshots = Screenshots
store-screenshots-load = Load screenshots
store-screenshots-help = From Flathub's server, when a sheet opens.
store-screenshots-loading = Loading…
store-screenshots-failed = The screenshots could not be loaded.
store-screenshots-off = Screenshots are not loaded.
# What a Flatpak's sandbox lets it reach.
store-sandbox = What the application can reach
store-sandbox-reading = Reading the sandbox…
store-sandbox-unknown = Unknown while Flathub cannot be reached.
store-sandbox-network = The Internet
store-sandbox-no-network = No Internet access
store-sandbox-host = Every file of the computer
store-sandbox-home = Your whole home folder
store-sandbox-folders = These folders: { $folders }
store-sandbox-no-files = Only the files you open with it
store-sandbox-devices = Every device: webcam, game controllers, USB keys
store-sandbox-sound = Sound and the microphone
store-folder-download = Downloads
store-folder-music = Music
store-folder-pictures = Pictures
store-folder-videos = Videos
store-folder-documents = Documents
store-folder-desktop = Desktop
# Installing and removing, from the sheet (lot ST-05b).
store-install = Install
store-remove = Remove
store-cancel = Cancel
store-version = Version
store-size = Size
store-size-add = { $download } to download, { $disk } on disk
store-size-remove = { $size } on disk
store-planning = Preparing the plan…
store-plan-added = What is added
store-plan-removed = What is removed
store-plan-kept = What stays
store-plan-total-add = { $download } to download, { $disk } on disk.
store-plan-total-remove = { $size } freed on disk.
store-plan-cached = already downloaded
store-kept-home = Your files, in your home folder.
store-kept-data = Its data, in { $folder }.
store-delete-data = Also delete its data ({ $size })
store-password = The administrator password will be asked.
store-offline = No Internet connection. Installations come back with it.
store-already-installed = This application is already installed.
store-not-installed = This application is not installed.
store-refused-sherlockos = Part of SherlockOS.
store-refused-module = Part of the { $module } module. Remove the module in Control Room, Modules page.
store-refused-protected = The system needs it: it cannot be removed.
store-refused-required = Other packages need it: { $names }.
store-refused-outdated = Update the system first, in Control Room.
store-refused-unknown = Not found in the repositories at the system's date.
store-plan-databases = The package databases are not ready. Update the system first, in Control Room.
store-plan-failed = The plan could not be made. Try again in a moment.
# A run, and its end.
store-waiting-password = Waiting for the password…
store-step-check = Checking…
store-step-install = Installing…
store-step-remove = Removing…
store-step-flatpak = Downloading and installing from Flathub…
store-step-starting = Starting…
store-closing-is-fine = You can close Supplies: the operation goes on.
store-done-add = Installation finished.
store-done-remove = Removal finished.
store-denied = The password was not given: nothing changed.
store-not-started = Supplies could not start the operation. Try again in a moment.
store-lost = The operation did not start. The journal says more: journalctl -u 'sherlockos-app@*'.
store-failed-busy = Another update is running. Try again when it is over.
store-failed-refused = sherlockos-update refused this plan: nothing changed.
store-failed-snapshot = No snapshot could be taken: nothing changed.
store-failed-pacman = pacman failed. The system can go back to snapshot { $snapshot }, in Control Room.
store-failed-pacman-no-snapshot = pacman failed.
store-failed-flathub = Installing from Flathub failed: nothing changed.
store-failed-commit = Flathub gave another version than the one planned: it was removed. Try again.
store-failed-removal = The removal failed.
store-failed-stopped = The operation stopped before its end. The journal says more: journalctl -u 'sherlockos-app@*'.
store-data-kept = Its data could not be deleted.
# « Installées », « Mises à jour », offline (lot ST-06).
store-installed-arch = From Arch Linux
store-installed-flathub = From Flathub
store-installed-user = For your account only
store-installed-sherlockos = Part of SherlockOS
store-updates-up-to-date = The system is up to date.
store-updates-ready = An update is ready: it installs at the next restart, or now in Control Room.
store-updates-restart = Restart the computer to finish the update.
store-updates-problem = The last update stopped. Control Room says why.
store-updates-never = The system has not looked for updates yet.
store-updates-apps = Applications of the catalog updated with the system
store-updates-flathub = Flathub applications
store-updates-flathub-none = No Flathub application has a new version.
store-updates-flathub-offline = Flathub cannot be reached: its new versions are not known.
store-updates-flathub-failed = The last update of the Flathub applications failed. Control Room says more.
store-updates-reading = Reading the state of the updates…
store-offline-banner = Offline: the sheets stay readable, screenshots and installations come back with the connection.
store-screenshots-offline = Screenshots come back with the connection.
store-updates-waiting = { $count ->
    [one] One update is waiting.
   *[other] { $count } updates are waiting.
}
store-flathub-age = Flathub's catalog is { $days } days old: it is updated with the system, or when Supplies opens while the computer is online.
# « Découvrir » (lot ST-06b).
store-featured = Featured
store-recent = New versions
store-modules = SherlockOS modules
store-module-installed = Added
store-module-add = Add in Control Room
