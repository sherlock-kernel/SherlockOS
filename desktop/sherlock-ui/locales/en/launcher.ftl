# The texts of the launcher and of its panel "Ask Sherlock" (lot I-03). Plain, warm and direct
# English.

launcher-placeholder = Search or launch
launcher-key-escape = Esc
launcher-key-enter = Enter
launcher-applications = Applications
launcher-nothing = No results
launcher-calculator = Calculator
launcher-conversion = Conversion
launcher-system = System
launcher-files = Files
launcher-sherlock = Sherlock
launcher-settings = Settings
launcher-recent = Recent
launcher-windows = Windows
launcher-clipboard = Clipboard
launcher-emoji = Emoji
launcher-contacts = Contacts
launcher-contact-write = Write to { $email }
launcher-contact-copy-email = Copy the address { $email }
launcher-contact-call = Call { $phone }
launcher-contact-copy-phone = Copy the number { $phone }
launcher-clip-line = In the clipboard's history
launcher-clip-from = Copied from { $app }
launcher-actions = Actions
launcher-actions-key = Ctrl K
launcher-open = Open
launcher-reveal = Show in Evidence
launcher-copy-path = Copy the path
launcher-open-with = Open with { $app }
launcher-copy = Enter to copy the result
launcher-copied = Copied
# The words that find a system command: folded, without accents, separated by spaces.
launcher-lock = Lock
launcher-lock-line = Lock your session
launcher-lock-words = lock
launcher-log-out = Log out
launcher-log-out-line = Close your session
launcher-log-out-words = logout signout quit exit
launcher-reboot = Restart
launcher-reboot-line = Restart the computer
launcher-reboot-words = restart reboot
launcher-power-off = Shut down
launcher-power-off-line = Turn off the computer
launcher-power-off-words = shutdown poweroff
launcher-game-mode = Game mode
launcher-game-mode-line = Your open windows will close.
launcher-game-mode-words = jeu jeux game games steam gaming
launcher-confirm = Press Enter again to confirm
launcher-home = Home folder
launcher-ask = Ask Sherlock
launcher-ask-line = Tab to send the search to Sherlock
launcher-resume = Resume the conversation
launcher-resume-line = Tab to go back to “{ $request }”

## The panel "Ask Sherlock"

launcher-sherlock-title = Ask Sherlock
launcher-sherlock-subtitle = Sherlock acts on the system and asks for your consent before any change.
launcher-sherlock-field = Your request
launcher-sherlock-empty = Ask Sherlock your question. Esc to go back.
launcher-sherlock-thinking = Sherlock is thinking…
launcher-sherlock-plan = Sherlock's plan
launcher-sherlock-planned = Planned
launcher-sherlock-waiting = Waiting for your permission
launcher-sherlock-free = Free
launcher-sherlock-consented = With your permission
launcher-sherlock-refused = Refused
launcher-sherlock-failed = Failed
# A step done, after the level it ran at ("Free", "With your permission").
launcher-sherlock-done = { $level } · done
launcher-sherlock-offline = No Internet connection. Sherlock needs it to answer. Connect, then try again.
launcher-sherlock-no-sherlockd = Unable to reach Sherlock. The sherlockd service was not found.
launcher-sherlock-failed-answer = Sherlock could not answer. Try again in a moment.
launcher-sherlock-not-installed = Claude Code is not installed. Install it (https://code.claude.com/docs/en/setup), run `claude`, then sign in with /login.
launcher-sherlock-not-logged-in = Claude Code is not signed in. Run `claude` in a terminal, then sign in with /login. Sherlock never signs in for you.
launcher-sherlock-journal = Log
launcher-sherlock-journal-subtitle = All of Sherlock's actions are recorded.
launcher-sherlock-conversation = Conversation
launcher-sherlock-this-conversation = This conversation
launcher-sherlock-everything = Everything
launcher-sherlock-journal-empty = The log is empty.
launcher-sherlock-continue = Continue in Sherlock
# The lines of the journal: $tool is what Sherlock did, the consent window's sentence for the
# call (lot A-35), or the tool's name when it has none.
launcher-sherlock-journal-read = Read: { $tool }
launcher-sherlock-journal-consented = { $tool }, with your permission
launcher-sherlock-journal-refused = { $tool }: refused
launcher-sherlock-journal-timed-out = { $tool }: refused, no answer
launcher-sherlock-journal-nobody = { $tool }: refused, nobody to give permission
launcher-sherlock-journal-explain = { $tool }: not done, Explain mode
# A line of the journal whose call then failed.
launcher-sherlock-journal-error = { $line } (error)
