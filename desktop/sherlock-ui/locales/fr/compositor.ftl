# Texts of the compositor (lot I-04): screenshots, the warning before the lock, Super + P,
# on-screen display, light mode. French is the reference language:
# the user is addressed as « tu ».

## Warning before the lock, and what logind shows
compositor-locking-in = Verrouillage dans { $seconds } s
compositor-keep-awake-who = SherlockOS
compositor-keep-awake-fullscreen = Une vidéo ou un jeu en plein écran
compositor-keep-awake-presentation = Une présentation en cours

## Super + P
compositor-projection-title = Projeter
compositor-projection-laptop = Écran de l'ordinateur seulement
compositor-projection-duplicate = Dupliquer
compositor-projection-extend = Étendre
compositor-projection-second = Écran externe seulement
compositor-projection-dnd-on = Ne pas déranger pendant la projection : oui (Espace)
compositor-projection-dnd-off = Ne pas déranger pendant la projection : non (Espace)
compositor-plugged = Écran { $name } branché — { $choice }
compositor-plugged-change = Changer

## On-screen display
compositor-microphone-on = Micro activé
compositor-microphone-off = Micro coupé
compositor-caps-lock-on = Verr. Maj activé
compositor-caps-lock-off = Verr. Maj désactivé
compositor-num-lock-on = Verr. Num activé
compositor-num-lock-off = Verr. Num désactivé
compositor-scroll-lock-on = Arrêt défil activé
compositor-scroll-lock-off = Arrêt défil désactivé

## Screenshots
compositor-screenshot-pictures-folder = Images
compositor-screenshot-folder = Captures d'écran
compositor-screenshot-app = Capture d'écran
compositor-screenshot-saved = Capture d'écran enregistrée
compositor-screenshot-saved-copied = { $file }, copiée dans le presse-papiers
compositor-screenshot-file = Capture d'écran du { $date } à { $time }.png
compositor-screenshot-file-copy = Capture d'écran du { $date } à { $time } ({ $copy }).png
compositor-screenshot-copied = Capture d'écran copiée
compositor-screenshot-copied-body = La capture est dans le presse-papiers.
compositor-screenshot-area = Zone
compositor-screenshot-window = Fenêtre
compositor-screenshot-screen = Écran entier
compositor-screenshot-timer-off = Désactivé
compositor-screenshot-timer-three = 3 s
compositor-screenshot-timer-ten = 10 s
compositor-screenshot-desktop-folder = Bureau
compositor-screenshot-documents-folder = Documents
compositor-screenshot-timer = Minuteur
compositor-screenshot-options = Options
compositor-screenshot-cancel = Annuler
compositor-screenshot-capture = Capturer
compositor-screenshot-save-in = Enregistrer dans
compositor-screenshot-show-cursor = Montrer le curseur
compositor-screenshot-keys = Entrée pour enregistrer, Ctrl + C pour copier

## Light mode
compositor-light-app = Réglages
compositor-light-title = Effets visuels réduits
compositor-light-body = Les animations et la transparence sont réduites pour fluidifier l'ordinateur. Tu peux les rétablir dans Réglages › Accessibilité.
compositor-light-open = Ouvrir l'Accessibilité

## Super + G with windows open on the desktop (lot J-48)
compositor-game-mode-app = Mode jeu
compositor-game-mode-title = Passer en mode jeu ?
compositor-game-mode-body = { $count ->
    [one] Ta fenêtre ouverte va se fermer.
   *[other] Tes { $count } fenêtres ouvertes vont se fermer.
} Ce qui n'est pas enregistré sera perdu. Appuie de nouveau sur Super + G pour confirmer.
compositor-game-mode-go = Passer en mode jeu

## A window that stopped answering (lot UX-16b)
compositor-unresponsive-title = « { $name } » ne répond pas
compositor-unresponsive-title-unnamed = Cette fenêtre ne répond pas
compositor-unresponsive-body = Tu peux attendre qu'elle réponde, ou la forcer à quitter : ce qui n'est pas enregistré sera perdu.
compositor-unresponsive-wait = Attendre
compositor-unresponsive-force-quit = Forcer à quitter
