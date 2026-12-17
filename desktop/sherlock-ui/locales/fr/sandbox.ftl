# The texts of the sandboxes' engine and of its command, sherlockos-sandbox (lot L-17,
# ADR 0069, docs/sandboxes.md). French is the reference: « tu ».

sandbox-isolation-microvm = microVM
sandbox-isolation-container = conteneur
sandbox-ready-microvm = Les bacs à sable sont des microVM : chacun a son propre noyau.
sandbox-fallback-nokvm = Isolation réduite. Cet ordinateur n'offre pas KVM, le bac à sable partage donc le noyau du système.
sandbox-fallback-nokrun = Isolation réduite. krun n'est pas installé, le bac à sable partage donc le noyau du système. Réinstalle le module Développement dans Control Room.
sandbox-fallback-krunfailed = Isolation réduite. Les microVM ne démarrent pas sur cet ordinateur, le bac à sable partage donc le noyau du système.
sandbox-probe-kernel = La microVM d'essai n'a pas trouvé son noyau : libkrunfw ne va pas avec libkrun. Mets à jour le système dans Control Room, qui installe la paire prévue, puis vérifie avec « sherlockos-sandbox status --again ».
sandbox-probe-silent = La microVM d'essai a démarré, mais elle n'a jamais répondu sur son réseau. Mets à jour le système dans Control Room, puis vérifie avec « sherlockos-sandbox status --again ».
sandbox-probe-exited = La microVM d'essai s'est arrêtée en démarrant. Elle a écrit : « { $message } »
sandbox-probe-exited-silent = La microVM d'essai s'est arrêtée en démarrant, sans rien écrire.
sandbox-probe-refused = Podman a refusé la microVM d'essai : { $message }
sandbox-kvm-closed = Pour une vraie machine virtuelle : /dev/kvm existe mais ton compte ne peut pas l'ouvrir. Ajoute ton compte au groupe kvm, puis rouvre ta session.
sandbox-kvm-firmware = Pour une vraie machine virtuelle : le processeur sait virtualiser, mais la virtualisation est coupée. Active Intel VT-x (ou AMD SVM) dans les réglages UEFI de l'ordinateur, souvent sous « Advanced » ou « CPU Configuration », puis redémarre.
sandbox-kvm-nocpu = Pour une vraie machine virtuelle : le processeur ne propose pas la virtualisation. Si l'ordinateur le permet, active Intel VT-x (ou AMD SVM) dans ses réglages UEFI, puis redémarre. Si SherlockOS tourne lui-même dans une machine virtuelle, active-y la virtualisation imbriquée.
sandbox-no-podman = Podman n'est pas installé. Ajoute le module Développement dans Control Room, page Modules.
sandbox-no-guest = Le programme des bacs à sable manque. Réinstalle le module Développement dans Control Room.
sandbox-no-subuid = Ton compte n'a pas de plage d'identifiants subordonnés, et Podman en a besoin pour tourner sans root. Un administrateur peut l'ajouter avec « sudo usermod --add-subuids 100000-165535 --add-subgids 100000-165535 { $user } ».
sandbox-not-found = Aucun bac à sable ne s'appelle « { $name } ».
sandbox-exists = Un bac à sable s'appelle déjà « { $name } ». Choisis un autre nom.
sandbox-invalid-name = Le nom d'un bac à sable a de 1 à 32 lettres minuscules, chiffres et tirets, et commence par une lettre.
sandbox-invalid-image = Ce nom d'image n'est pas valide. Écris-le comme Docker, par exemple « docker.io/library/debian:stable-slim ».
sandbox-invalid-cpus = Un bac à sable a de 1 à 16 processeurs.
sandbox-invalid-memory = Un bac à sable a de 256 Mio à 64 Gio de mémoire.
sandbox-invalid-disk = Un bac à sable a de 1 à 1 024 Gio de disque.
sandbox-invalid-ports = Les ports vont de 1 à 65 535, 16 au plus, sans doublon ni le port 7070.
sandbox-invalid-domains = La liste autorisée contient de 1 à 64 noms de domaine valides.
sandbox-invalid-variables = Chaque variable s'écrit NOM=valeur, sur une ligne : un nom de lettres, chiffres et _, sans les variables du proxy ni de la clé du bac à sable, 64 au plus.
sandbox-invalid-command = La commande de démarrage tient sur une ligne, de 4096 caractères au plus.
sandbox-folder-missing = Ce dossier n'existe pas.
sandbox-folder-home = Ton dossier personnel n'est jamais partagé en entier. Choisis le dossier d'un projet.
sandbox-folder-secrets = Ce dossier contient des secrets ({ $place }). Choisis le dossier d'un projet.
sandbox-folder-system = Un dossier du système n'est jamais partagé. Choisis le dossier d'un projet.
sandbox-folder-link = { $path } est devenu un lien depuis que le dossier a été donné : un lien n'est jamais suivi. Redonne le dossier lui-même.
sandbox-not-running = Ce bac à sable n'est pas en marche. Démarre-le d'abord.
sandbox-podman-refused = Podman a refusé. { $message }
sandbox-podman-timeout = Podman n'a pas répondu à temps. Réessaie dans un instant.
sandbox-guest-silent = Le bac à sable a démarré, mais il ne répond pas. Arrête-le, puis redémarre-le ; si ça recommence, lance « sherlockos-sandbox status --again ».
sandbox-exited = La machine virtuelle s'est arrêtée en démarrant. Elle a écrit : « { $message } »
sandbox-exited-silent = La machine virtuelle s'est arrêtée en démarrant, sans rien écrire. Lance « sherlockos-sandbox status --again » : il vérifie que les microVM démarrent sur cet ordinateur.
sandbox-exited-cause = La machine virtuelle s'est arrêtée en démarrant. { $cause } Elle a écrit : « { $message } »
sandbox-guest-silent-cause = Le bac à sable ne répond pas. { $cause }
sandbox-not-frozen = Ce bac à sable n'est pas figé : il n'y a rien à reprendre.
sandbox-cause-kernel = Le noyau des microVM (libkrunfw) manque ou ne va pas avec libkrun : mets à jour le système dans Control Room.
sandbox-cause-command = Sa commande de démarrage n'existe pas dans l'image : corrige-la dans « Réglages ».
sandbox-cause-memory = L'ordinateur n'a pas assez de mémoire libre pour lui : réduis sa mémoire dans « Réglages » ou ferme des applications.
sandbox-cause-kvm = Il n'a pas pu ouvrir /dev/kvm : lance « sherlockos-sandbox status --again ».
sandbox-cause-disk = Le disque de l'ordinateur est plein : libère de la place, puis réessaie.
sandbox-cause-port = Un de ses ports est déjà pris sur cet ordinateur : change-le dans « Réglages ».
sandbox-cause-mounts = Il n'a pas pu garder le .git de son dossier en lecture seule, et a préféré ne pas démarrer.
sandbox-io = Impossible de lire ou d'écrire un fichier. { $message }
sandbox-exported = Bac à sable « { $name } » exporté dans { $file }.
sandbox-not-export = Ce fichier n'est pas un bac à sable exporté.

