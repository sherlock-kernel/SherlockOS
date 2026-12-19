# Phone Link (ADR 0078): the iPhone's notifications, messages, calls and contacts.

phone-messages = Messages
phone-reply = Répondre
phone-unknown = Inconnu
phone-app = Téléphone
phone-incoming-call = Appel entrant
phone-answer = Répondre
phone-decline = Refuser
phone-hidden-number = Numéro masqué

# « Téléphone », the application (lot PL-07).
phone-app-name = Téléphone
phone-app-tagline = Ton iPhone sur l'ordinateur
phone-app-minimize = Réduire
phone-app-maximize = Agrandir
phone-app-close = Fermer
phone-app-messages = Messages
phone-app-calls = Appels
phone-app-contacts = Contacts
phone-app-key-section-1 = Ctrl + 1
phone-app-key-section-2 = Ctrl + 2
phone-app-key-section-3 = Ctrl + 3
phone-app-settings = Réglages du téléphone
phone-app-open-settings = Ouvrir les réglages du téléphone
phone-app-iphone = iPhone
phone-app-reading = Lecture du téléphone…
phone-app-connected = Connecté
phone-app-not-connected = Non connecté
phone-app-state-absent = Service arrêté
phone-app-state-no-phone = Aucun téléphone associé
phone-app-absent = Le service du téléphone ne répond pas
phone-app-absent-line = Il démarre avec ta session. Déconnecte-toi puis reconnecte-toi ; s'il ne répond toujours pas, regarde les réglages du téléphone.
phone-app-no-phone = Aucun téléphone associé
phone-app-no-phone-line = Jumelle ton iPhone en Bluetooth, ou associe ton téléphone Android avec l'application KDE Connect, puis choisis-le dans Control Room, page Téléphone.
phone-app-away = { $phone } n'est pas connecté
phone-app-away-line = Garde-le près de l'ordinateur, déverrouillé, Bluetooth activé : il se reconnecte tout seul.
phone-app-away-note = { $phone } n'est pas connecté : les conversations de cette session restent affichées, l'envoi et les appels attendent son retour.
phone-app-off-line = Active-les dans les réglages du téléphone.
phone-app-unavailable-line = Cet ordinateur ne peut pas les recevoir : pas d'adaptateur Bluetooth, ou un service du système manque.
phone-app-messages-off = Messages désactivés
phone-app-calls-off = Appels désactivés
phone-app-contacts-off = Contacts désactivés
phone-app-messages-unavailable = Messages indisponibles
phone-app-calls-unavailable = Appels indisponibles
phone-app-calls-unavailable-line = Le service d'appels de PipeWire ne répond pas sur cet ordinateur ; les messages et les contacts fonctionnent.
phone-app-contacts-unavailable = Contacts indisponibles
phone-app-contacts-refused = L'iPhone ne partage pas ses contacts
phone-app-contacts-refused-line = Sur l'iPhone : Réglages › Bluetooth › (i) à côté de cet ordinateur, active « Synchroniser les contacts ».
phone-app-messages-waiting = En attente des messages de l'iPhone
phone-app-messages-waiting-line = Sur l'iPhone : Réglages › Bluetooth › (i) à côté de cet ordinateur, active « Afficher les notifications ».
phone-app-calls-waiting = En attente de la liaison des appels
phone-app-calls-waiting-line = L'iPhone relie ses appels à l'ordinateur quelques secondes après sa connexion Bluetooth.
phone-app-contacts-waiting = Lecture des contacts de l'iPhone
phone-app-contacts-waiting-line = Si l'iPhone le demande, autorise le partage des contacts avec cet ordinateur.
phone-app-new-message = Nouveau message
phone-app-no-conversation = Aucun message pour l'instant. Ceux que l'iPhone reçoit pendant qu'il est connecté arrivent ici.
phone-app-limits-short = Seuls les messages reçus pendant que l'iPhone est connecté s'affichent.
phone-app-limits = Seuls les messages reçus pendant que l'iPhone est connecté s'affichent : ni l'historique, ni les conversations de groupe, ni les photos, vidéos et messages vocaux, qui restent sur l'iPhone.
phone-app-limits-thread = Les messages d'avant la connexion, les photos et les vidéos restent sur l'iPhone.
phone-app-limits-group = Un seul destinataire : l'iPhone n'ouvre pas les conversations de groupe à l'ordinateur. Il choisit lui-même iMessage ou SMS.
phone-app-choose = Choisis une conversation
phone-app-you = Toi : { $text }
phone-app-write = Écris un message
phone-app-send = Envoyer
phone-app-sending = Envoi…
phone-app-sent = Envoyé
phone-app-failed = Échec
phone-app-retry = Réessayer
phone-app-send-invalid = Ce numéro ne peut pas recevoir de message.
phone-app-send-silent = Le message n'est pas parti : le service du téléphone n'a pas répondu.
phone-app-to = À
phone-app-to-placeholder = Nom ou numéro
phone-app-unchoose = Changer de destinataire
phone-app-write-to = Écrire au { $number }
phone-app-name-number = { $name } · { $number }
phone-app-type-number = Tape un numéro : les contacts de l'iPhone ne sont pas lus.
phone-app-yesterday = Hier
phone-app-weekday = { $weekday ->
    [1] lun.
    [2] mar.
    [3] mer.
    [4] jeu.
    [5] ven.
    [6] sam.
   *[7] dim.
}
phone-app-date = { $date } { $month }
phone-app-stamp = { $day }, { $time }
phone-app-call = Appeler
phone-app-number-placeholder = Numéro
phone-app-erase = Effacer
phone-app-no-history = Pas d'historique d'appels : iOS ne le partage pas avec l'ordinateur.
phone-app-dial-invalid = Ce numéro ne peut pas être appelé.
phone-app-dial-silent = L'appel n'est pas parti : le service du téléphone n'a pas répondu.
phone-app-incoming = Appel entrant
phone-app-dialing = Appel…
phone-app-alerting = Sonnerie…
phone-app-active = En communication
phone-app-held = En attente
phone-app-ended = Appel terminé
phone-app-answer = Répondre
phone-app-decline = Refuser
phone-app-hang-up = Raccrocher
phone-app-mute = Muet
phone-app-keypad = Clavier
phone-app-audio-here = Audio sur l'ordinateur
phone-app-tones = Les touches s'envoient à l'appel.
phone-app-show-call = Afficher l'appel
phone-app-call-silent = Le service du téléphone n'a pas répondu.
phone-app-search = Rechercher un contact
phone-app-contacts-count = { $count ->
    [one] { $count } contact de l'iPhone
   *[other] { $count } contacts de l'iPhone
}
phone-app-contacts-note = Lus depuis l'iPhone à chaque connexion et gardés en mémoire seulement : rien n'est écrit sur l'ordinateur.
phone-app-no-contact = Aucun contact ne correspond.
phone-app-contacts-none = Aucun contact sur le téléphone pour l'instant.
phone-app-phone-label = téléphone
phone-app-email-label = e-mail
phone-app-write-email = E-mail
phone-app-message = Message
# The Android phone in « Téléphone » (lot AN-08): its words where the iPhone's say iOS' limits.
phone-app-tagline-android = Ton téléphone Android sur l'ordinateur
phone-app-android-away-line = Garde-le sur le même Wi-Fi que l'ordinateur, KDE Connect installé : il se reconnecte tout seul.
phone-app-android-away-note = { $phone } n'est pas connecté : ses conversations restent affichées, l'envoi attend son retour.
phone-app-android-messages-waiting = En attente des SMS du téléphone
phone-app-android-messages-waiting-line = Sur le téléphone, ouvre KDE Connect, touche cet ordinateur et accorde à « SMS » les autorisations qu'il demande.
phone-app-android-contacts-waiting = Lecture des contacts du téléphone
phone-app-android-contacts-waiting-line = Sur le téléphone, ouvre KDE Connect, touche cet ordinateur et active la synchronisation des contacts : seuls les noms, les numéros et les adresses e-mail sont lus.
phone-app-android-calls = Appels par Bluetooth
phone-app-android-calls-line = KDE Connect ne sait ni appeler ni répondre. Jumelle aussi le téléphone en Bluetooth pour appeler depuis l'ordinateur.
phone-app-android-no-conversation = Aucune conversation sur le téléphone pour l'instant.
phone-app-android-history = Les SMS et MMS du téléphone, avec leur historique, les conversations de groupe et les photos.
phone-app-android-type-number = Tape un numéro : les contacts du téléphone ne sont pas encore lus.
phone-app-android-contacts-note = Lus depuis le téléphone à chaque connexion et gardés en mémoire seulement : rien n'est écrit sur l'ordinateur.
phone-app-save = Enregistrer
phone-app-save-silent = La pièce jointe n'a pas été demandée : le téléphone n'est pas connecté.
phone-app-android-contacts-count = { $count ->
    [one] { $count } contact du téléphone
   *[other] { $count } contacts du téléphone
}
# « Téléphone »'s calls of the Android phone (lot AN-09).
phone-app-recent = Appels récents
phone-app-recent-note = Depuis que le téléphone est connecté : KDE Connect ne partage pas son historique d'appels.
phone-app-recent-none = Aucun appel depuis que le téléphone est connecté.
phone-app-missed = Manqué
phone-app-received = Reçu
phone-app-dialled = Émis
phone-app-silence = Couper la sonnerie
phone-app-silenced = Sonnerie coupée
phone-app-on-phone = En communication sur le téléphone
phone-app-answer-on-phone = Réponds sur le téléphone. Pour répondre depuis l'ordinateur, jumelle-le aussi en Bluetooth.
