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
store-updates-notice = Updates are made in Control Room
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
