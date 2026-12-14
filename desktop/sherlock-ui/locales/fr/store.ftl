# The texts of Supplies, the store (ADR 0065, lot ST-04, docs/store.md). French is the reference.
# « Supplies » is a name, kept in every language (writing-style.md); « Boutique d'applications » is
# its generic name, as in supplies.desktop.

store-name = Supplies
store-tagline = Boutique d'applications
store-minimize = Réduire
store-maximize = Agrandir
store-close = Fermer
store-search = Rechercher une application
# The sections on the left.
store-discover = Découvrir
store-discover-line = Les applications d'Arch Linux et de Flathub, par catégorie.
store-categories = Catégories
store-installed = Installées
store-installed-line = Les applications du catalogue installées sur cet ordinateur.
store-nothing-installed = Aucune application du catalogue n'est installée.
store-updates = Mises à jour
store-updates-line = Le système et ses applications sont mis à jour ensemble.
store-updates-notice-line = Control Room met à jour le système, puis les applications de Flathub. Aucune application n'est mise à jour seule.
store-open-control-room = Ouvrir Control Room
store-open-failed = Control Room ne s'est pas ouvert. Réessaie dans un instant.
# The catalog: loading, missing, cut short.
store-loading = Chargement du catalogue…
store-empty = Aucune application à afficher
store-empty-line = Les catalogues d'Arch Linux et de Flathub sont introuvables. Ils arrivent avec les mises à jour du système, dans Control Room.
store-truncated = Une partie du catalogue n'est pas affichée. Il dépasse la taille que Supplies lit.
# The cards.
store-more = Afficher plus
store-installed-mark = Sur l'ordinateur
store-source-sherlockos = SherlockOS
store-source-arch = Arch Linux
store-source-flathub = Flathub
store-count = { $count ->
    [one] { $count } application
   *[other] { $count } applications
}
# A search.
store-results = Résultats pour « { $query } »
store-no-result = Aucune application ne correspond à « { $query } ».
# An application's sheet (lot ST-05).
store-back = Retour
store-verified = Vérifié par Flathub
store-end-of-life = Cette application n'est plus maintenue par ses auteurs.
store-from-sherlockos = Fait partie de SherlockOS
store-from-arch = Depuis Arch Linux, mis à jour avec le système
store-from-flathub = Depuis Flathub, dans un bac à sable
store-for-you-only = Pour ton compte seulement
store-source = Source
store-licence = Licence
store-proprietary = Logiciel propriétaire
store-licence-unknown = Non précisée
store-developer = Développeur
store-homepage = Site web
store-details = Détails
store-description-none = Le catalogue ne décrit pas cette application.
store-screenshots = Captures d'écran
store-screenshots-load = Charger les captures d'écran
store-screenshots-help = Depuis le serveur de Flathub, à l'ouverture d'une fiche.
store-screenshots-loading = Chargement…
store-screenshots-failed = Les captures d'écran n'ont pas pu être chargées.
store-screenshots-off = Les captures d'écran ne sont pas chargées.
# What a Flatpak's sandbox lets it reach.
store-sandbox = Ce que l'application peut atteindre
store-sandbox-reading = Lecture du bac à sable…
store-sandbox-unknown = Inconnu tant que Flathub n'est pas joignable.
store-sandbox-network = Internet
store-sandbox-no-network = Pas d'accès à Internet
store-sandbox-host = Tous les fichiers de l'ordinateur
store-sandbox-home = Tout ton dossier personnel
store-sandbox-folders = Ces dossiers : { $folders }
store-sandbox-no-files = Seulement les fichiers que tu lui ouvres
store-sandbox-devices = Tous les périphériques : webcam, manettes, clés USB
store-sandbox-sound = Le son et le micro
store-folder-download = Téléchargements
store-folder-music = Musique
store-folder-pictures = Images
store-folder-videos = Vidéos
store-folder-documents = Documents
store-folder-desktop = Bureau
# Installing and removing, from the sheet (lot ST-05b).
store-install = Installer
store-remove = Retirer
store-cancel = Annuler
store-version = Version
store-size = Taille
store-size-add = { $download } à télécharger, { $disk } sur le disque
store-size-remove = { $size } sur le disque
store-planning = Préparation du plan…
store-plan-added = Ce qui est ajouté
store-plan-removed = Ce qui est retiré
store-plan-kept = Ce qui reste
store-plan-total-add = { $download } à télécharger, { $disk } sur le disque.
store-plan-total-remove = { $size } libérés sur le disque.
store-plan-cached = déjà téléchargé
store-kept-home = Tes fichiers, dans ton dossier personnel.
store-kept-data = Ses données, dans { $folder }.
store-delete-data = Supprimer aussi ses données ({ $size })
store-password = Le mot de passe administrateur va être demandé.
store-offline = Pas de connexion à Internet. Les installations reviennent avec elle.
store-already-installed = Cette application est déjà installée.
store-not-installed = Cette application n'est pas installée.
store-refused-sherlockos = Fait partie de SherlockOS.
store-refused-module = Fait partie du module { $module }. Retire le module dans Control Room, page Modules.
store-refused-protected = Le système en a besoin : elle ne peut pas être retirée.
store-refused-required = D'autres paquets en ont besoin : { $names }.
store-refused-outdated = Mets d'abord le système à jour, dans Control Room.
store-refused-unknown = Introuvable dans les dépôts à la date du système.
store-plan-databases = Les bases de paquets ne sont pas prêtes. Fais d'abord la mise à jour du système dans Control Room.
store-plan-failed = Le plan n'a pas pu être fait. Réessaie dans un instant.
# A run, and its end.
store-waiting-password = En attente du mot de passe…
store-step-check = Vérification…
store-step-install = Installation…
store-step-remove = Suppression…
store-step-flatpak = Téléchargement et installation depuis Flathub…
store-step-starting = Démarrage…
store-closing-is-fine = Tu peux fermer Supplies : l'opération continue.
store-done-add = Installation terminée.
store-done-remove = Suppression terminée.
store-denied = Le mot de passe n'a pas été donné : rien n'a changé.
store-not-started = Supplies n'a pas pu lancer l'opération. Réessaie dans un instant.
store-lost = L'opération ne s'est pas lancée. Le journal en dit plus : journalctl -u 'sherlockos-app@*'.
store-failed-busy = Une autre mise à jour est en cours. Réessaie quand elle sera finie.
store-failed-refused = sherlockos-update a refusé ce plan : rien n'a changé.
store-failed-snapshot = Aucun instantané n'a pu être pris : rien n'a changé.
store-failed-pacman = pacman a échoué. Le système peut revenir à l'instantané { $snapshot }, dans Control Room.
store-failed-pacman-no-snapshot = pacman a échoué.
store-failed-flathub = L'installation depuis Flathub a échoué : rien n'a changé.
store-failed-commit = Flathub a donné une autre version que celle prévue : elle a été retirée. Réessaie.
store-failed-removal = La suppression a échoué.
store-failed-stopped = L'opération s'est arrêtée avant la fin. Le journal en dit plus : journalctl -u 'sherlockos-app@*'.
store-data-kept = Ses données n'ont pas pu être supprimées.
# « Installées », « Mises à jour », offline (lot ST-06).
store-installed-arch = Depuis Arch Linux
store-installed-flathub = Depuis Flathub
store-installed-user = Pour ton compte seulement
store-installed-sherlockos = Fait partie de SherlockOS
store-updates-up-to-date = Le système est à jour.
store-updates-ready = Une mise à jour est prête : elle s'installe au prochain redémarrage, ou maintenant dans Control Room.
store-updates-restart = Redémarre l'ordinateur pour finir la mise à jour.
store-updates-problem = La dernière mise à jour s'est arrêtée. Control Room dit pourquoi.
store-updates-never = Le système n'a pas encore cherché de mise à jour.
store-updates-apps = Applications du catalogue mises à jour avec le système
store-updates-flathub = Applications de Flathub
store-updates-flathub-none = Aucune application de Flathub n'a de nouvelle version.
store-updates-flathub-offline = Flathub n'est pas joignable : ses nouvelles versions ne sont pas connues.
store-updates-flathub-failed = La dernière mise à jour des applications de Flathub a échoué. Control Room en dit plus.
store-updates-reading = Lecture de l'état des mises à jour…
store-offline-banner = Hors ligne : les fiches restent lisibles, les captures d'écran et les installations reviennent avec la connexion.
store-screenshots-offline = Les captures d'écran reviennent avec la connexion.
store-updates-waiting = { $count ->
    [one] Une mise à jour attend.
   *[other] { $count } mises à jour attendent.
}
store-flathub-age = Le catalogue de Flathub a { $days } jours : il se met à jour avec le système, ou à l'ouverture de Supplies quand l'ordinateur est en ligne.
# « Découvrir » (lot ST-06b).
store-featured = À la une
store-recent = Nouvelles versions
store-modules = Les modules de SherlockOS
store-module-installed = Ajouté
store-module-add = Ajouter dans Control Room
