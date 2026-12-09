# Design de l'OS : planches et images

Ce dossier va dans `docs/design/` du dépôt. Il sert de référence visuelle aux agents. Ne le modifie pas.

## Planches

`planches/` contient les écrans du design, un fichier HTML par écran : les quinze du bureau et de l'installeur ci-dessous, et les seize du mode jeu plus bas. Les styles sont écrits en ligne dans chaque balise : on y lit les couleurs, les tailles, les rayons et les espacements exacts.

Ces fichiers viennent d'un outil de design. Ils ne s'ouvrent pas tels quels dans un navigateur : la ligne `<script src="./support.js">` et les balises `<x-dc>`, `<dc-import>` et `<sc-if>` appartiennent à cet outil. Lis-les comme une spécification, pas comme du code à reprendre.

| Fichier | Écran |
| --- | --- |
| `Main.dc.html` | Bureau : barre du haut, éditeur, Conteneurs, panneau Sherlock, dock |
| `Dock.dc.html` | Dock, avec le calcul du grossissement dans le script en bas du fichier |
| `Sherlock.dc.html` | Sherlock, l'agent : demande, plan, fenêtre des accords, journal |
| `Labo.dc.html` | Labo : bacs à sable, outils, modèles de projet |
| `Fichiers.dc.html` | Fichiers : liste, aperçu, menu du clic droit et sous-menu |
| `Terminal.dc.html` | Terminal : invite à segments, blocs, aide de Sherlock, recettes |
| `Reglages.dc.html` | Réglages : page Jeu et carte graphique |
| `Menus.dc.html` | Menu Sherlock, menu Fenêtre, clic droit sur le bureau et dans le dock |
| `Panneaux.dc.html` | Lanceur, centre de notifications, réglages rapides |
| `Connexion.dc.html` | Écran de connexion |
| `MenuBoot.dc.html` | Menu de démarrage GRUB |
| `Demarrage.dc.html` | Écran de démarrage |
| `InstalleurDisque.dc.html` | Installeur, étape 2 : disque |
| `InstalleurProfil.dc.html` | Installeur, étape 4 : profil |
| `InstalleurInstallation.dc.html` | Installeur, étape 6 : installation |

## Mode jeu : planches (lot Q-221, de référence depuis le lot J-54)

Les planches `Jeu<Écran>.dc.html` ci-dessous sont **la référence** de tout le mode jeu, décrit dans `game-mode-ux.md`. Elles remplacent l'ancienne planche unique `Jeu.dc.html` et `JeuClair.dc.html`, retirées au lot J-54. Chaque état d'une planche construit par l'interface a sa capture de référence (`desktop/visual-check/references/games-*.png`, en sombre à 1920 × 1080 et en clair à 1280 × 720) : la liste par écran est dans `docs/games.md`, section « The interface ». Elles sont écrites par `game-mode/boards.py`, à la taille de référence (1440 × 900), en sombre ici et en clair dans `planches-clair/` (suffixe `Clair`). `game-mode/renders/` en donne des rendus à 1920 × 1080 (sombre) et à 1280 × 720 (clair).

| Fichier | Écran |
| --- | --- |
| `JeuAccueil.dc.html` | Accueil : reprendre, récents, favoris |
| `JeuBibliotheque.dc.html` | Bibliothèque : filtre, tri, états des jeux |
| `JeuRecherche.dc.html` | Recherche et clavier à l'écran |
| `JeuFiche.dc.html` | Fiche d'un jeu installé |
| `JeuFicheTelechargement.dc.html` | Fiche d'un jeu en téléchargement |
| `JeuOptions.dc.html` | Options d'un jeu |
| `JeuTelechargements.dc.html` | Téléchargements |
| `JeuLancement.dc.html` | Lancement : Steam attend une réponse |
| `JeuLancementEchec.dc.html` | Lancement échoué |
| `JeuAccesRapide.dc.html` | Accès rapide pendant un jeu |
| `JeuMenu.dc.html` | Menu et compte |
| `JeuManettes.dc.html` | Manettes |
| `JeuPremierDemarrage.dc.html` | Premier démarrage : connexion à Steam |
| `JeuPremierDemarrageManette.dc.html` | Premier démarrage : les boutons |
| `JeuSteamArrete.dc.html` | Steam s'est arrêté (modèle des écrans de message) |
| `JeuSherlock.dc.html` | Sherlock et les correctifs |

## Images de Sherlock

Dans les planches, les images sont appelées par une adresse `/_blob/<identifiant>`. Voici la correspondance avec les fichiers de `images/`.

| Adresse dans les planches | Fichier | Pose |
| --- | --- | --- |
| `/_blob/16a817327778fb99b1a30342b0a01682` | `images/sherlock-neutre.png` | Debout, écharpe verte |
| `/_blob/c2a7ff899d17e97f55b53460c95a8516` | `images/sherlock-loupe.png` | Avec sa loupe |
| `/_blob/f1ffff9bc58dac215d9dfcd8ae6adf75` | `images/sherlock-content.png` | Yeux fermés, content |
| `/_blob/5a8a7b7276da27a1a4cc419bd21d291a` | `images/sherlock-tete.png` | Tête seule, pour les icônes |

Ces images sont des découpes d'une planche du dépôt `dodolereporter/sherlock`. Elles servent aux maquettes. Dans l'OS, Sherlock est rendu en 3D à partir de `sherlock.glb`.

## Données d'exemple

Les noms de conteneurs, de fichiers, les heures et les textes des planches sont des exemples. Les mentions entre crochets, comme `[NOM DE L'OS]`, marquent une information qui n'existe pas encore.
