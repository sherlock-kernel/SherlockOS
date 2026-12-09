# The texts of the Lab (lot L-10, docs/lab.md). French is the reference: « tu ».

lab-name = Labo
lab-tagline = Tout pour développer, déjà en place
lab-minimize = Réduire
lab-maximize = Agrandir
lab-close = Fermer
lab-containers = Conteneurs
lab-containers-line = Les conteneurs de tes projets, en marche ou arrêtés.
lab-docker = Docker
lab-docker-reading = Lecture de Docker…
lab-engine-running = En marche
lab-engine-absent = Pas installé
lab-engine-stopped = Arrêté
lab-engine-denied = Sans accès
lab-docker-absent = Docker n'est pas installé
lab-docker-absent-line = Ajoute le module Développement dans Control Room, page Modules : il installe Docker, git et les outils de compilation.
lab-docker-stopped = Docker est arrêté
lab-docker-stopped-line = Le démarrer demande le mot de passe d'un administrateur.
lab-docker-denied = Ton compte n'a pas accès à Docker
lab-docker-denied-line = Il n'est pas dans le groupe docker. Un administrateur peut l'y ajouter avec « sudo gpasswd -a { $user } docker » ; déconnecte-toi ensuite, puis reconnecte-toi.
lab-start-docker = Démarrer Docker
lab-starting = Démarrage…
lab-start-refused = Docker n'a pas démarré. Réessaie dans un instant.

# The containers (lot L-11).
lab-refresh = Actualiser
lab-no-container = Aucun conteneur pour l'instant. Ceux que tu crées avec « docker run » ou « docker compose up » apparaissent ici.
lab-running-since = En marche depuis { $duration }
lab-seconds = { $count } s
lab-minutes = { $count } min
lab-hours = { $count } h
lab-days = { $count ->
    [one] 1 jour
   *[other] { $count } jours
}
lab-container-running = En marche
lab-container-paused = En pause
lab-container-restarting = Redémarrage
lab-container-exited = Arrêté
lab-container-created = Créé
lab-container-other = État inconnu
lab-start = Démarrer
lab-stop = Arrêter
lab-restart = Redémarrer
lab-logs = Journal
lab-working = En cours…
lab-failed-gone = Ce conteneur n'existe plus.
lab-failed-refused = Docker a refusé : { $message }
lab-failed-silent = Docker n'a pas répondu à temps. Réessaie dans un instant.
lab-logs-title = Journal de { $name }
lab-logs-line = Les { $count } dernières lignes de ses sorties.
lab-logs-reading = Lecture du journal…
lab-logs-empty = Ce conteneur n'a encore rien écrit.
lab-back = Retour
lab-follow = Suivre
