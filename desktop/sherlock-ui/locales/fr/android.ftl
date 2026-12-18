# Android phones through KDE Connect (ADR 0079): the service's notifications and the names it
# gives the keyring's items.

# The pairing asked by a phone (lot AN-03): a notification with its eight characters.
android-pair-asked = « { $name } » veut s'associer
android-pair-asked-body = Vérifie que le téléphone affiche le même code : { $key }
android-pair-accept = Associer
android-pair-refuse = Refuser
# The keyring's items, as Seahorse or KeePassXC lists them.
android-keyring-own = SherlockOS : clé de cet ordinateur pour KDE Connect
android-keyring-phone = SherlockOS : téléphone Android « { $name } »

# Files with the phone (lot AN-10): what it shares, what is sent to it. The phone's name is the
# notification's application.
android-receiving = Réception d'un fichier…
android-file-received = Fichier reçu
android-text-received = Texte reçu
android-link-received = Lien reçu
android-open-link = Ouvrir le lien
android-show = Afficher dans Evidence
android-receive-failed = Fichier non reçu
android-receive-failed-body = « { $file } » n'est pas arrivé en entier. Envoie-le de nouveau depuis le téléphone.
android-sending = Envoi à « { $name } »…
android-sent = Envoyé à « { $name } »
android-send-failed = Envoi à « { $name } » impossible
android-send-failed-body = Le téléphone n'a pas répondu. Vérifie qu'il est sur le même Wi-Fi et que KDE Connect y est ouvert, puis réessaie.
android-files = { $count ->
    [one] { $count } fichier
   *[other] { $count } fichiers
}
# The name of a file the phone sent without one.
android-file = fichier
# An MMS without text, in the list of conversations of « Téléphone » (lot AN-08).
android-sms-photo = Photo
android-sms-video = Vidéo
android-sms-audio = Audio
android-sms-attachment = Pièce jointe
# A call of the Android phone that rings (lot AN-09): its notification, under the caller's name.
android-call-ringing = Appel entrant sur « { $phone } »
android-call-silence = Couper la sonnerie
android-call-silenced = Sonnerie coupée
# The top of phone-commands.conf, made when the phone asks to add a command: each line becomes
# a comment.
android-commands-file =
    Les commandes que ton téléphone peut lancer sur cet ordinateur depuis KDE Connect.
    Une par ligne : le nom que le téléphone affiche = la commande.
    Pour essayer, enlève le # au début de la ligne suivante, puis enregistre.
android-commands-example = Verrouiller l'écran
