# Control Room › Téléphone (lot PL-08, ADR 0078): the guided set-up of Phone Link, the state and
# switch of each part, the iPhone's applications, « Tout effacer », iOS' limits.

phone-settings-page = Téléphone
phone-settings-page-about = Les notifications, les messages, les appels et les contacts de ton iPhone ou de ton téléphone Android.
phone-settings-words = téléphone iphone android samsung galaxy pixel kde connect portable mobile phone link smartphone notifications messages sms imessage appels contacts bluetooth effacer associer sonner presse-papiers adresse ip écran scrcpy recopie samsung flow dex one ui

# The guided set-up.
phone-settings-setup = Configuration
phone-settings-step-choose = Choisis ton iPhone
phone-settings-step-choose-help = Parmi les téléphones appairés avec cet ordinateur.
phone-settings-no-phone = Aucun téléphone appairé. Appaire d'abord ton iPhone dans Bluetooth.
phone-settings-open-bluetooth = Ouvrir Bluetooth
phone-settings-step-iphone = Autorise cet ordinateur sur l'iPhone
phone-settings-step-iphone-help = Sur l'iPhone, ouvre Réglages › Bluetooth et touche le bouton d'information à côté de « { $computer } ». Active « Afficher les notifications » et « Synchroniser les contacts ».
phone-settings-step-iphone-ask = À la première connexion, l'iPhone demande aussi d'autoriser les notifications. Touche « Autoriser ».
phone-settings-step-link = Connexion
phone-settings-step-link-help = Chaque fonction s'active dès que l'iPhone est connecté.
phone-settings-step-done = Fait
phone-settings-step-todo = À faire
phone-settings-step-waiting = En attente

# The phone and its parts.
phone-settings-phone = iPhone
phone-settings-phone-help = Le téléphone dont l'ordinateur montre les notifications, les messages, les appels et les contacts.
phone-settings-connected = Connecté par Bluetooth.
phone-settings-not-connected = Pas connecté. Rapproche l'iPhone de l'ordinateur et déverrouille-le.
phone-settings-open-app = Ouvrir Téléphone
phone-settings-parts = Fonctions
phone-settings-notifications = Notifications
phone-settings-messages = Messages
phone-settings-calls = Appels
phone-settings-contacts = Contacts
phone-settings-notifications-search = Notifications de l'iPhone
phone-settings-messages-search = Messages de l'iPhone
phone-settings-calls-search = Appels de l'iPhone
phone-settings-contacts-search = Contacts de l'iPhone
phone-settings-state-off = Désactivé.
phone-settings-state-switched-on = Activé.
phone-settings-state-waiting = En attente de l'iPhone.
phone-settings-state-pairing = Confirme le code affiché sur l'iPhone et sur l'ordinateur.
phone-settings-state-on = Actif.
phone-settings-state-contacts-on = { $count ->
    [one] Actif. { $count } contact lu sur l'iPhone.
   *[other] Actif. { $count } contacts lus sur l'iPhone.
}
phone-settings-state-unavailable = Indisponible. Cet ordinateur n'a pas d'adaptateur Bluetooth en marche.
phone-settings-state-calls-unavailable = Indisponible. PipeWire ne prend pas en charge les appels Bluetooth sur cet ordinateur.
phone-settings-state-contacts-refused = Refusé par l'iPhone. Active « Synchroniser les contacts » dans ses réglages Bluetooth.
phone-settings-state-refused = Refusé par l'iPhone.
phone-settings-state-classic = Pas encore reçues : l'iPhone n'est appairé qu'en Bluetooth classique, et il n'envoie ses notifications qu'en Bluetooth basse consommation. Sur l'iPhone, dans Réglages › Bluetooth, touche ⓘ à côté de cet ordinateur puis « Oublier cet appareil ». Touche ensuite cet ordinateur dans « Autres appareils », confirme le code des deux côtés et active « Partager les notifications système ».
phone-settings-state-allow = Relié à l'iPhone, qui n'envoie pas encore ses notifications. Sur l'iPhone, dans Réglages › Bluetooth, touche ⓘ à côté de cet ordinateur et active « Partager les notifications système ».
phone-settings-service-stopped = Le service Téléphone ne répond pas. Ferme ta session, puis rouvre-la.

