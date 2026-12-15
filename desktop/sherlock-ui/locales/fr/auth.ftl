# The texts of the password sheet (lot UX-01): polkit's questions in the desktop session.

auth-title = Mot de passe demandé
auth-needed = Ton mot de passe est nécessaire pour continuer.
auth-needed-by = { $app } a besoin de ton mot de passe.
auth-account = Pour le compte : { $user }
auth-password = Mot de passe
auth-show = Afficher le mot de passe
auth-hide = Masquer le mot de passe
auth-cancel = Annuler
auth-allow = Autoriser
auth-details = Détails
# The line under the field.
auth-wrong = Mot de passe incorrect. Réessaie.
auth-checking = Vérification…
auth-fingerprint = Ou pose ton doigt sur le lecteur d'empreintes.
auth-fingerprint-failed = Empreinte non reconnue. Saisis ton mot de passe.
auth-allowed = Autorisé.
# The details.
auth-detail-action = Action
auth-detail-command = Commande
auth-detail-unit = Service
auth-detail-message = Message du système
# What is asked, in one plain sentence: the title of the sheet.
auth-action-update-settings = Changer les réglages des mises à jour automatiques
auth-action-drivers = Installer les pilotes de ton ordinateur
auth-action-charge-limit = Limiter la charge de la batterie
auth-action-login-screens = Garder la disposition des écrans pour l'écran de connexion
auth-action-login-numlock = Garder le verrouillage numérique pour l'écran de connexion
auth-action-secure-boot = Changer la façon dont cet ordinateur démarre
auth-action-wifi-password = Afficher le mot de passe d'un réseau Wi-Fi
auth-action-run = Lancer une commande en tant qu'administrateur
auth-action-units = Gérer les services du système
auth-action-unit-files = Activer ou désactiver un service du système
auth-action-unit-start = Démarrer le service { $unit }
auth-action-unit-stop = Arrêter le service { $unit }
auth-action-unit-restart = Redémarrer le service { $unit }
auth-action-unit-reload = Recharger le service { $unit }
auth-action-update = Mettre à jour le système
auth-action-app-add = Installer une application
auth-action-app-remove = Retirer une application
auth-action-module-add = Installer un module
auth-action-module-remove = Retirer un module
auth-action-mount = Ouvrir un disque
auth-action-unlock = Déverrouiller un disque chiffré
auth-action-eject = Éjecter un disque
auth-action-disk = Modifier un disque
auth-action-network-all = Changer les réglages du réseau pour tous les comptes
auth-action-network = Changer les réglages du réseau
auth-action-accounts = Gérer les comptes de cet ordinateur
auth-action-account = Changer les informations d'un compte
auth-action-time = Changer la date et l'heure
auth-action-hostname = Changer le nom de cet ordinateur
auth-action-locale = Changer la langue ou le clavier du système
auth-action-power = Éteindre ou redémarrer alors que d'autres comptes sont connectés
auth-action-software = Installer, mettre à jour ou retirer des applications
auth-action-firmware = Mettre à jour le firmware
auth-action-thunderbolt = Autoriser un appareil Thunderbolt
auth-action-printers = Changer les réglages d'impression
auth-action-fingerprints = Gérer les empreintes digitales
# The questions of NetworkManager (lot UX-05): the password of a VPN or of a wired network.
auth-network-enterprise = Mot de passe du réseau d'entreprise
auth-network-vpn = Mot de passe du VPN
auth-network-other = Mot de passe de la connexion
auth-network-needed-enterprise = Le réseau « { $name } » demande le mot de passe de ton compte.
auth-network-needed-vpn = Le VPN « { $name } » demande son mot de passe pour se connecter.
auth-network-needed-other = La connexion « { $name } » demande son mot de passe.
auth-network-needed-secret = « { $name } » demande : { $secret }
auth-network-connect = Se connecter
auth-network-wrong = Le mot de passe a été refusé. Réessaie.
auth-network-detail-connection = Connexion
auth-network-detail-secret = Secret demandé
# The questions of the Bluetooth agent (lot UX-06): a device that asks to pair, a service.
auth-bluetooth-pair = Appairage Bluetooth
auth-bluetooth-service = Connexion Bluetooth
auth-bluetooth-needed-confirm = « { $name } » demande à s'appairer. Vérifie qu'il affiche le même code.
auth-bluetooth-needed-type = « { $name } » demande à s'appairer. Saisis ce code sur l'appareil, puis confirme.
auth-bluetooth-needed-show = Pour appairer « { $name } », saisis ce code sur l'appareil, puis appuie sur Entrée.
auth-bluetooth-service-audio = « { $name } » demande à se connecter pour le son.
auth-bluetooth-service-input = « { $name } » demande à se connecter comme clavier ou souris.
auth-bluetooth-service-files = « { $name } » demande à échanger des fichiers.
auth-bluetooth-service-network = « { $name } » demande à partager une connexion réseau.
auth-bluetooth-service-phone = « { $name } » demande l'accès aux contacts et aux messages.
auth-bluetooth-service-other = « { $name } » demande à utiliser un service Bluetooth.
auth-bluetooth-caution = N'accepte que si cette demande vient de toi.
auth-bluetooth-confirm = Confirmer
auth-bluetooth-refuse = Refuser
auth-bluetooth-close = Fermer
auth-bluetooth-detail-device = Appareil
auth-bluetooth-detail-address = Adresse
auth-bluetooth-detail-service = Service

## The keyring's prompter (lot UX-04): what the keyring and GnuPG ask. The title and the
## sentence are the caller's; these fill what it leaves empty.
auth-keyring-title = Mot de passe demandé
auth-keyring-title-new = Nouveau mot de passe
auth-keyring-title-confirm = Confirmation demandée
auth-keyring-needed = Un programme de la session attend ta réponse.
auth-keyring-needed-by = « { $program } » attend ta réponse.
auth-keyring-field-new = Nouveau mot de passe
auth-keyring-field-again = Encore une fois
auth-keyring-different = Les deux mots de passe ne sont pas les mêmes.
auth-keyring-wrong = Le mot de passe a été refusé. Réessaie.
auth-keyring-unlock = Déverrouiller
auth-keyring-continue = Continuer
auth-keyring-detail-caller = Demandé par
auth-keyring-detail-title = Sujet
