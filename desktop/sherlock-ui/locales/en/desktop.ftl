# The desktop: the files of the Desktop folder on the wallpaper (desktop-icons, docs/desktop.md).

# The desktop's menu (lot DK-02).
desktop-new-document = New Document
desktop-new-text = Text Document
desktop-new-document-name = New Document
desktop-new-document-numbered = New Document { $n }
desktop-arrange-by = Sort By
desktop-arrange-name = Name
desktop-arrange-kind = Kind
desktop-arrange-date = Date Modified
desktop-arrange-size = Size
desktop-align = Clean Up
desktop-show-in-evidence = Show in Evidence
desktop-change-wallpaper = Change Wallpaper…
desktop-display-settings = Display Settings…
desktop-settings = Desktop Settings…
desktop-select-all = Select All

# The items' menu.
desktop-no-application = No Application
desktop-get-info = Get Info

# The places shown beside the files (lot DK-04).
desktop-home = Home

# What was done, at the bottom of the screen, with “Undo”.
desktop-trashed = { $count ->
    [one] “{ $name }” moved to the Trash.
   *[other] { $count } items moved to the Trash.
}
desktop-moved = { $count ->
    [one] “{ $name }” moved to the desktop.
   *[other] { $count } items moved to the desktop.
}
desktop-copied = { $count ->
    [one] “{ $name }” copied to the desktop.
   *[other] { $count } items copied to the desktop.
}
desktop-moved-into = { $count ->
    [one] “{ $name }” moved to “{ $folder }”.
   *[other] { $count } items moved to “{ $folder }”.
}
desktop-copied-into = { $count ->
    [one] “{ $name }” copied to “{ $folder }”.
   *[other] { $count } items copied to “{ $folder }”.
}
desktop-linked-into = { $count ->
    [one] Link to “{ $name }” made in “{ $folder }”.
   *[other] { $count } links made in “{ $folder }”.
}
desktop-items-copied = { $count ->
    [one] Item copied. Paste it with Ctrl+V.
   *[other] { $count } items copied. Paste them with Ctrl+V.
}
desktop-items-cut = { $count ->
    [one] Item cut. Paste it with Ctrl+V.
   *[other] { $count } items cut. Paste them with Ctrl+V.
}
desktop-undone = Undone.
desktop-undo = Undo
desktop-failed = Not possible: { $reason }
desktop-no-trash = This disk has no trash: nothing was deleted.
desktop-open-failed = “{ $name }” could not be opened.

# A launcher (.desktop) never allowed, before it runs (lot Q-318).
desktop-launcher-title = Open “{ $name }”?
desktop-launcher-body = This launcher has never been allowed. Only open it if you know where it comes from. It will run:
desktop-launcher-allow = Allow and Open
desktop-launcher-cancel = Cancel
desktop-allow-launching = Allow Launching