# The iPhone's applications.
phone-settings-apps = Applications de l'iPhone
phone-settings-apps-help = Celles dont l'iPhone a envoyé une notification. Une application muette n'affiche plus ses notifications sur l'ordinateur.
phone-settings-apps-none = Aucune application encore. Chacune apparaît ici à sa première notification.
phone-settings-mute = Muet
phone-settings-app-shown = Notifications affichées.
phone-settings-app-muted = Notifications masquées.

# « Tout effacer ».
phone-settings-data = Données de l'iPhone
phone-settings-clear = Tout effacer
phone-settings-clear-help = Oublie les messages, les contacts et les notifications que l'ordinateur garde en mémoire. Rien n'est effacé sur l'iPhone.
phone-settings-clear-question = Effacer les messages, les contacts et les notifications de l'iPhone gardés en mémoire ? Les messages effacés ne reviennent pas. Les contacts reviennent à la prochaine connexion.
phone-settings-clear-confirm = Effacer
phone-settings-cancel = Annuler
phone-settings-cleared = Les messages, les contacts et les notifications de l'iPhone sont effacés de l'ordinateur.

# iOS' limits.
phone-settings-limits = Limites d'iOS
phone-settings-limit-messages = Seuls les messages reçus pendant que l'iPhone est connecté arrivent ici, sans l'historique.
phone-settings-limit-groups = Les conversations de groupe, les photos, les vidéos et les messages vocaux restent sur l'iPhone.
phone-settings-limit-notifications = Les notifications arrivent sans image.
phone-settings-limit-calls = Les appels vidéo FaceTime restent sur l'iPhone.
phone-settings-limit-contacts = Les contacts servent à nommer les messages et les appels, sans photo. Rien n'est écrit sur l'iPhone.

# Android phones (lot AN-05, ADR 0079): the same page, the branch for a phone with KDE Connect.
phone-settings-branch-iphone = iPhone
phone-settings-branch-android = Android
phone-settings-android = Téléphone Android
phone-settings-android-help = Le téléphone Android dont l'ordinateur montre les notifications, les SMS, les appels et le presse-papiers, par KDE Connect sur le Wi-Fi.
phone-settings-android-step-install = Installe KDE Connect sur le téléphone
phone-settings-android-step-install-help = KDE Connect est gratuit et libre. Scanne un des deux codes avec l'appareil photo du téléphone, ou cherche « KDE Connect » dans sa boutique d'applications.
phone-settings-android-fdroid = F-Droid
phone-settings-android-play = Google Play
phone-settings-android-step-open = Ouvre KDE Connect sur le même Wi-Fi
phone-settings-android-step-open-help = Le téléphone et l'ordinateur doivent être sur le même réseau. Le téléphone apparaît ci-dessous : touche « Associer ». Tu peux aussi toucher « { $computer } » dans KDE Connect.
phone-settings-android-nearby-none = Aucun téléphone trouvé pour l'instant.
phone-settings-android-pair = Associer
phone-settings-android-requested = Demande envoyée. Vérifie le code, puis accepte sur le téléphone.
phone-settings-android-asked = Ce téléphone demande à s'associer.
phone-settings-android-code = Code : { $code }
phone-settings-android-accept = Accepter
phone-settings-android-refuse = Refuser
phone-settings-android-add-address = Ajouter par adresse IP
phone-settings-android-address-help = Si le téléphone n'apparaît pas, le réseau bloque peut-être la découverte. Son adresse IP est dans ses réglages Wi-Fi, sous le nom du réseau.
phone-settings-android-address = Adresse IP du téléphone
phone-settings-android-address-add = Ajouter
phone-settings-android-address-sent = Demande envoyée. Le téléphone apparaît dans la liste si KDE Connect y est ouvert.
phone-settings-android-address-wrong = Ce n'est pas une adresse IP. Exemple : 192.168.1.42.
phone-settings-android-step-code = Vérifie le code
phone-settings-android-step-code-help = Les deux écrans affichent les mêmes huit caractères. S'ils sont identiques, accepte ici et sur le téléphone.
phone-settings-android-open-network = Ce Wi-Fi est ouvert, sans mot de passe : l'ordinateur ne s'y montre pas aux téléphones. Les téléphones déjà associés s'y connectent quand même.
phone-settings-android-port-busy = Un autre programme utilise déjà KDE Connect sur cet ordinateur (KDE Connect ou GSConnect). Quitte-le, puis ferme ta session et rouvre-la.
phone-settings-android-keyring-locked = Le trousseau de clés est verrouillé : la clé de l'ordinateur ne peut pas être lue. Déverrouille-le dans Sécurité.
phone-settings-android-keyring-missing = Aucun trousseau de clés ne répond : la clé de l'ordinateur ne peut pas être gardée.
phone-settings-android-stopped = Le service Android ne répond pas. Ferme ta session, puis rouvre-la.
phone-settings-android-linked = Connecté par le Wi-Fi.
phone-settings-android-unlinked = Pas connecté. Ouvre KDE Connect sur le téléphone, sur le même Wi-Fi que l'ordinateur.
phone-settings-android-signal = { $bars ->
    [one] { $network } · { $bars } barre sur 4
   *[other] { $network } · { $bars } barres sur 4
}
phone-settings-android-signal-mobile = Réseau mobile
phone-settings-android-ring = Faire sonner
phone-settings-android-ring-search = Faire sonner le téléphone
phone-settings-android-ring-help = Le téléphone sonne à plein volume, même en silencieux, jusqu'à ce qu'on le touche.
phone-settings-android-rung = Le téléphone sonne.
phone-settings-android-forget = Oublier ce téléphone
phone-settings-android-forget-search = Oublier le téléphone Android
phone-settings-android-forget-help = Il faudra l'associer de nouveau pour le retrouver ici.
phone-settings-android-forget-question = Oublier « { $phone } » ? Ses notifications quittent l'ordinateur et il faudra l'associer de nouveau.
phone-settings-android-forget-confirm = Oublier
phone-settings-android-failed = Le service Android n'a pas pu le faire. Réessaie.
phone-settings-clipboard = Presse-papiers
phone-settings-clipboard-search = Presse-papiers du téléphone
phone-settings-android-waiting = En attente du téléphone.
phone-settings-android-notifications-on = Actif. Chaque notification du téléphone s'affiche ici.
phone-settings-android-messages-on = Actif. Les SMS et les MMS sont dans Téléphone.
phone-settings-android-calls-on = Actif. Les appels du téléphone sonnent sur l'ordinateur.
phone-settings-android-clipboard-on = Actif. Un texte copié d'un côté se colle de l'autre.
phone-settings-android-apps = Applications du téléphone
phone-settings-android-apps-help = Celles dont le téléphone a envoyé une notification depuis l'ouverture de ta session. Une application muette n'affiche plus ses notifications sur l'ordinateur.

