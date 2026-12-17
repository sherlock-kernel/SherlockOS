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
lab-docker-absent-line = Ajoute le module Développement dans Control Room, page Modules : il installe Docker, git et les outils de compilation.
lab-docker-stopped = Docker est arrêté
lab-docker-stopped-line = Le démarrer demande le mot de passe d'un administrateur.
lab-docker-denied = Ton compte n'a pas accès à Docker
lab-docker-denied-line = Il n'est pas dans le groupe docker. Un administrateur peut l'y ajouter avec « sudo gpasswd -a { $user } docker » ; déconnecte-toi ensuite, puis reconnecte-toi.
lab-start-docker = Démarrer Docker
lab-starting = Démarrage…
lab-start-refused = Docker n'a pas démarré. Réessaie dans un instant.

# The containers (lot L-11).
lab-refresh = Actualiser
lab-no-container = Aucun conteneur pour l'instant. Ceux que tu crées avec « docker run » ou « docker compose up » apparaissent ici.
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
lab-failed-refused = Docker a refusé cette action.
# What Docker's line means, in our words (lot UX-08): its line is under « Détails ».
lab-failed-port = Un autre programme utilise déjà un port de ce conteneur. Arrête-le, puis réessaie.
lab-failed-name = Un autre conteneur porte déjà ce nom.
lab-failed-image = L'image de ce conteneur est introuvable.
lab-failed-full = Il n'y a plus de place sur le disque pour Docker.
lab-failed-running = Ce conteneur tourne encore. Arrête-le d'abord.
lab-failed-denied = Ton compte n'a pas accès à Docker.
lab-failed-network = Docker n'a pas pu joindre le réseau. Vérifie ta connexion, puis réessaie.
lab-failed-silent = Docker n'a pas répondu à temps. Réessaie dans un instant.
lab-logs-title = Journal de { $name }
lab-logs-line = Les { $count } dernières lignes de ses sorties.
lab-logs-reading = Lecture du journal…
lab-logs-empty = Ce conteneur n'a encore rien écrit.
lab-back = Retour
lab-follow = Suivre

