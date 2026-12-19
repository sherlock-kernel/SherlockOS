# iCloud (ADR 0077, docs/icloud.md): the session service, Control Room's « Compte Apple », Evidence's places.

icloud-app = iCloud
icloud-keyring-label = Compte Apple (iCloud)
icloud-keyring-dav-label = Compte Apple (calendriers et contacts iCloud)
icloud-needs-password = Reconnecte-toi à ton compte Apple
icloud-needs-password-body = iCloud Drive et Photos iCloud sont en pause. Ton mot de passe suffit : pas besoin de code.
icloud-open = Ouvrir

# Control Room › Appareils Apple › « Compte Apple » (lot IC-05).
icloud-account = Compte Apple
icloud-account-about = Connecte ton compte Apple pour retrouver iCloud Drive et Photos iCloud dans Evidence.
icloud-account-words = icloud apple compte identifiant connexion drive photos mot de passe code
icloud-apple-id = Identifiant Apple
icloud-password = Mot de passe
icloud-sign-in = Se connecter
icloud-signing-in = Connexion à Apple…
icloud-password-note = Ton mot de passe n'est jamais enregistré : il sert une fois, puis la session est gardée dans le trousseau de ta session.
icloud-code = Code de validation
icloud-code-device = Saisis le code à six chiffres affiché sur ton iPhone, ton iPad ou ton Mac.
icloud-code-sms = Saisis le code à six chiffres envoyé par SMS au { $number }.
icloud-code-choose = Choisis le numéro qui recevra le code par SMS.
icloud-check-code = Valider
icloud-sms-to = SMS au { $number }
icloud-cancel = Annuler
icloud-signed-in = Connecté
icloud-in-evidence = iCloud Drive et Photos iCloud apparaissent dans la barre latérale d'Evidence.
icloud-offline = Pas de connexion à Internet. iCloud revient dès que le réseau est là.
icloud-session-ended = La session a expiré. Ton mot de passe suffit pour la reprendre : pas besoin de code.
icloud-sign-out = Se déconnecter
icloud-sign-out-ask = Se déconnecter supprime la session et les fichiers iCloud gardés sur cet ordinateur. Tes fichiers restent dans iCloud.
icloud-retry = Réessayer
icloud-not-running = Le service iCloud n'a pas pu démarrer.
icloud-starting = Démarrage du service iCloud…
icloud-not-kept = Le trousseau est verrouillé : la connexion durera jusqu'à la fin de cette session seulement.
icloud-error-wrong-password = L'identifiant Apple ou le mot de passe est incorrect.
icloud-error-wrong-code = Ce code n'est pas le bon. Vérifie-le ou demandes-en un autre.
icloud-error-code-expired = Ce code a expiré. Demandes-en un nouveau.
icloud-error-too-many-attempts = Trop d'essais. Attends quelques minutes avant de réessayer.
icloud-error-locked = Ce compte Apple est verrouillé pour des raisons de sécurité. Déverrouille-le sur iforgot.apple.com, puis reconnecte-toi.
icloud-error-security-key = Ce compte demande une clé de sécurité, que SherlockOS ne sait pas encore utiliser.
icloud-error-refused = Apple refuse la connexion pour le moment. Réessaie dans 15 minutes.
icloud-error-offline = Pas de connexion à Internet.
icloud-error-terms = Apple demande d'accepter de nouvelles conditions. Ouvre icloud.com dans un navigateur, accepte-les, puis touche « Réessayer ».
icloud-error-web-access-off = L'accès aux données iCloud sur le Web est désactivé. Active-le sur ton iPhone (Réglages › ton nom › iCloud › Accéder aux données iCloud sur le Web), puis touche « Réessayer ».
icloud-error-adp = La Protection avancée des données est activée sur ce compte : iCloud Drive et Photos iCloud ne s'ouvrent ici qu'une fois l'accès approuvé sur un de tes appareils Apple.
icloud-error-adp-denied = La demande n'a pas été approuvée. Redemande-la, puis touche « Autoriser » sur ton iPhone dans les cinq minutes.
icloud-error-adp-expired = L'approbation donnée sur ton iPhone a expiré : iCloud Drive et Photos iCloud attendent une nouvelle approbation.
icloud-approve = Demander l'approbation sur l'iPhone
icloud-approving = Approuve la demande sur ton iPhone…
icloud-approving-note = Une demande d'accès aux données iCloud s'affiche sur ton iPhone et tes autres appareils Apple. Déverrouille-en un et touche « Autoriser » : SherlockOS attend ta réponse pendant cinq minutes.
icloud-adp-off = Autre solution : désactiver la Protection avancée des données sur ton iPhone (Réglages › ton nom › iCloud › Protection avancée des données), puis toucher « Réessayer ». L'accès aux données iCloud sur le Web doit rester activé dans les deux cas.
icloud-error-not-signing-in = La connexion a été interrompue. Recommence-la.
icloud-error-unexpected = iCloud a répondu de façon inattendue. Réessaie plus tard.

# Control Room › Appareils Apple › « Compte Apple » › « Calendriers et contacts » (lot IC-11).
icloud-calendars = Calendriers et contacts
icloud-calendars-words = calendrier calendriers agenda événements rendez-vous contacts caldav carddav mot de passe pour app
icloud-calendars-about = Apple n'ouvre tes calendriers et tes contacts qu'avec un mot de passe pour app : crée-le sur ton compte Apple, puis colle-le ici. Ton mot de passe Apple ne sert pas ici.
icloud-calendars-create = Créer un mot de passe pour app
icloud-calendars-field = Mot de passe pour app (xxxx-xxxx-xxxx-xxxx)
icloud-calendars-connect = Connecter
icloud-calendars-connecting = Connexion aux calendriers…
icloud-calendars-count = { $count ->
    [0] Connecté, aucun calendrier
    [one] Connecté, 1 calendrier
   *[other] Connecté, { $count } calendriers
}
icloud-contacts-count = { $count ->
    [one] 1 contact
   *[other] { $count } contacts
}
icloud-calendars-ready = Tes événements apparaissent sous le calendrier de la barre, tes contacts dans le lanceur, en lecture seule. Le mot de passe pour app est gardé dans le trousseau.
icloud-calendars-offline = Pas de connexion à Internet : la barre montre les événements gardés sur cet ordinateur.
icloud-calendars-disconnect = Déconnecter
icloud-calendars-error-wrong-password = Apple n'accepte pas ce mot de passe pour app. Vérifie-le ou crées-en un nouveau.
icloud-calendars-error-revoked = Ce mot de passe pour app a été révoqué. Crées-en un nouveau, puis colle-le ici.

# Photos iCloud (lot IC-09): the folders of the mount, what Evidence says of the library.
icloud-photos-library = Photothèque
icloud-photos-favorites = Favoris
icloud-photos-videos = Vidéos
icloud-photos-live = Live Photos
icloud-photos-screenshots = Captures d'écran
icloud-photos-panoramas = Panoramas
icloud-photos-slow-motion = Ralentis
icloud-photos-time-lapse = Accélérés
icloud-photos-bursts = Rafales
icloud-photos-albums = Albums
icloud-photos-undated = Sans date
icloud-photos-month = { $month ->
    [1] janvier
    [2] février
    [3] mars
    [4] avril
    [5] mai
    [6] juin
    [7] juillet
    [8] août
    [9] septembre
    [10] octobre
    [11] novembre
   *[12] décembre
}
icloud-error-indexing = iCloud prépare encore ta photothèque. Tes photos apparaîtront ici dès qu'elle sera prête, sans rien à faire.
