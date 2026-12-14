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
