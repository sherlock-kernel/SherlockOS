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
