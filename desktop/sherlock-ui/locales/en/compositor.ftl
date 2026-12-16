# Texts of the compositor (lot I-04): screenshots, the warning before the lock, Super + P,
# on-screen display, light mode. Plain, warm and direct English,
# sentence case.

## Warning before the lock, and what logind shows
compositor-locking-in = Locking in { $seconds } s
compositor-keep-awake-who = SherlockOS
compositor-keep-awake-fullscreen = A video or a game in full screen
compositor-keep-awake-presentation = A presentation in progress

## Super + P
compositor-projection-title = Project
compositor-projection-laptop = Computer display only
compositor-projection-duplicate = Duplicate
compositor-projection-extend = Extend
compositor-projection-second = External screen only
compositor-projection-dnd-on = Do not disturb while projecting: on (Space)
compositor-projection-dnd-off = Do not disturb while projecting: off (Space)
compositor-plugged = { $name } connected — { $choice }
compositor-plugged-change = Change

## On-screen display
compositor-microphone-on = Microphone on
compositor-microphone-off = Microphone off
compositor-caps-lock-on = Caps Lock on
compositor-caps-lock-off = Caps Lock off
compositor-num-lock-on = Num Lock on
compositor-num-lock-off = Num Lock off
compositor-scroll-lock-on = Scroll Lock on
compositor-scroll-lock-off = Scroll Lock off

## Screenshots
compositor-screenshot-pictures-folder = Pictures
compositor-screenshot-folder = Screenshots
compositor-screenshot-app = Screenshot
compositor-screenshot-saved = Screenshot saved
compositor-screenshot-saved-copied = { $file }, copied to the clipboard
compositor-screenshot-file = Screenshot { $date } at { $time }.png
compositor-screenshot-file-copy = Screenshot { $date } at { $time } ({ $copy }).png
compositor-screenshot-copied = Screenshot copied
compositor-screenshot-copied-body = The screenshot is in the clipboard.
compositor-screenshot-area = Area
compositor-screenshot-window = Window
compositor-screenshot-screen = Entire screen
compositor-screenshot-timer-off = Off
compositor-screenshot-timer-three = 3 s
compositor-screenshot-timer-ten = 10 s
compositor-screenshot-desktop-folder = Desktop
compositor-screenshot-documents-folder = Documents
compositor-screenshot-timer = Timer
compositor-screenshot-options = Options
compositor-screenshot-cancel = Cancel
compositor-screenshot-capture = Capture
compositor-screenshot-save-in = Save to
compositor-screenshot-show-cursor = Show the pointer
compositor-screenshot-keys = Enter to save, Ctrl + C to copy

## Light mode
compositor-light-app = Settings
compositor-light-title = Visual effects reduced
compositor-light-body = Animations and transparency are reduced to keep the computer responsive. You can restore them in Settings › Accessibility.
compositor-light-open = Open Accessibility

## Super + G with windows open on the desktop (lot J-48)
compositor-game-mode-app = Game Mode
compositor-game-mode-title = Switch to Game Mode?
compositor-game-mode-body = { $count ->
    [one] Your open window will close.
   *[other] Your { $count } open windows will close.
} Anything not saved will be lost. Press Super + G again to confirm.
compositor-game-mode-go = Switch to Game Mode

## A window that stopped answering (lot UX-16b)
compositor-unresponsive-title = “{ $name }” is not responding
compositor-unresponsive-title-unnamed = This window is not responding
compositor-unresponsive-body = You can wait for it to respond, or force it to quit: anything not saved will be lost.
compositor-unresponsive-wait = Wait
compositor-unresponsive-force-quit = Force Quit
