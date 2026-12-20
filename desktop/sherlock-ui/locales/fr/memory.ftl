# Memory full (lot Q-330, docs/memory.md): the notification of sherlockos-memory-watch when
# systemd-oomd or the kernel stopped an application to keep the system responsive.
memory-full = Mémoire saturée
memory-stopped = { $app } a été arrêtée pour garder le système réactif
# The warning before that point (lot Q-330): the heaviest application named, with a button that
# closes it, as macOS's « Votre système manque de mémoire d'application » offers to quit one.
memory-low = Mémoire presque saturée
memory-heaviest = { $app } utilise { $size }. Fermez-la pour libérer de la mémoire : sinon le système arrêtera l'application la plus lourde.
memory-close = Fermer { $app }
memory-dismiss = Ignorer