# The command's steps and answers.
sandbox-step-pulling = Téléchargement de l'image…
sandbox-step-pulling-percent = Téléchargement de l'image… { $percent } %
sandbox-step-network = Préparation du réseau…
sandbox-step-creating = Création…
sandbox-step-starting = Démarrage de la machine virtuelle…
sandbox-prepared-none = Les images des modèles sont déjà prêtes.
sandbox-preparing = Préparation du modèle « { $preset } »…
sandbox-made = Bac à sable « { $name } » prêt ({ $isolation }).
sandbox-stopped = Bac à sable « { $name } » arrêté.
sandbox-thrown = Bac à sable « { $name } » supprimé.
sandbox-started = Bac à sable « { $name } » démarré.
sandbox-frozen = Bac à sable « { $name } » figé.
sandbox-thawed = Bac à sable « { $name } » repris.
sandbox-snapshot-taken = Instantané { $tag } pris.
sandbox-restored = Bac à sable « { $name } » restauré depuis { $tag }.
sandbox-open-hint = Le fichier est dans /suspect, le réseau est coupé. Tape exit ou ferme ce terminal pour tout effacer.
sandbox-quick-hint = Ce bac à sable est jetable. Tape exit ou ferme ce terminal pour l'effacer.
sandbox-copied = Fichier copié dans { $path }.
sandbox-none = Aucun bac à sable. Crée-en un avec « sherlockos-sandbox create <nom> ».
sandbox-no-snapshot = Aucun instantané.
sandbox-no-port = Aucun port publié.
sandbox-column-name = NOM
sandbox-column-state = ÉTAT
sandbox-column-isolation = ISOLATION
sandbox-column-network = RÉSEAU
sandbox-column-image = IMAGE
sandbox-state-running = en marche
sandbox-state-frozen = figé
sandbox-state-stopped = arrêté
sandbox-state-created = créé
sandbox-state-other = autre
sandbox-network-cut = coupé
sandbox-network-open = ouvert
sandbox-network-allow = { $count ->
    [one] liste autorisée (1 domaine)
   *[other] liste autorisée ({ $count } domaines)
}
sandbox-disk-full = Le disque de « { $name } » a dépassé sa limite. Il a été arrêté.
sandbox-usage = Utilisation : sherlockos-sandbox <commande> …
    status                      Ce que les bacs à sable offrent sur cet ordinateur
    ls                          Les bacs à sable
    presets                     Les modèles prêts à l'emploi
    prepare [--all | <modèle>…]  Télécharge d'avance les images des modèles
    create <nom> [options]      Crée un bac à sable et le démarre
        --preset <id>  --image <image>  --cpus <n>  --memory <Mio>  --disk <Gio>
        --network cut|open|<domaine>,<domaine>…  --folder <dossier>[:rw]
        --port <port>…  --persistent  --image-command
    run <nom> -- <commande>…    Lance une commande et rend son code
    shell <nom> [-- <commande>…]  Ouvre un terminal dans le bac à sable
    start|stop|freeze|thaw|rm <nom>
    snapshot <nom> [note]   snapshots <nom>   restore <nom> <instantané>
    clone <nom> <nouveau nom> [instantané]
    export <nom> <fichier>      Exporte le bac à sable dans un fichier
    import <fichier>            Refait un bac à sable exporté
    open <fichier>              Examine un fichier dans un bac à sable jetable
    quick <modèle>              Un bac à sable jetable du modèle, effacé à la sortie
    copy <nom> <fichier>        Copie un fichier dans /suspect
    ports <nom>                 Les ports publiés et leur adresse