# The sandboxes (lot L-18, ADR 0069): microVMs of sandbox-engine.
lab-sandboxes = Bacs à sable
lab-sandboxes-line = De petites machines virtuelles pour essayer du code, un agent IA ou un fichier sans toucher au système.
lab-new-sandbox = Nouveau bac à sable
lab-no-sandbox = Aucun bac à sable pour l'instant. Choisis un modèle pour en créer un. Chacun est une machine virtuelle à part, sans accès à tes fichiers.
lab-create = Créer
lab-creating = Création…
lab-cancel = Annuler
lab-network-cut = Réseau coupé
lab-network-open = Réseau ouvert
lab-terminal = Terminal
lab-freeze = Figer
lab-thaw = Reprendre
lab-shell-failed = Le terminal n'a pas pu s'ouvrir.
lab-sbx-reading = Lecture des bacs à sable…
lab-sbx-unavailable = Les bacs à sable ne sont pas disponibles
lab-sbx-presets = Modèle
lab-sbx-name = Nom du bac à sable
lab-sbx-create = Créer et démarrer
lab-sbx-form-line = L'image est téléchargée si elle manque, puis la machine virtuelle démarre.
lab-sbx-creating-line = La première fois, l'image est téléchargée. Ensuite, un bac à sable démarre en une seconde.
lab-sbx-advanced = Options avancées
lab-sbx-cpus = Processeurs
lab-sbx-memory = Mémoire
lab-sbx-disk = Disque
lab-sbx-network = Réseau
lab-sbx-network-cut = Coupé
lab-sbx-network-open = Ouvert
lab-sbx-network-allow = Liste autorisée
lab-sbx-network-listed = Réseau limité à une liste
lab-sbx-network-domains = { $count ->
    [one] Réseau limité à un domaine
   *[other] Réseau limité à { $count } domaines
}
lab-sbx-domains = Domaines autorisés, séparés par des virgules
lab-sbx-ports-label = Ports
lab-sbx-ports = Par exemple 3000, 8080
lab-sbx-persistent = Le garder après l'arrêt
lab-sbx-folder = Dossier partagé
lab-sbx-no-folder = Aucun
lab-sbx-choose-folder = Choisir un dossier…
lab-sbx-remove-folder = Retirer
lab-sbx-writable = Modifiable depuis le bac à sable
lab-sbx-folder-inside = Visible dans le bac à sable sous { $inside }. Jamais ton dossier personnel entier.
lab-sbx-file = Fichier à examiner
lab-sbx-no-file = Aucun fichier choisi
lab-sbx-choose-file = Choisir le fichier…
lab-sbx-file-inside = Il est copié dans { $inside }, jamais partagé. Le réseau reste coupé.
lab-sbx-file-needed = Choisis d'abord le fichier à examiner.
lab-sbx-microvm = microVM
lab-sbx-container = conteneur
lab-sbx-throwaway = jetable
lab-sbx-failed = échec
lab-sbx-more = Plus
lab-sbx-less = Moins
lab-sbx-more-tip = Les autres actions de ce bac à sable
lab-sbx-port = Port { $port }
lab-sbx-name-label = Nom
lab-sbx-kept = persistant
lab-sbx-usage = Processeur { $cpu } % · { $memory } sur { $total }
lab-sbx-usage-memory = Mémoire { $memory } sur { $total }
lab-sbx-mib = { $size } Mio
lab-sbx-gib = { $size } Gio
lab-sbx-folder-ro = { $folder } partagé en lecture seule
lab-sbx-folder-rw = { $folder } partagé en écriture
lab-sbx-browse = Ouvrir dans le navigateur
lab-sbx-disk-full = Arrêté parce que son disque a dépassé sa limite.
lab-sbx-start = Démarrer
lab-sbx-stop = Arrêter
lab-sbx-snapshots = Instantanés
lab-sbx-remove = Supprimer
lab-sbx-remove-ask = Supprimer { $name } avec son disque et ses instantanés ?
lab-sbx-install-claude = Installer Claude Code
lab-sbx-install-codex = Installer Codex
lab-sbx-note = Note, par exemple avant la mise à jour
lab-sbx-take = Prendre un instantané
lab-sbx-snapshots-reading = Lecture des instantanés…
lab-sbx-no-snapshot = Aucun instantané. Un instantané garde le disque tel qu'il est, pour y revenir ou en faire une copie.
lab-sbx-no-note = Sans note
lab-sbx-taken = Il y a { $age } · { $size }
lab-sbx-restore = Restaurer
lab-sbx-clone = Cloner
lab-sbx-image-ready = Prête
lab-sbx-image-missing = À télécharger
lab-sbx-prepare-all = Préparer tous les modèles
lab-sbx-prepare-line = Les images des modèles sont téléchargées d'avance : un bac à sable démarre ensuite en une seconde.
lab-sbx-prepare-failed = L'image de « { $preset } » n'a pas pu être téléchargée. { $reason }
lab-sbx-starting = Démarrage…
lab-sbx-stopping = Arrêt…
lab-sbx-freezing = Mise en pause…
lab-sbx-thawing = Reprise…
lab-sbx-removing = Suppression…
lab-sbx-snapshotting = Instantané en cours…
lab-sbx-restoring = Restauration…
lab-sbx-cloning = Clonage…
lab-percent = { $percent } %

# A sandbox's page (lot L-23): its tabs, its facts, its settings.
lab-sbx-details = Détails
lab-sbx-tab-overview = Vue d'ensemble
lab-sbx-tab-settings = Réglages
lab-sbx-restart = Redémarrer
lab-sbx-restarting = Redémarrage…
lab-sbx-applying = Application des réglages…
lab-sbx-apply = Appliquer
lab-sbx-revert = Annuler les changements
lab-sbx-settings-line = Le bac à sable est refait avec ces réglages : son disque est gardé, et il redémarre s'il tournait.
lab-sbx-variables = Variables d'environnement
lab-sbx-variables-line = Chaque commande lancée dans le bac à sable les a. Elles restent sur cet ordinateur, dans les réglages du bac à sable.
lab-sbx-variable = NOM=valeur
lab-sbx-variable-add = Ajouter une variable
lab-sbx-variable-remove = Retirer la variable
lab-sbx-command = Commande de démarrage
lab-sbx-image-line = Une image d'un registre (Docker Hub, ghcr.io, quay.io…) à la place de celle du modèle, par exemple postgres:16 : elle est téléchargée, puis son programme démarre. Vide, celle du modèle.
lab-sbx-command-hint = Par exemple npm run dev
lab-sbx-command-line = Lancée à chaque démarrage, à côté du terminal, à la place de celle de l'image ; ce qu'elle écrit est dans « Journal ».
lab-sbx-settings-same = Rien n'a changé.
lab-sbx-fact-state = État
lab-sbx-fact-isolation = Isolation
lab-sbx-fact-cpu = Processeur
lab-sbx-fact-memory = Mémoire
lab-sbx-fact-disk = Disque
lab-sbx-fact-network = Réseau
lab-sbx-fact-ports = Ports
lab-sbx-fact-image = Image
lab-sbx-fact-made = Création
lab-sbx-cpus-count = { $count ->
    [one] 1 processeur
   *[other] { $count } processeurs
}
lab-sbx-cpu-now = { $cpu } % d'un processeur
lab-sbx-memory-of = { $memory } sur { $total }
lab-sbx-disk-of = { $used } écrits, { $total } au plus
lab-sbx-disk-max = { $total } au plus
lab-sbx-made-ago = Il y a { $age }
lab-sbx-no-port = Aucun port publié.
lab-sbx-stopped-usage = Arrêté : il n'utilise rien.
lab-sbx-isolation-microvm = Machine virtuelle (krun), son propre noyau
lab-sbx-isolation-container = Conteneur : isolation réduite

