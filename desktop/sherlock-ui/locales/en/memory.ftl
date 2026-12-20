# Memory full (lot Q-330, docs/memory.md): the notification of sherlockos-memory-watch when
# systemd-oomd or the kernel stopped an application to keep the system responsive.
memory-full = Memory full
memory-stopped = { $app } was stopped to keep the system responsive
# The warning before that point (lot Q-330): the heaviest application named, with a button that
# closes it, as macOS's « Your system has run out of application memory » offers to quit one.
memory-low = Memory almost full
memory-heaviest = { $app } is using { $size }. Close it to free memory: otherwise the system will stop the heaviest application.
memory-close = Close { $app }
memory-dismiss = Ignore