# The presets (« Nouveau bac à sable »).
sandbox-preset-linux = Linux vierge
sandbox-preset-linux-line = Debian, réseau coupé, supprimé à la fermeture.
sandbox-preset-python = Python
sandbox-preset-python-line = Python 3 et PyPI, ton projet monté.
sandbox-preset-node = Node
sandbox-preset-node-line = Node.js 22, npm et GitHub, le port 3000 publié.
sandbox-preset-rust = Rust
sandbox-preset-rust-line = Rust stable, crates.io et GitHub, ton projet monté.
sandbox-preset-go = Go
sandbox-preset-go-line = Go et son proxy de modules, ton projet monté, le port 8080 publié.
sandbox-preset-agent = Agent IA
sandbox-preset-agent-line = Claude Code, Codex et les autres, ton projet monté en écriture, seuls leurs services joignables.
sandbox-preset-browser = Navigateur jetable
sandbox-preset-browser-line = Firefox dans une machine virtuelle, affiché dans une page, supprimé à la fermeture.
sandbox-preset-suspect = Tester un fichier suspect
sandbox-preset-suspect-line = Le fichier copié dans une machine virtuelle sans réseau, supprimée à la fermeture.

# A model built from a Dockerfile (lot L-36).
sandbox-build-no-file = Ce fichier n'est pas un Dockerfile lisible. Choisis le fichier Dockerfile d'un projet.
sandbox-build-parse = Ligne { $line } du Dockerfile : { $what }. Corrige-la, puis recommence.
sandbox-build-base = L'image de départ { $image } est introuvable, ou son registre demande une connexion. Vérifie la ligne FROM.
sandbox-build-base-unnamed = L'image de départ est introuvable, ou son registre demande une connexion. Vérifie la ligne FROM.
sandbox-build-network = Pas de réseau pour télécharger l'image de départ ou les paquets. Vérifie la connexion, puis recommence.
sandbox-build-copy = Le fichier { $file } à copier n'est pas dans le dossier du Dockerfile.
sandbox-build-step = L'étape { $step } a échoué (code { $code }) : { $instruction }. Ses dernières lignes :
sandbox-build-step-stopped = L'étape { $step } a été arrêtée : { $instruction }. Ses dernières lignes :
sandbox-build-disk = Le disque est plein : libère de la place, puis recommence.
sandbox-build-other = La construction a échoué : { $message }
sandbox-build-at = Étape { $step } sur { $total } : { $instruction }