# Samsung's extras (lot AN-16, ADR 0079): the phone's screen with scrcpy, One UI's advice, what
# is not possible.
phone-settings-android-screen = Écran du téléphone
phone-settings-android-screen-help = Le téléphone s'affiche dans une fenêtre et se pilote à la souris et au clavier, avec scrcpy. Une fois pour toutes : active le débogage USB dans ses options pour les développeurs, branche-le en USB et touche « Autoriser » sur le téléphone.
phone-settings-android-screen-show = Afficher l'écran
phone-settings-android-screen-wireless = Sans fil
phone-settings-android-screen-wireless-help = « Sans fil » : le téléphone branché, l'écran s'ouvre par le Wi-Fi ; le câble peut ensuite être débranché.
phone-settings-android-screen-developer = Pour les options pour les développeurs : Paramètres › À propos du téléphone, touche sept fois « Numéro de build ». Sur un Galaxy : À propos du téléphone › Informations sur le logiciel › « Numéro de version ».
phone-settings-android-screen-missing = scrcpy n'est pas installé sur cet ordinateur. Installe les mises à jour, puis réessaie.
phone-settings-android-screen-shown = L'écran s'ouvre. Si rien ne vient, déverrouille le téléphone et vérifie le câble.
phone-settings-android-samsung = Sur un Galaxy, One UI met KDE Connect en veille et la liaison se coupe. Paramètres › Batterie › Limites d'utilisation en arrière-plan › Applications jamais en veille : ajoute KDE Connect.
phone-settings-android-limits = Ce qui reste fermé
phone-settings-android-limit-flow = Samsung Flow et Lien avec Windows sont réservés à Windows : Samsung et Microsoft n'en publient rien.
phone-settings-android-limit-apps = Une application du téléphone ne s'ouvre pas seule dans une fenêtre : scrcpy montre l'écran entier.
phone-settings-android-limit-dex = DeX pour PC n'existe plus : Samsung l'a arrêté.
phone-settings-android-limit-notes = Samsung Notes et Samsung Cloud ne s'ouvrent que sur les appareils Samsung.
phone-settings-android-limit-google = Les services entre appareils de Google demandent un compte Google et restent entre leurs propres appareils.