# A sandbox's files (lot L-24).
lab-sbx-tab-files = Fichiers
lab-sbx-files-stopped = Démarre le bac à sable pour parcourir ses fichiers.
lab-sbx-files-reading = Lecture du dossier…
lab-sbx-files-empty = Ce dossier est vide.
lab-sbx-files-more = Et { $count } de plus, non affichés.
lab-sbx-up = Dossier parent
lab-sbx-send = Envoyer un fichier…
lab-sbx-send-title = Fichier à envoyer dans le bac à sable
lab-sbx-drop-hint = Ou glisse des fichiers ici depuis Evidence : ils sont copiés dans ce dossier.
lab-sbx-download = Télécharger
lab-sbx-sending = Envoi…
lab-sbx-downloading = Copie…
lab-sbx-sent = Envoyé dans { $path }.
lab-sbx-sent-many = { $count ->
    [one] 1 fichier envoyé dans ce dossier.
   *[other] { $count } fichiers envoyés dans ce dossier.
}
lab-sbx-downloaded = Copié dans { $path }.
lab-sbx-folder-entry = Dossier

# A sandbox's journal and its copy (lot L-25).
lab-sbx-tab-logs = Journaux
lab-sbx-logs-reading = Lecture des journaux…
lab-sbx-logs-empty = Rien n'a été écrit pour l'instant.
lab-sbx-logs-line = Ce que la machine virtuelle et le programme de l'image écrivent : les 200 dernières lignes, relues toutes les 3 secondes. Les erreurs en rouge.
lab-sbx-duplicate = Dupliquer
lab-sbx-duplicating = Duplication…
lab-sbx-model-save = Enregistrer comme modèle
lab-sbx-model-saving = Enregistrement du modèle…
lab-sbx-model-save-line = Le modèle garde son disque tel qu'il est et ses réglages : chaque bac à sable fait depuis lui part de là.
lab-sbx-model-name = Nom du modèle
lab-sbx-model-keep = Enregistrer
lab-sbx-model-badge = Mon modèle
lab-sbx-model-line = Enregistré depuis un bac à sable.
lab-sbx-model-from = Enregistré depuis un bac à sable { $preset }.
lab-sbx-model-remove = Retirer ce modèle
lab-sbx-model-saved = Modèle « { $name } » enregistré : il est parmi les modèles de « Nouveau bac à sable ».
lab-sbx-dockerfile = Depuis un Dockerfile…
lab-sbx-dockerfile-line = Un modèle construit à partir du Dockerfile d'un projet.
lab-sbx-dockerfile-title = Dockerfile du modèle
lab-sbx-build-starting = Préparation de la construction…
lab-sbx-model-built = Modèle « { $name } » construit : il est parmi les modèles de « Nouveau bac à sable ».
lab-sbx-export = Exporter
lab-sbx-exporting = Exportation…
lab-sbx-exported = Exporté dans { $file }. Ce fichier refait le bac à sable sur un autre ordinateur avec « Importer… ».
lab-sbx-import = Importer…
lab-sbx-import-title = Importer un bac à sable
lab-sbx-importing = Importation du bac à sable…
lab-sbx-imported = Bac à sable « { $name } » importé.

