# Le bureau : les fichiers du dossier Bureau sur le fond d'écran (desktop-icons, docs/desktop.md).

# Le menu du bureau (lot DK-02).
desktop-new-document = Nouveau document
desktop-new-text = Document texte
desktop-new-document-name = Nouveau document
desktop-new-document-numbered = Nouveau document { $n }
desktop-arrange-by = Ranger par
desktop-arrange-name = Nom
desktop-arrange-kind = Type
desktop-arrange-date = Date de modification
desktop-arrange-size = Taille
desktop-align = Aligner
desktop-show-in-evidence = Afficher dans Evidence
desktop-change-wallpaper = Changer le fond d'écran…
desktop-display-settings = Réglages d'affichage…
desktop-settings = Réglages du bureau…
desktop-select-all = Tout sélectionner

# Le menu des éléments.
desktop-no-application = Aucune application
desktop-get-info = Lire les informations

# Les lieux affichés à côté des fichiers (lot DK-04).
desktop-home = Dossier personnel

# Ce qui est fait, au bas de l'écran, avec « Annuler ».
desktop-trashed = { $count ->
    [one] « { $name } » placé dans la Corbeille.
   *[other] { $count } éléments placés dans la Corbeille.
}
desktop-moved = { $count ->
    [one] « { $name } » déplacé sur le bureau.
   *[other] { $count } éléments déplacés sur le bureau.
}
desktop-copied = { $count ->
    [one] « { $name } » copié sur le bureau.
   *[other] { $count } éléments copiés sur le bureau.
}
desktop-moved-into = { $count ->
    [one] « { $name } » déplacé dans « { $folder } ».
   *[other] { $count } éléments déplacés dans « { $folder } ».
}
desktop-copied-into = { $count ->
    [one] « { $name } » copié dans « { $folder } ».
   *[other] { $count } éléments copiés dans « { $folder } ».
}
desktop-linked-into = { $count ->
    [one] Lien vers « { $name } » créé dans « { $folder } ».
   *[other] { $count } liens créés dans « { $folder } ».
}
desktop-items-copied = { $count ->
    [one] Élément copié. Colle-le avec Ctrl+V.
   *[other] { $count } éléments copiés. Colle-les avec Ctrl+V.
}
desktop-items-cut = { $count ->
    [one] Élément coupé. Colle-le avec Ctrl+V.
   *[other] { $count } éléments coupés. Colle-les avec Ctrl+V.
}
desktop-undone = Annulé.
desktop-undo = Annuler
desktop-failed = Impossible : { $reason }
desktop-no-trash = Ce disque n'a pas de corbeille : rien n'a été supprimé.
desktop-open-failed = Impossible d'ouvrir « { $name } ».

# Un lanceur (.desktop) jamais autorisé, avant qu'il se lance (lot Q-318).
desktop-launcher-title = Lancer « { $name } » ?
desktop-launcher-body = Ce lanceur n'a encore jamais été autorisé. Ne le lance que si tu sais d'où il vient. Il exécutera :
desktop-launcher-allow = Autoriser et lancer
desktop-launcher-cancel = Annuler
desktop-allow-launching = Autoriser le lancement
