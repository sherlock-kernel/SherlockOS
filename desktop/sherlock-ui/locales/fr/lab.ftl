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

# The sandboxes (lot L-12).
lab-sandboxes = Bacs à sable
lab-sandboxes-line = Un espace jetable pour essayer du code sans toucher au système.
lab-new-sandbox = Nouveau bac à sable
lab-no-sandbox = Aucun bac à sable pour l'instant. Chacun naît sans réseau et sans accès à tes fichiers.
lab-sandbox-name = Nom, par exemple essai-script
lab-sandbox-name-rule = Des minuscules, des chiffres et des tirets, 32 au plus, sans tiret au début.
lab-sandbox-name-taken = Ce nom est déjà pris.
lab-sandbox-sealed = Il naît sans réseau et sans accès à tes fichiers. L'image est téléchargée si elle manque.
lab-create = Créer
lab-creating = Création…
lab-cancel = Annuler
lab-sandbox-frozen = Figé
lab-network-cut = Réseau coupé
lab-network-open = Réseau ouvert
lab-terminal = Terminal
lab-freeze = Figer
lab-thaw = Reprendre
lab-launch = Lancer
lab-cut-network = Couper le réseau
lab-open-network = Ouvrir le réseau
lab-throw-away = Jeter
lab-throw-away-ask = Jeter { $name } et tout ce qu'il contient ?
lab-shell-failed = Le terminal n'a pas pu s'ouvrir.

# The project templates (lot L-14).
lab-templates = Modèles de projet
lab-templates-line = Un projet prêt à coder, créé en un clic dans ton dossier Projets.
lab-template-rust = Outil Rust en ligne de commande
lab-template-rust-line = Un programme cargo : Cargo.toml et src/main.rs.
lab-template-rust-folder = outil-rust
lab-template-python = Script Python
lab-template-python-line = Un main.py et son requirements.txt, à lancer dans un environnement virtuel (venv).
lab-template-python-folder = script-python
lab-template-node = App Node.js en TypeScript
lab-template-node-line = Un package.json, un tsconfig.json et src/index.ts ; npm install fait le reste.
lab-template-node-folder = app-node
lab-template-web = Page web statique
lab-template-web-line = Un index.html, sa feuille de style et son script, sans rien à installer.
lab-template-web-folder = page-web
lab-template-java = Application Java avec Maven
lab-template-java-line = Un pom.xml et sa classe principale, pour Java 21.
lab-template-java-folder = app-java
lab-template-image = Conteneur de dev : { $image }
lab-customize = Nom et dossier…
lab-project-name = Nom du projet
lab-project-name-rule = Des minuscules, des chiffres, des tirets et des soulignés, 64 au plus, une lettre au début.
lab-project-in = Il sera créé dans { $folder }, avec un dépôt git si git est installé.
lab-choose-folder = Choisir le dossier…
lab-choose-folder-title = Dossier du nouveau projet
lab-chooser-failed = Le sélecteur de dossiers n'a pas pu s'ouvrir.
lab-project-exists = Un dossier de ce nom existe déjà ici : rien n'a été remplacé.
lab-project-denied = Tu ne peux pas écrire dans ce dossier.
lab-project-failed = L'écriture a échoué ; rien n'a été laissé à moitié.
lab-project-made = { $name } est prêt
lab-git-done = Dépôt git créé.
lab-git-missing = Sans dépôt git : git n'est pas installé.
lab-git-failed = Sans dépôt git : git init a échoué.
lab-open-terminal = Ouvrir dans le terminal
lab-open-folder = Ouvrir le dossier
lab-folder-failed = Evidence n'a pas pu s'ouvrir.