# A container's terminal, details and removal (lot L-27).
lab-ct-remove-ask = Supprimer le conteneur { $name } ? Ses volumes sont gardés.
lab-ct-inspect = Inspecter
lab-ct-details-reading = Lecture des détails…
lab-ct-image = Image
lab-ct-id = Identifiant
lab-ct-command = Commande
lab-ct-created = Création
lab-ct-exit = Code de sortie
lab-ct-restart = Redémarrage automatique
lab-ct-mounts = Montages
lab-ct-networks = Réseaux
lab-ct-variables = Variables
lab-ct-variables-hidden = { $names } (valeurs cachées)
lab-ct-mount-rw = { $from } → { $to }, en écriture
lab-ct-mount-ro = { $from } → { $to }, en lecture seule
lab-ct-none = Aucun
lab-ct-restart-no = Non
lab-ct-restart-always = Toujours
lab-ct-restart-unless-stopped = Sauf s'il a été arrêté
lab-ct-restart-on-failure = En cas d'échec

# What Docker keeps besides the containers (lot L-20).
lab-dk-containers = Conteneurs
lab-dk-images = Images
lab-dk-volumes = Volumes
lab-dk-networks = Réseaux
lab-dk-reading = Lecture de ce que Docker garde…
lab-dk-room = Images { $images } · volumes { $volumes } · cache de build { $cache }
lab-dk-no-image = Aucune image. Télécharge-en une, ou lance un projet qui en construit.
lab-dk-no-volume = Aucun volume. Un conteneur y garde ses données d'un démarrage à l'autre.
lab-dk-no-network = Aucun réseau.
lab-dk-projects = Projets Compose
lab-dk-project-running = { $running } sur { $total } en marche · { $dir }
lab-dk-project-stopped = Arrêté · { $dir }
lab-dk-pull-label = Télécharger une image
lab-dk-pull-placeholder = python:3.13-slim
lab-dk-pull = Télécharger
lab-dk-pulling = Téléchargement de { $image }…
lab-dk-pulled = { $image } est téléchargée.
lab-dk-pull-invalid = Un nom d'image s'écrit en minuscules, comme python:3.13-slim ou ghcr.io/org/app:v1.
lab-dk-untagged = Sans nom ({ $id })
lab-dk-image-line = { $size } · { $count ->
        [0] inutilisée
        [one] utilisée par un conteneur
       *[other] utilisée par { $count } conteneurs
    } · il y a { $age }
lab-dk-size-unknown = taille inconnue
lab-dk-volume-line = { $size } · { $count ->
        [0] inutilisé
        [one] monté par un conteneur
       *[other] monté par { $count } conteneurs
    }
lab-dk-with-project = { $line } · projet { $project }
lab-dk-network-line = { $driver } · { $count ->
        [0] aucun conteneur
        [one] un conteneur
       *[other] { $count } conteneurs
    }
lab-dk-network-builtin = { $driver } · réseau de Docker
lab-dk-remove = Supprimer
lab-dk-remove-ask = Supprimer { $name } ?
lab-dk-removing = { $what }…
lab-dk-removed = Supprimé.
lab-dk-freed = { $size } libérés.
lab-dk-prune-images = Supprimer les images inutilisées
lab-dk-prune-cache = Vider le cache de build
lab-dk-prune-volumes = Supprimer les volumes inutilisés
lab-dk-prune-networks = Supprimer les réseaux inutilisés
lab-dk-prune-images-ask = Supprimer toutes les images qu'aucun conteneur n'utilise ? Il faudra les télécharger de nouveau.
lab-dk-prune-cache-ask = Vider le cache de build ? Les prochaines constructions seront plus longues.
lab-dk-prune-volumes-ask = Supprimer tous les volumes qu'aucun conteneur ne monte ? Leurs données seront perdues.
lab-dk-prune-networks-ask = Supprimer tous les réseaux sur lesquels aucun conteneur n'est ?

