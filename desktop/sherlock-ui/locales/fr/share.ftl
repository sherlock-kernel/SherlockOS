# The texts of the sharing agent, files with Apple devices (ADR 0072, lot AD-04) and Android devices
# (ADR 0079, lot AN-13). AirDrop and Quick Share are their owners' trademarks: they are named only to
# say what the feature is compatible with.

share-app = Partage à proximité
share-received = { $count ->
    [one] Fichier reçu
   *[other] { $count } fichiers reçus
}
share-show = Afficher dans Evidence
share-links = { $count ->
    [one] Lien reçu
   *[other] { $count } liens reçus
}
share-links-not-opened = Les liens ne sont pas ouverts automatiquement.
# Under the names listed in a notification.
share-more = { $count ->
    [one] et { $count } autre
   *[other] et { $count } autres
}
share-failed = Réception interrompue
share-failed-body = Le fichier n'a pas été reçu en entier. Demande à l'appareil de l'envoyer de nouveau.
share-not-started = Impossible de recevoir des fichiers
share-not-started-body = La carte Wi-Fi n'a pas répondu. Réessaie dans un instant.
share-interrupted = Réception arrêtée
share-interrupted-body = La réception s'est arrêtée avant la fin. Le fichier en cours n'a pas été reçu.
share-wifi-back = Wi-Fi rétabli
share-wifi-back-body = La réception est terminée et le Wi-Fi est de nouveau connecté.
share-wifi-not-back = Le Wi-Fi ne s'est pas reconnecté
share-wifi-not-back-body = La réception est terminée. Choisis ton réseau dans la barre pour te reconnecter.

# The sheet before a window that cuts the Wi-Fi.
share-confirm-title = Recevoir d'un appareil Apple ?
share-confirm-body = { $minutes ->
    [one] Ta carte Wi-Fi ne peut pas faire les deux à la fois : le Wi-Fi sera coupé le temps de recevoir, une minute pour qu'un appareil t'envoie quelque chose, puis il se reconnectera tout seul.
   *[other] Ta carte Wi-Fi ne peut pas faire les deux à la fois : le Wi-Fi sera coupé le temps de recevoir, { $minutes } minutes pour qu'un appareil t'envoie quelque chose, puis il se reconnectera tout seul.
}
share-cancel = Annuler
share-activate = Activer
# A request. $sender is the name the device gives.
share-request-title = { $count ->
    [one] { $sender } veut t'envoyer un élément
   *[other] { $sender } veut t'envoyer { $count } éléments
}
share-request-someone = Un appareil Apple
share-request-where = Les fichiers acceptés vont dans Téléchargements.
share-no-preview = Aperçu indisponible
share-refuse = Refuser
share-accept = Accepter
# Stopping while a file is under way.
share-stop-title = Arrêter la réception ?
share-stop-body = Le fichier en cours sera perdu.
share-continue = Continuer
share-stop = Arrêter

# The bar (lot AD-05): the tile of the control centre, its line, the indicator, the Wi-Fi.
share-tile = Recevoir
share-tile-off = Désactivé
share-tile-asking = Confirmation…
share-tile-starting = Activation…
# $time is what is left of the window, as 0:42.
share-tile-open = Visible · { $time }
share-tile-receiving = Réception…
share-tile-restoring = Reconnexion du Wi-Fi…
share-indicator = Réception · { $time }
share-indicator-starting = Réception
share-indicator-stop = Arrêter la réception
share-wifi-cut = Wi-Fi coupé pendant la réception
share-wifi-cut-short = Coupé pendant la réception

# Sending (lot AD-06): the menus, the picker, the progress, the notifications.
share-send-to = Envoyer à un appareil…
share-send-title = { $count ->
    [one] Envoyer un fichier à un appareil
   *[other] Envoyer { $count } fichiers à un appareil
}
share-send-searching = Recherche des appareils à proximité…
share-send-none = Aucun appareil trouvé. Déverrouille l'appareil : sur un téléphone Android, rends Quick Share visible par tout le monde ; sur un iPhone, ouvre son partage AirDrop. Puis cherche de nouveau.
share-send-wifi = Le Wi-Fi est coupé pendant l'envoi, puis se reconnecte tout seul.
share-search-again = Chercher de nouveau
# With an Android phone linked, when looking for Apple devices cuts the Wi-Fi (lot AN-10).
share-search-apple = Chercher les appareils Apple
share-search-apple-cuts = Chercher les appareils Apple coupe le Wi-Fi, et donc le téléphone, le temps de l'envoi.
share-progress-title = Envoi à { $name }
share-progress-waiting = En attente de l'accord de { $name }…
share-progress-sending = Envoi en cours…
share-sent = Envoyé à { $name }
share-sent-body = L'appareil a reçu les fichiers.
share-declined = { $name } a refusé
share-declined-body = Les fichiers n'ont pas été envoyés.
share-send-failed = Envoi impossible
share-send-failed-body = L'appareil n'a pas répondu. Vérifie qu'il est déverrouillé et près de l'ordinateur, puis réessaie.
share-indicator-sending = Envoi…

# Receiving from Android devices (lot AN-13): the sheet that asks which devices when one card cannot
# do both, a request with its four digits, the notifications.
share-choose-title = Recevoir de quel appareil ?
share-choose-body = Ta carte Wi-Fi ne peut pas recevoir des deux à la fois.
share-choose-android = Téléphone ou tablette Android
share-choose-android-line = Le Wi-Fi reste connecté, pendant 10 minutes
share-choose-apple = iPhone, iPad ou Mac
share-choose-apple-line = { $minutes ->
    [one] Le Wi-Fi est coupé pendant une minute
   *[other] Le Wi-Fi est coupé pendant { $minutes } minutes
}
share-nearby-someone = Un appareil Android
share-code-check = Vérifie que l'appareil affiche le même code.
share-text-received = Texte reçu
share-no-room = Pas assez d'espace
share-no-room-body = Les fichiers n'ont pas été reçus : le disque n'a pas assez de place libre.

# Lot AN-15: the QR code a phone scans to receive by Quick Share (Galaxy phones, and any phone
# that does not show the computer).
share-code-row = Afficher un code QR
share-code-row-line = Pour un Galaxy, ou un téléphone qui n'apparaît pas
share-code-title = { $count ->
    [one] Envoyer le fichier par code QR
   *[other] Envoyer les { $count } fichiers par code QR
}
share-code-how = Sur le téléphone, ouvre l'appareil photo et vise ce code : l'envoi commence dès qu'il l'a lu. Le téléphone doit être sur le même Wi-Fi.
share-code-waiting = En attente du téléphone…
share-code-back = Retour
