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
store-updates-notice = Les mises à jour se font dans Control Room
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
store-installed-mark = Installée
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