# The project templates (lot L-14).
lab-templates = Modèles de projet
lab-templates-line = Un projet prêt à coder, créé en un clic dans ton dossier Projets.
lab-template-rust = Outil Rust en ligne de commande
lab-template-rust-line = Un programme cargo : Cargo.toml et src/main.rs.
lab-template-rust-folder = outil-rust
lab-template-python = Script Python
lab-template-python-line = Un main.py et son requirements.txt, à lancer dans un environnement virtuel (venv).
lab-template-python-folder = script-python
lab-template-node = App Node.js en TypeScript
lab-template-node-line = Un package.json, un tsconfig.json et src/index.ts ; npm install fait le reste.
lab-template-node-folder = app-node
lab-template-go = Programme Go
lab-template-go-line = Un go.mod et son main.go, à lancer avec go run.
lab-template-go-folder = programme-go
lab-open-sandbox = Ouvrir dans un bac à sable
lab-template-web = Page web statique
lab-template-web-line = Un index.html, sa feuille de style et son script, sans rien à installer.
lab-template-web-folder = page-web
lab-template-java = Application Java avec Maven
lab-template-java-line = Un pom.xml et sa classe principale, pour Java 21.
lab-template-java-folder = app-java
lab-template-spring = API Spring Boot avec PostgreSQL
lab-template-spring-line = Une API Java 21 et sa base PostgreSQL dans Docker : make db-up, make run, make test.
lab-template-spring-folder = api-spring
lab-template-node-postgres = API Node.js avec PostgreSQL
lab-template-node-postgres-line = Un serveur Node.js 22 et sa base PostgreSQL dans Docker : make db-up, make run, make test.
lab-template-node-postgres-folder = api-node
lab-template-image = Conteneur de dev : { $image }
lab-customize = Nom et dossier…
lab-project-name = Nom du projet
lab-project-name-rule = Des minuscules, des chiffres, des tirets et des soulignés, 64 au plus, une lettre au début.
lab-project-in = Il sera créé dans { $folder }, avec un dépôt git si git est installé.
lab-choose-folder = Choisir le dossier…
lab-choose-folder-title = Dossier du nouveau projet
lab-chooser-failed = Le sélecteur de dossiers n'a pas pu s'ouvrir.
lab-project-exists = Un dossier de ce nom existe déjà ici : rien n'a été remplacé.
lab-project-denied = Tu ne peux pas écrire dans ce dossier.
lab-project-failed = L'écriture a échoué ; rien n'a été laissé à moitié.
lab-project-made = { $name } est prêt
lab-git-done = Dépôt git créé.
lab-git-missing = Sans dépôt git : git n'est pas installé.
lab-git-failed = Sans dépôt git : git init a échoué.
lab-open-terminal = Ouvrir dans le terminal
lab-open-folder = Ouvrir le dossier
lab-folder-failed = Evidence n'a pas pu s'ouvrir.

# The tools (lot L-13).
lab-tools = Outils
lab-tools-line = La version de Rust, Node.js, Python et Java que chaque projet utilise.
lab-tools-hint = Rust passe par rustup, Node.js, Python et Java par mise. Pour que ton shell prenne la version du dossier, active mise une fois avec « mise activate ».
lab-choose-project = Choisir le projet…
lab-choose-project-title = Dossier du projet
lab-no-project = Aucun projet choisi
lab-no-project-line = Choisis le dossier d'un projet pour voir les versions qu'il fixe et installer celles qui manquent.
lab-project-reading = Lecture du projet…
lab-tool-rust = Rust
lab-tool-node = Node.js
lab-tool-python = Python
lab-tool-java = Java
lab-tool-pinned = Version { $version }, fixée dans { $file }
lab-tool-not-pinned = Aucune version fixée. Le projet prend celle par défaut de ton compte.
lab-tool-unreadable = { $file } nomme cet outil sous une forme que le Labo ne lit pas.
lab-tool-installed = Installée
lab-tool-missing = Pas installée
lab-rustup-missing = rustup n'est pas installé. Ajoute le module Développement dans Control Room, page Modules.
lab-mise-missing = mise n'est pas installé. Ajoute le module Développement dans Control Room, page Modules.
lab-pin = Fixer…
lab-set-pin = Fixer
lab-version = Version
lab-version-rule = Des lettres, des chiffres, des points, des tirets, des soulignés et des +, 40 au plus, sans espace.
lab-pin-in = Elle sera écrite dans { $file }. Le reste du fichier ne change pas.
lab-pin-elsewhere = Ce projet fixe { $tool } dans { $file }. Change la version dans ce fichier.
lab-pin-failed = La version n'a pas été écrite. Le fichier est resté tel quel.
lab-install = Installer
lab-installing = Installation de { $tool } { $version }…
lab-install-done = { $tool } { $version } est installé.
lab-install-failed = L'installation a échoué (code { $code }). Sa sortie est ci-dessous.
lab-install-stopped = L'installation s'est arrêtée avant la fin. Sa sortie est ci-dessous.
lab-install-cancelled = Installation annulée. Relance-la pour la reprendre.

# The shortcuts, in the tooltips of the buttons they double (lot L-38).
lab-key-section-1 = Ctrl + 1
lab-key-section-2 = Ctrl + 2
lab-key-section-3 = Ctrl + 3
lab-key-section-4 = Ctrl + 4
lab-key-new = Ctrl + N
lab-key-terminal = Ctrl + T
lab-key-refresh = F5
lab-key-tabs = Ctrl + Pg Suiv ou Pg Préc
