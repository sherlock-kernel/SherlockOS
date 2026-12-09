# « Rendre compatible » (lot J-30): why a game fails under Proton, and the fixes Sherlock offers.
# French is the reference: « tu ».

games-compat-cause-no-log = Il n'y a pas de journal Proton. La cause de l'échec n'est pas connue.
games-compat-cause-vc-runtime = Il manque les bibliothèques Visual C++ de Microsoft.
games-compat-cause-dotnet = Il manque .NET Framework.
games-compat-cause-d3dcompiler = Il manque un composant graphique de DirectX (d3dcompiler_47).
games-compat-cause-dxvk = La couche de traduction graphique (DXVK) n'arrive pas à utiliser la carte graphique.
games-compat-cause-vkd3d = La couche de traduction DirectX 12 (VKD3D) échoue.
games-compat-cause-vulkan-loader = Vulkan n'est pas installé sur le système.
games-compat-cause-wrong-gpu = Le jeu utilise la puce graphique intégrée au lieu de la carte graphique dédiée.
games-compat-cause-anticheat-runtime = L'anti-triche du jeu a besoin d'un module de Steam qui n'est pas installé.
games-compat-cause-anticheat-blocked = L'anti-triche de ce jeu n'accepte pas Linux. Le contourner mettrait ton compte en danger.
games-compat-cause-broken-prefix = Le dossier Windows du jeu (son préfixe Proton) est endommagé.
games-compat-cause-documents-link = Les Documents du jeu ne sont pas reliés à ton dossier Documents.
games-compat-cause-shader-cache = Le cache graphique du jeu est très gros ou endommagé.
games-compat-cause-crash = Le jeu s'arrête de façon inattendue.

games-compat-fix-tool = Essayer une autre version de Proton
games-compat-fix-runtime = Installer le module anti-triche de Steam
games-compat-fix-options-wined3d = Changer de couche graphique (WineD3D)
games-compat-fix-options-no-sync = Désactiver la synchronisation optimisée
games-compat-fix-options-dx11 = Lancer le jeu en DirectX 11
games-compat-fix-options-offload = Lancer le jeu sur la carte graphique dédiée
games-compat-fix-options-log = Écrire le journal Proton au prochain lancement
games-compat-fix-options-restore = Rétablir les options de lancement précédentes
games-compat-fix-redist-vcrun2022 = Installer Visual C++ dans le dossier Windows du jeu
games-compat-fix-redist-dotnet48 = Installer .NET Framework 4.8 dans le dossier Windows du jeu
games-compat-fix-redist-d3dcompiler-47 = Installer d3dcompiler_47 dans le dossier Windows du jeu
games-compat-fix-protontricks = Installer protontricks
games-compat-fix-shader-cache = Mettre le cache graphique de côté
games-compat-fix-prefix = Recréer le dossier Windows du jeu
games-compat-fix-documents = Relier les Documents du jeu à ton dossier Documents

games-compat-verdict-fixable = Des correctifs peuvent aider. Rien ne change sans ton accord.
games-compat-verdict-outside = Le problème vient du système, pas du jeu.
games-compat-verdict-blocked = Ce jeu ne peut pas tourner sous Linux à cause de son anti-triche.
games-compat-verdict-unknown = Je ne trouve aucune cause connue.
