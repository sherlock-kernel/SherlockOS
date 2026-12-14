# Game mode: a UX design for the whole experience

Lot Q-221, refs #880. **A proposal, not yet approved by the author.** Nothing here is built.
It replaces the single board `planches/Jeu.dc.html` with one design for every screen of the game
mode, and ends with the plan to build it in pull requests of about 600 lines.

- The interface texts are in French, between « », with their no-break spaces. They follow
  `docs/writing-style.md` and the vocabulary of #885 (« Demander à Sherlock », « carte graphique
  dédiée », « puce graphique intégrée », « journal », « module Jeux »).
- The boards are `planches/Jeu<Screen>.dc.html` (dark) and `planches-clair/Jeu<Screen>Clair.dc.html`,
  at the reference size, 1440 × 900 at scale 1, like every other board. Renders at 1920 × 1080
  (dark) and 1280 × 720 (light) are in `game-mode/renders/`. `game-mode/boards.py` writes all of
  them from one description per screen.
- Every game, account and controller name in the boards is made up.

## 1. What is wrong today

The audit of 2026-12-05 (issues #862 to #881) lists the faults one by one. Seen as a product,
they come down to five things:

1. **No structure.** Five tabs of unequal weight (a home called « Bibliothèque », two filters,
   a settings page, a queue), a « Bureau » button that looks like « Retour » and ends the session,
   a person icon that replays the onboarding.
2. **Buttons that lie.** « A Lancer » opens a page, X and Start do the same thing, Y calls
   Sherlock on a game that has no journal, controller marks show without a controller.
3. **Claims nobody checked.** « Notifications coupées », « En pause », « Manette prête », a
   card switch that is a picture.
4. **Silence when something happens.** A failed launch, Steam asking a question, a sign-in that
   never ends, an error in small grey text.
5. **Steam hidden to the point of being a mystery.** The user does not know when Steam acts,
   waits or has stopped.

## 2. Principles

1. **The game first.** From a cold start, one press on A resumes the last game. Nothing stands
   between the user and « Jouer » that is not needed now.
2. **One place per thing, one way back.** Each function lives in one place. B always goes back
   one level and never destroys anything. The screen names where B leads.
3. **A button does what the screen says.** The hint bar is computed from the focused part. A hint
   that would do nothing is not shown.
4. **Say only what was read just now.** A state is read from the system at the time it is shown,
   or it is not shown. No constant sentence, no promise.
5. **Steam is named when it acts.** It installs, asks, signs in and updates through its own
   windows, shown inside our frame with a sentence of ours saying what to do. Its library window
   stays hidden.
6. **Controller first, keyboard and mouse complete.** Every action has a controller button, a
   key and a click. The hints follow the last input used.
7. **Something always answers.** Every wait has a text, an end and a way out. Every error is a
   sentence with an action, in a banner or on its own screen.
8. **Hold to destroy.** Uninstalling, quitting a running game and powering off are confirmed by
   holding A for 1.2 s (`games::HOLD`). Nothing else asks for confirmation.

## 3. Structure

Three sections at the top level, and no more. Everything else is a level below one of them or a
panel over them.

```
First start (once)  ─►  Accueil ◄─LB/RB─► Bibliothèque ◄─LB/RB─► Téléchargements
                          │                  │                       │
                          │ A on a game      │ A on a cover          │ A on a row
                          ▼                  ▼                       ▼
                        Fiche du jeu  ──A « Jouer »──►  Lancement  ──►  the game
                          │                               │ failure
                          │ X                             ▼
                          ▼                             Sherlock (sheet)
                        Options (panel)

Over anything:   Y  Rechercher (field + keyboard, results in Bibliothèque)
                 ≡  Menu (panel): compte Steam, Manettes, Carte graphique, Discord,
                    Ouvrir Steam, Revenir au bureau, Mettre en veille, Éteindre
                 ◉  Accès rapide (panel), also over a running game
Instead of all:  a message screen when Steam is missing, signed out, stopped or hung
```

| Section | What it is for | What it holds |
| --- | --- | --- |
| « Accueil » | Resume | The last game with « Jouer », then the shelves « Récents », « Favoris », and « Lanceurs » when a launcher other than Steam is installed |
| « Bibliothèque » | Find | Every game, with a filter (« Tous », « Installés », « Favoris »), a sort and the search results |
| « Téléchargements » | Follow | What downloads now, what waits, what finished since the session started. Its tab carries the count |

Where the rest lives:

| Thing | Place | Why there |
| --- | --- | --- |
| Search | The field of the header, Y, Ctrl + F or just typing. Results show in « Bibliothèque » | It is a way to find a game, so it is the library filtered. The text is cleared when the section is left |
| A game's actions and settings | Its page for the main action, the « Options » panel (X) for the rest | One panel, opened the same way from a cover, a tile, a download or the page |
| Accounts, controllers, default graphics card, Discord's install, Steam's own interface | The « Menu » panel (≡, or the round button at the top right) | Things set once, out of the way of the games |
| Leaving the mode, sleep, power off | « Menu », under « Ordinateur ». « Revenir au bureau » is also the last row of « Accès rapide » | Leaving ends the session's programs: it must not look like a back button |
| Sound, brightness, Wi-Fi, Bluetooth, frame limit, energy, capture, Discord, quit the game | « Accès rapide » (the guide button, Super + G), the same panel in the interface and over a game | Things adjusted while playing |
| Sherlock | Where a game failed: the failed-launch screen, the game's page after a failed launch, and « Demander à Sherlock » in « Options » | He is useful when there is a journal to read |

**Knowing where you are.** At the top level the header shows the three sections with the current
one in cream. One level down, the header is replaced by a back button that names its
destination (« ‹ Bibliothèque », « ‹ Accueil », « ‹ Téléchargements »): it is what B does. A
panel or a sheet dims what is under it and carries its own title and hints.

## 4. Input

### Controller

Buttons are read by their place (`pad.rs`), named here as on an Xbox controller. The marks drawn
follow the family of the controller used last (`sherlock_ui::games::Family`).

| Button | In the interface | In a panel or a sheet | In the on-screen keyboard | Over a running game |
| --- | --- | --- | --- | --- |
| Cross, left stick | Move the focus. Held: repeats after 400 ms, then every 120 ms (#882) | Same. Left and right change a slider or a choice | Move over the keys | Not read |
| A | Do what the focused part says | Choose. Held 1.2 s on a red row | « Taper » | Not read |
| B | Back one level. At the root of a section: back to its top; already there, nothing | Back one page of the panel, then close it | « Annuler » : closes it and clears the text | Not read |
| X | « Options » of the focused game. Nothing elsewhere | « Voir le journal » in Sherlock's sheet. Nothing elsewhere | « Effacer » | Not read |
| Y | « Rechercher » | Nothing | « Espace » | Not read |
| ≡ (Menu, Start) | « Menu » | Close | « Voir les résultats » | Not read |
| ⧉ (View, Select) | « Trier et filtrer » in « Bibliothèque ». Nothing elsewhere | Nothing | Nothing | Not read |
| LB, RB | Previous, next section. Top level only | Nothing | Nothing | Not read |
| LT, RT | One screen up, down in a grid or a list | Same in a long panel | Nothing | Not read |
| Right stick | Scroll without moving the focus | Scroll Sherlock's journal | Nothing | Not read |
| ◉ (guide) | Open or close « Accès rapide » | Close the panel, open « Accès rapide » | Close it, open « Accès rapide » | Open or close « Accès rapide » |
| Stick clicks | Nothing | Nothing | Nothing | Not read |

Changes from today: Y searches (it called Sherlock), Start opens the menu (it did what X and Y
did), View and the triggers are read (they were not), A on a cover says « Ouvrir » (it said
« Lancer »).

### Keyboard and mouse

| Key | Same as | Notes |
| --- | --- | --- |
| Arrows | Cross | |
| Entrée, Espace | A | Espace types a space while the search field holds the caret |
| Échap | B | |
| Retour arrière | B | Erases a character while searching |
| A letter or a digit, Ctrl + F | Y | Typing starts a search from anywhere at the top level. No on-screen keyboard |
| F2, the Menu key, right click on a game | X | |
| F10, click on the round button | ≡ | |
| F3 | ⧉ | |
| Tab, Maj + Tab | RB, LB | Today Page préc. and Page suiv. change tab: they become LT and RT |
| Page préc., Page suiv. | LT, RT | |
| Début, Fin | — | First and last item of the list |
| Super + G | ◉ | As today |

Mouse: every part that takes the focus is clickable, with hover and pressed states. The wheel
scrolls. Clicking the dimmed part of the screen closes a panel. A hover never moves the focus.

### Hints that follow the last input

The interface keeps the last input used: a controller of a family, the keyboard or the pointer.
Steam's virtual controller does not count beside a real one (#882).

- **Controller**: the hint bar draws that family's marks (A B X Y, ✕ ◯ □ △, Nintendo's swapped
  letters). The focus ring is shown. The on-screen keyboard opens for a text.
- **Keyboard**: the same hints with key caps (« Entrée », « Échap », « F2 », « Ctrl F », « F10 »).
  The header's LB, RB, Y and ≡ marks become « Tab », « Ctrl F » and « F10 ». The focus ring is
  shown. No on-screen keyboard.
- **Pointer**: the hint bar keeps the key caps. The focus ring is hidden until a key or a
  button is pressed.
- At start, before any input: a controller if one is connected, the keyboard otherwise.
- The marks cross-fade in `motion::GLYPH_FADE`. They never change while a button is held.

### Focus

- One part has the focus at any time. Its ring is 4 px of the accent (`games::RING`). A cover
  or a tile of the home also grows to 108 %, on a spring (lot G-13, `game-mode-console.md`).
- A screen opens with the focus on its main action: « Jouer » on the home and on a page, the
  first row of a panel, the safest button of a confirmation (« Annuler », « Rester »).
- Going back gives the focus to the part that was left: the same cover, the same row.
- The header is not in the focus path: each of its parts has its own button (LB RB, Y, ≡) and
  is clickable. Up from the first row of « Bibliothèque » reaches its filter bar.
- At an edge the list gives a little and comes back (rubber band). The focus never wraps.

## 5. The frame and its parts

All sizes are at scale 1 (the reference 1440 × 900); the interface scales them as today
(`games::REFERENCE`, 1.2 at 1920 × 1080, never below 1).

| Part | What it is | Sizes and colours |
| --- | --- | --- |
| Header | Sections on the left, with LB and RB at their ends. On the right: the search field (220 wide, « Rechercher », Y), the controller used and its charge when the driver gives it, the network (« Hors ligne » in amber when there is none), the time, the round account button with ≡ | 48 from the sides, 24 from the top, 48 high. Tabs 40 high, radius 12, current one cream `#F4EBE3` with navy text. Gone: « Bureau », « Mode jeu actif », the tabs « Récents », « Favoris », « Manettes » |
| Back button | Replaces the header one level down. Names where B leads | 44 high, radius 12, on the veil `games::VEIL` |
| Hint bar | Bottom left, the hints of the focused part, the main one first with a cream mark | 24 from the bottom, 13 px text, marks 24 |
| Panel | « Menu », « Options », « Accès rapide », « Trier et filtrer »: one component. It slides in from the right over the dimmed screen. Rows 52 high (46 below 800 px of height), radius 14. A row holds a label and a value, a switch or a chevron that opens a second page inside the same panel | 440 wide (`QUICK_WIDTH`), 24 from the edges, radius 24, the panel colour `#101B2E` / `#FFFFFF` |
| Sheet | Centered, for a confirmation and for Sherlock | 620 wide (`SHEET_WIDTH`), Sherlock's 680 |
| Banner | Under the header, across the page: an icon, one or two sentences, one action. Amber for a warning, salmon for an error. Stays until the cause goes or the user closes it. Up from the content reaches it | 52 high at least, radius 14 |
| Toast | Bottom center, a result that needs no answer (« Capture enregistrée dans Images. »). 4 s, never takes the focus | radius 14 |
| Message screen | Replaces everything when the library cannot be used: an icon, a title, two sentences at most, three buttons at most | Title 36, text 16, over the desktop's discs |
| Skeleton | While a list is read for the first time: the shapes of the screen breathing (`SKELETON_PERIOD`) | |

Motion: as `docs/games.md` « Look and movement » already says (screen in from 18 px lower in
260 ms, backdrop cross-fade 420 ms). A panel slides 24 px and fades with `motion::OPEN_SPRING`
on the way in and `motion::POPUP_CLOSE` on the way out. `Motion::Reduced` keeps the fades only.

## 6. Screens

### 6.1 First start

Boards `JeuPremierDemarrage`, `JeuPremierDemarrageManette`. Three steps instead of five, each
skippable, shown once (`games-onboarding`, as today).

| Step | Screen | Texts |
| --- | --- | --- |
| 1 | Sign in to Steam. Our text on the left, Steam's own sign-in window on the right, placed and sized by the compositor on the slot we draw | Title « Connecte-toi à Steam ». « Tes jeux viennent de ton compte Steam. Scanne le code QR avec l'application Steam, ou saisis ton mot de passe dans la fenêtre de Steam. » « SherlockOS ne voit pas ton mot de passe. » Button « Plus tard ». B « Annuler la connexion » |
| 2 | Discord, optional | Title « Discord, pour parler en jouant ». « Discord s'ouvre par-dessus le jeu depuis l'Accès rapide. Tu peux l'installer plus tard depuis le Menu. » Buttons « Installer Discord », « Passer ». Already installed: « Discord est installé. » and « Continuer » |
| 3 | The three buttons to know | Title « Trois boutons à connaître ». « Le bouton central de la manette ouvre l'Accès rapide, même pendant un jeu. Au clavier, c'est Super + G. » Rows « A Choisir », « B Revenir en arrière », « ◉ Accès rapide : son, Discord, quitter le jeu ». Button « Ouvrir la bibliothèque ». Without a controller the rows show « Entrée », « Échap », « Super + G » |

States of step 1 (the waits of #876 all end):

| State | Text | Way out |
| --- | --- | --- |
| Steam starting, no window yet | « Ouverture de Steam… » in the slot | B |
| Steam updating itself (first start) | « Steam se met à jour. Sa fenêtre de connexion s'ouvre ensuite. » | B |
| No window after 60 s | « Steam met du temps à s'ouvrir. » « Réessayer », « Plus tard » | Both |
| Signed in | The slot fades. « Connecté à Steam en tant que Camille. » for 1.6 s (`CONNECTED_GLOW`), then step 2 | — |
| Cancelled or closed | Back to the text with « Se connecter à Steam » and « Plus tard » | Both |
| Steam not installed | Message screen « Steam n'est pas installé » (6.12) instead of the steps | |

Removed: the welcome screen (its sentence said nothing the first step does not), « Où installer
tes jeux » (Steam's install dialog chooses, #884), « Prêt » (a list of claims), the « Bientôt »
list of six services with no action.

### 6.2 « Accueil »

Board `JeuAccueil`.

- **The hero**, across the page: the last game played that is installed, over its picture.
  Overline « Reprendre », the title (or the logo), one line read from Steam (« Dernière partie
  hier · 35 h de jeu »), « Jouer » (focused) and « Options ». No chips.
- **Shelves** of wide tiles (the game's header picture, 248 × 116, its name, when it was played):
  « Récents » (12 at most, without the hero's game), « Favoris » (when there is one), « Lanceurs »
  (only when a launcher other than Steam is installed; Steam's own interface is « Ouvrir Steam »
  in the menu). A on a tile opens the game's page.
- Height: the hero takes 43 % of the height, between 260 and 388. At 1280 × 720 one shelf shows
  whole; at 1920 × 1080 the second one peeks.

| State | What shows |
| --- | --- |
| Library being read | Skeleton of the hero and one shelf |
| A game is running (the interface was brought back in front) | Overline « En cours », « Revenir au jeu » (focused) and « Quitter le jeu » (held) |
| Games installed, none played | Overline « Prêt à jouer », the game installed last |
| Games owned, none installed | No picture. Title « Installe ton premier jeu ». « Ta bibliothèque compte 14 jeux. Aucun n'est installé sur cet ordinateur. » Button « Ouvrir la bibliothèque » |
| No game at all | Title « Aucun jeu dans ta bibliothèque Steam ». « Ajoute un jeu depuis Steam. Il apparaît ici ensuite. » Button « Ouvrir Steam » |
| No network | Banner « Pas de connexion. Tu peux jouer aux jeux installés. » Action « Wi-Fi » (opens « Accès rapide » on that row) |
| The dedicated card has no driver | Banner « Le pilote de la carte graphique dédiée n'est pas installé. Les jeux utilisent la puce graphique intégrée. Installe-le depuis Control Room, sur le bureau. » |

Hints: « A Jouer », « X Options », « Y Rechercher », « ≡ Menu ».

Removed: the side panel « Pendant que tu joues ». Its true rows move to where they matter (the
graphics card to the menu and to each game's options, the paused containers to « Accès rapide »
while a game runs), its constants go. See section 9.

### 6.3 « Bibliothèque », search, on-screen keyboard

Boards `JeuBibliotheque`, `JeuRecherche`.

- **Bar**: the filter « Tous », « Installés », « Favoris »; « Trier par » with « Dernière partie »
  (default), « Nom », « Taille », « Temps de jeu »; on the right the count, « 14 jeux, 8 installés »
  (plural forms: « 1 jeu, 1 installé »). ⧉ or F3 puts the focus on the bar.
- **Grid** of covers, 2 by 3. Columns: as many as fit at 176 px wide at least
  (`floor((width − 96 + 16) / (176 + 16))`): 6 at 1280 × 720, 7 at 1440 × 900 and 1920 × 1080,
  9 at 4K with scale 2. `games::COLUMNS` stops being a constant.
- **Under a cover**: the name, cut with « … ». A second line only when there is something to say.

| State of a game | Cover | Second line |
| --- | --- | --- |
| Installed | Plain | None |
| Running | Plain | Green dot, « En cours » |
| Not installed | At 45 % | « Non installé » |
| Waiting to download | At 45 % | « En attente » |
| Downloading | Plain, a bar at its bottom | « 24 % » |
| Paused | Plain, the bar in grey | « En pause » |
| Update to do | Plain | « Mise à jour » |
| Verifying | Plain, a bar | « Vérification… » |
| Files missing | Plain | Amber, « Fichiers manquants » |

Gone from every cover: « Proton », « Linux ». It is on the game's page, once.

**Search.** Y, Ctrl + F or typing puts the caret in the header's field and shows « Bibliothèque ».
With a controller the on-screen keyboard opens at the bottom and the results show above it as
one shelf of wide tiles, so that they are never under the keyboard, at 1280 × 720 too. « Voir
les résultats » (≡) closes the keyboard and shows the results as the grid, focus on the first.
With a physical keyboard there is no on-screen keyboard: the grid filters as the text is typed.
B clears the text and goes back to where the search started. The text is cleared when the
section is left.

| State | Text |
| --- | --- |
| Results | « 2 jeux pour « ne » » |
| No result | « Aucun jeu ne correspond à « xyz ». » Button « Effacer la recherche » |
| Filter with nothing | « Aucun jeu installé. » or « Aucun favori. Ajoute un jeu aux favoris depuis ses options. » |
| Library being read | Skeleton of two lines of covers |
| Library not read (Steam's files) | Banner « Impossible de lire la bibliothèque Steam. » Action « Réessayer » |

Hints: « A Ouvrir », « X Options », « Y Rechercher », « ⧉ Trier et filtrer », « LT RT Page »,
« ≡ Menu ». In the keyboard: « A Taper », « X Effacer », « Y Espace », « ≡ Voir les résultats »,
« B Annuler ».

### 6.4 A game's page

Boards `JeuFiche`, `JeuFicheTelechargement`.

- The game's picture across the top, melting into the page. The back button names the section
  the user came from.
- **Left**: the title or the logo, the state in one line, the main button, « Options » and
  « Ajouter aux favoris » (« Retirer des favoris »), then the figures « Temps de jeu »,
  « Dernière partie », « Taille ». A figure that is not known is not shown.
- **Right**: the card « Sur cet ordinateur », four rows read when the page opens. It fills the
  empty right half of today's page with facts.

| Row | Values |
| --- | --- |
| « Système » | « Linux » · « Windows, avec Proton 9 » (from the game's platforms and the Proton version chosen, #876) |
| « Carte graphique » | « Dédiée NVIDIA » · « Intégrée AMD ». The card the game will start on. Not shown on a computer with one card |
| « Emplacement » | « Disque interne · 212 Go libres ». Not installed: « Non installé » |
| « Dernier lancement » | « Jamais lancé » · « Hier, sans erreur » · « Hier, arrêté après 8 s » (amber, and the button « Demander à Sherlock » shows under the card) |

| State | State line | Main button | Other buttons |
| --- | --- | --- | --- |
| Installed | Green dot, « Installé » | « Jouer » | « Options », favourite |
| Running | Green dot, « En cours depuis 42 min » | « Revenir au jeu » | « Quitter le jeu » (held) |
| Not installed | « Non installé · environ 24 Go » | « Installer » | « Options », favourite |
| Install asked (#884) | « Choisis où installer le jeu dans la fenêtre de Steam. » | « Afficher la fenêtre de Steam » | « Annuler » |
| Waiting | « En attente · 8,2 Go » | « Voir les téléchargements » | « Annuler » |
| Downloading | « Téléchargement · 24 % », the bar, « 6,1 Go sur 24,4 Go · 31 Mo/s · encore 9 min » | « Mettre en pause » | « Annuler » |
| Paused | « En pause · 24 % » | « Reprendre » | « Annuler » |
| Stuck (#886) | Amber, « Bloqué. Steam ne répond plus. » | « Relancer Steam » | « Annuler » |
| Update to do | « Mise à jour requise · 1,4 Go » | « Mettre à jour » | « Options » |
| Verifying | « Vérification des fichiers… 40 % » | None | — |
| Files missing | Amber, « Fichiers manquants » | « Vérifier les fichiers » | « Options » |
| Uninstalling | « Désinstallation… » | None | — |
| Launch refused by a known anti-cheat (after Sherlock's diagnosis only) | Salmon, « Ce jeu utilise un anti-triche qui refuse Linux. » | « Jouer » stays | « Options » |

Hints: « A » and the focused button's label, « X Options », « B » and the section's name.

### 6.5 « Options » of a game

Board `JeuOptions`. The panel, titled « Options », the game's name under it. Opened by X from
anywhere a game has the focus, and by the page's button. Rows a source cannot do are not shown
(`Capabilities`).

| Row | What it does | Second page or help line |
| --- | --- | --- |
| « Ajouter aux favoris » / « Retirer des favoris » | At once, with a toast « Ajouté aux favoris. » | |
| Group « Lancement » | | |
| « Carte graphique » → « Automatique » | Per game. Only with two cards | « Automatique » (« Suit le réglage du Menu : carte graphique dédiée. »), « Carte graphique dédiée », « Puce graphique intégrée » (« Consomme moins d'énergie. Moins rapide. »). Help: « S'applique au prochain lancement. » |
| « Version de Proton » → « Celle de Steam » | Only for a Windows game | « Celle de Steam », then each version installed. Help: « Proton fait fonctionner les jeux Windows. Change de version si le jeu ne se lance pas. » |
| « Compteur de performances » (switch) | MangoHud's overlay for this game | Help: « Affiche les images par seconde pendant le jeu (MangoHud). S'applique au prochain lancement. » Without MangoHud the row is not shown |
| « Demander à Sherlock » | Opens Sherlock's sheet (6.11) | « Il lit le journal du dernier lancement. » Never launched: the row is greyed, « Lance le jeu une fois d'abord. » |
| Group « Fichiers » | | |
| « Vérifier les fichiers » | Through Steam. Toast « Vérification des fichiers de Nébuleuse… » | |
| « Ouvrir dans Steam » | Steam's page of the game, in our frame | |
| « Désinstaller » (salmon) | Opens the confirmation | Sheet « Désinstaller Nébuleuse ? » « Les fichiers du jeu sont supprimés de cet ordinateur (12,7 Go). Le jeu reste dans ta bibliothèque Steam. » « Annuler » (focused), « Maintiens A pour désinstaller » |

Removed: « Déplacer » (rare, and it needs Steam stopped: « Ouvrir dans Steam » does it),
« Réparer » as an action of its own (it is one of Sherlock's fixes, where its cost is explained),
and the chips « Carte NVIDIA », « Manette connectée », « Sauvegardes dans Documents ».

### 6.6 « Téléchargements »

Board `JeuTelechargements`. Three groups, each shown only when it has a row.

| Group | Row | Buttons on the row |
| --- | --- | --- |
| « En cours » | Cover, name, bar, « 24 % · 6,1 Go sur 24,4 Go · 31 Mo/s · encore 9 min » | « Mettre en pause » (« Reprendre »), « Annuler » |
| « À suivre » | « En attente · 8,2 Go », « Mise à jour en attente · 1,4 Go » | « Annuler » |
| « Terminés » (since the session started) | Green, « Installé à 21:12 » | « Jouer » |

A on a row opens the game's page; right reaches its buttons. « Annuler » asks nothing for a
waiting game and is held for a download under way (its files are removed).

| State | Text |
| --- | --- |
| Nothing | Icon, « Aucun téléchargement. » « Les jeux que tu installes apparaissent ici. » Button « Ouvrir la bibliothèque » |
| No network | Banner « Pas de connexion. Les téléchargements reprennent quand le réseau revient. » Action « Wi-Fi » |
| Disk full | On the row, salmon: « Espace insuffisant sur Disque interne. Il faut 24 Go et il reste 3 Go. » |
| Stuck (#886) | On the row, amber: « Bloqué. Rien reçu depuis 4 min. » or « Bloqué. Steam ne répond plus. » with « Relancer Steam » |
| Steam stopped | Banner « Steam est arrêté. Les téléchargements attendent. » Action « Relancer Steam » |

Removed: the global « Mettre en pause » and its sentence « La pause arrête Steam ». A pause
must be Steam's own and must not stop a running game (#864); until the engine can do it, the
button is not offered.

### 6.7 Launching a game

Boards `JeuLancement`, `JeuLancementEchec`. « Jouer » always opens this screen: the game's
picture blurred, its title, one state line, B to cancel. It leaves when the game's window shows.

| State | Line | Buttons |
| --- | --- | --- |
| Checks before the launch found something (was the sheet « Avant de jouer ») | Amber. One of: « Il reste moins de 2 Go sur le disque du jeu. Ses sauvegardes peuvent échouer. » · « Le pilote de la carte graphique dédiée n'est pas installé. Le jeu utilisera la puce graphique intégrée. » · « Des fichiers du jeu manquent. » | « Jouer quand même », « Vérifier les fichiers » (third case), « Retour » |
| Starting | Spinner, « Lancement… » | B « Annuler le lancement » |
| Still starting after 30 s | « Le lancement prend plus de temps que d'habitude. » | B |
| Steam asks something (#883) | Amber, « Steam attend une réponse » · « Réponds dans la fenêtre de Steam pour lancer le jeu. » Steam's window shows in front, centered under the line | B closes Steam's window and cancels |
| Steam is not running | « Démarrage de Steam… », then the launch | B |
| Nothing after 90 s (`START_TIMEOUT`) | Title « Nébuleuse n'a pas démarré ». « Steam n'a pas lancé le jeu en 90 secondes. » | « Réessayer » (focused), « Demander à Sherlock », « Retour » |
| The game ended within 15 s | Title « Le lancement de Nébuleuse a échoué ». « Le jeu s'est fermé après 8 secondes. Sherlock peut lire son journal et proposer un correctif. » | « Demander à Sherlock » (focused), « Réessayer », « Retour » |
| Cancelled | Back to where « Jouer » was pressed | — |

The guide button works on this screen (« Accès rapide »), so that the sound or the network can be
checked while waiting.

### 6.8 « Accès rapide »

Board `JeuAccesRapide`. The guide button or Super + G, in the interface and over a game. The
panel, from top to bottom:

| Part | Content |
| --- | --- |
| Title | « Accès rapide », the controller's charge, the time |
| The game, only while one runs | Its cover, its name, « En cours depuis 42 min ». « Revenir au jeu » (focused, closes the panel) and « Quitter le jeu » (held 1.2 s) |
| Sliders | « Son », « Luminosité »: left and right by 5 %, A mutes the sound |
| Switches | « Wi-Fi » (A toggles, right opens the networks as a second page, a secured one asks its password on the keyboard), « Bluetooth » |
| « Performances » | « Limite d'images » → « 60 par seconde » (« Aucune », 30, 40, 60, 90, 120). « Énergie » → « Performance » (« Économie », « Équilibré », « Performance »). « Compteur de performances » (switch, the running game). The first and the third only with MangoHud |
| « Outils » | « Capture » (the panel closes, the capture is taken, toast « Capture enregistrée dans Images. »). « Discord » (6.10) |
| « Fenêtres », only when another window is open in the mode (#878) | One row per window, its name: A shows it, X closes it |
| One line, only when true | « 3 conteneurs sont en pause pendant le jeu. » |
| Last row | « Revenir au bureau » |

« Revenir au bureau », here and in the menu (#877):

| Case | Sheet |
| --- | --- |
| No game runs, nothing downloads | No question: the mode is left |
| A game runs | « Revenir au bureau ? » « Nébuleuse est en cours. Le jeu sera fermé. Ce qui n'est pas enregistré sera perdu. » « Rester » (focused), « Maintiens A pour revenir au bureau » |
| Downloads under way | « Revenir au bureau ? » « 2 téléchargements s'arrêtent. Ils reprennent au prochain démarrage de Steam. » « Rester » (focused), « Revenir au bureau » |

At 1280 × 720 the rows are 46 high and the group titles and the « Compteur de performances »
row fold into the list's scroll: the game, the sliders and the last row always show.

Removed: « Terminal » (a terminal over a game, driven by a controller, has no user; the desktop
has it), « Notifications coupées pendant le jeu » (a constant), Sherlock's bubble (he cannot
read the journal of a game that still runs; he is offered when it stops).

### 6.9 « Menu » and the account

Board `JeuMenu`. ≡, F10 or the round button of the header. It builds on the account menu of #868.

| Row | Value | Opens |
| --- | --- | --- |
| The account: its picture or its initial, its name, « Compte Steam · connecté » | | Second page « Compte Steam »: « Changer de compte » (« Steam se ferme et demande un autre compte. »), « Se déconnecter » (« La bibliothèque n'est plus affichée. Les jeux restent installés. »). Both go through Steam's own window |
| Same row, signed out | « Compte Steam · non connecté » | « Se connecter à Steam » (the frame of 6.1) |
| Group « Mode jeu » | | |
| « Manettes » | « 1 connectée » · « Aucune » | The page of 6.10 |
| « Carte graphique » (two cards only) | « Automatique » | Second page: « Automatique » (« Les jeux utilisent la carte graphique dédiée. »), « Carte graphique dédiée », « Puce graphique intégrée ». Help: « Réglage par défaut. Chaque jeu peut avoir le sien dans ses options. » |
| « Discord » | « Non installé » · « Installé » · « Ouvert » | Installs it, or opens it (6.10) |
| « Ouvrir Steam » | | Steam's own interface in our frame (ADR 0062, « the launchers as they are ») |
| Group « Ordinateur » | | |
| « Revenir au bureau » | | The question of 6.8 |
| « Mettre en veille » | | At once |
| « Éteindre » (held) | | With a game running: « Le jeu en cours sera fermé. » under the row |

Removed: the replay of the onboarding from the person icon, the « Bientôt » list.

### 6.10 « Manettes » and Discord

Board `JeuManettes`. A page one level under the menu; B goes back to where the menu was opened.

- One card per controller: its name, « Bluetooth » or « USB », « Batterie 80 % » when the driver
  gives it (« Sur secteur » when it charges), the tag « Utilisée » on the one pressed last, and
  « Tester la vibration » when it can vibrate.
- « Appairer une manette Bluetooth »: a second page « Recherche de manettes… », then the
  controllers found; A pairs. « Mets la manette en mode appairage. » under the title.
- The card « Boutons »: the map of section 4 in the marks of the controller used last. It
  replaces the onboarding's button test.
- No controller: « Aucune manette détectée. » « Branche-la, ou allume-la si elle est déjà
  appairée. »

**Discord** is never a screen of ours: it is Discord's own window, shown as a panel over the
game or the interface (the work of #869), with our header « Discord » and « B Fermer ». What we
say about it is only what we can read:

| State read | Tile in « Accès rapide », row in the menu | A does |
| --- | --- | --- |
| Not installed | « Installer Discord » | Installs it. Toast, then the tile: « Installation de Discord… 40 % » |
| Flatpak missing | Row greyed, « Flatpak n'est pas installé sur l'ordinateur. » | Nothing |
| Installed, closed | « Discord » | Opens its panel |
| Open (its socket is there) | « Discord », green dot, « Ouvert » | Shows or hides its panel. X on the tile: « Fermer Discord » |
| Install failed | Banner « Impossible d'installer Discord. Vérifie la connexion, puis réessaie. » | « Réessayer » |

We never write « Connecté » for Discord: whether an account is signed in is not readable. With
a controller only, Discord's window says under its header: « Discord se pilote à la souris ou au
clavier. » until the pointer on the stick (ADR 0062, J-32) exists.

### 6.11 Sherlock

Board `JeuSherlock`. One sheet, the same from the three places that open it.

| Phase | What shows |
| --- | --- |
| Reading | Sherlock with his magnifying glass, « Sherlock lit le journal de Nébuleuse… », his steps one after the other as today |
| Found | Title « Sherlock a lu le journal de Nébuleuse ». Under it, when the launch was: « Dernier lancement : hier à 21:40, arrêté après 8 secondes. » Each cause as one sentence with an amber icon, its line of journal under it in the code font (hidden below 800 px of height; X « Voir le journal » shows the journal's end). His verdict in the cream bubble: « Un correctif peut suffire. Rien ne change avant ton accord. » The fixes as rows, each with « Annulable » or « Non annulable ». A destructive one is held: « Maintiens pour recréer le dossier Windows du jeu », « L'ancien est conservé » |
| Fix running | The row turns into its progress, « Installation de Visual C++… ». B is off until it ends |
| Fix done | « Correctif terminé. Relance le jeu pour vérifier. » « Jouer » (focused), « Annuler le correctif » when it can be undone, « Fermer » |
| Fix failed | Salmon, « Le correctif a échoué. Rien n'a été modifié. » or what was changed, « Réessayer », « Fermer » |
| Nothing found | « Sherlock n'a rien trouvé d'anormal dans le journal. » « Voir le journal », « Fermer » |
| No journal | « Aucun journal pour ce jeu. Lance-le une fois, puis redemande. » « Jouer », « Fermer » |
| Blocked by an anti-cheat | Salmon. « Ce jeu utilise un anti-triche qui refuse Linux. Aucun correctif ne peut le lancer. » « Fermer ». No fix is offered, as today |
| Outside the game | « Le problème vient du système, pas du jeu. » and the cause's sentence. « Fermer » |

A fix that needs a tool that is not installed (protontricks) is not offered (#873).

### 6.12 When the library cannot be used

Board `JeuSteamArrete` gives the template of the message screen. « Accès rapide » and the menu
stay reachable on all of them.

| Case | Title | Text | Buttons |
| --- | --- | --- | --- |
| Steam not installed | « Steam n'est pas installé » | « Le module Jeux installe Steam. Ajoute-le depuis Control Room, sur le bureau. » | « Revenir au bureau » |
| No account signed in (after the first start) | « Connecte-toi à Steam » | « Tes jeux viennent de ton compte Steam. » | « Se connecter à Steam », « Revenir au bureau » |
| Steam starting | « Démarrage de Steam… » | After 60 s: « Steam met du temps à démarrer. » | After 60 s: « Relancer Steam », « Revenir au bureau » |
| Steam stopped twice (#886) | « Steam s'est arrêté » | « Steam s'est fermé deux fois juste après son démarrage. Relance Steam, ou reviens au bureau pour consulter son journal. » | « Relancer Steam » (focused), « Plus tard », « Revenir au bureau » |
| Steam hung (#886) | « Steam ne répond plus » | « Relance Steam pour retrouver ta bibliothèque. Un jeu en cours sera fermé. » | « Relancer Steam » (focused), « Plus tard » |

« Plus tard » shows the library as read last, with the banner « Steam est arrêté. Les jeux ne
peuvent pas être lancés. » and its action « Relancer Steam ».

Not a screen: **no network** is a banner (6.2, 6.6), because installed games still start.

### 6.13 Errors

One typed error per case, one sentence each, the raw error in the journal only (#872). No sentence is built so that a word agrees with the game's name (« Le lancement de Nébuleuse a échoué », never « Nébuleuse s'est arrêté »). Shown as
a banner, or on the row or the screen the action started from.

| Case | Sentence |
| --- | --- |
| Steam did not take an action | « Steam n'a pas répondu. Réessaie dans un instant. » |
| Uninstall failed | « Impossible de désinstaller Nébuleuse. Ferme le jeu s'il est en cours, puis réessaie. » |
| Verify refused | « Impossible de vérifier les fichiers de Nébuleuse. Steam télécharge déjà ce jeu. » |
| Proton version not written | « Impossible de changer la version de Proton. Réessaie quand Steam a fini de démarrer. » |
| Wi-Fi: wrong password | « Mot de passe refusé par le réseau Maison. » |
| Wi-Fi: no answer | « NetworkManager ne répond pas. Le Wi-Fi ne peut pas être réglé d'ici. » |
| Sound, brightness, Bluetooth, energy not reachable | The row is greyed with its reason: « Service du son indisponible. », « Luminosité non réglable sur cet écran. », « Bluetooth absent. » |
| Capture failed | Toast « Impossible d'enregistrer la capture. » |
| Quitting the game failed | « Impossible de fermer Nébuleuse. Maintiens encore pour forcer sa fermeture. » |

## 7. Discord, accounts, the graphics card, compatibility

- **Accounts.** Steam's is the only account of the mode. It is named in one place, the first
  row of the menu, and asked for in two: the first start and the message screen. Signing in,
  out and changing account always happen in Steam's own window inside our frame, with « SherlockOS
  ne voit pas ton mot de passe. » beside it. Other stores are not listed until their source exists.
- **Discord.** Optional at the first start, installed from the menu, opened from « Accès rapide ».
  Three states, all read: not installed, installed, open. See 6.10.
- **The graphics card.** One default in the menu, one choice per game in its options, both real
  settings (the switch of #870, the variables given to the game and not to Steam's client, #874).
  The card is *stated* in one place, the row « Carte graphique » of « Sur cet ordinateur », and
  after a launch that row is the card that was read. Nothing about cards is shown on a computer
  that has one. A missing driver is a banner on the home and a line before the launch.
- **Compatibility.** One word per game, on its page: « Linux », or « Windows, avec Proton 9 ».
  No badge on covers, no rating we did not measure. A game is said not to work only after its
  own launch failed here and Sherlock read why. Proton is a setting in « Options », explained in
  one sentence. The technical names (DXVK, protontricks) appear only inside Sherlock's fixes.

## 8. Visual

Nothing new in the design system: no colour, no font, no radius that `sherlock_ui` does not have.

| Role | Dark | Light |
| --- | --- | --- |
| Page | `#080F1C` | `#E7EDF4` |
| Panel, card, sheet | `#101B2E` | `#FFFFFF` |
| Text, secondary, tertiary | `#EEF2F7`, `#C5CEDB`, `#A9B4C6` | `#14233B`, `#46566F`, `#5C6B82` |
| Rows, fields, plain buttons | white at 6 to 8 % | navy `20,35,59` at 6 to 8 % |
| Main button, progress, switch on, badge | `#85C595`, text `#0B1220` | the same |
| Current section, main hint mark, Sherlock's bubble | cream `#F4EBE3`, text `#14233B` | the same |
| Focus ring, green text | `#85C595` | `#2E7D4F` |
| Warning, error (icons and text) | `#F0C48A`, `#F6B5A6` | `#9A6412`, `#B23A2A` |
| Veil under a panel | `rgba(8,15,28,0.55)` | `rgba(255,255,255,0.72)` |

- Fonts: Inter for the texts (13 to 16), Space Grotesk for titles (20, 22, 36, 44), JetBrains
  Mono for a journal line.
- Texts are never cut: a name ends with « … », a sentence wraps. Every screen was laid out at
  1440 × 900, 1920 × 1080 (scale 1.2) and 1280 × 720 (scale 1) by the same rules: see the renders.
- A known limit, shared with the other light boards (THEME-CLAIR.md): cream parts stand out
  little on the light page. The main hint mark is the weakest one.

## 9. What is removed, and why

| Removed | Why |
| --- | --- |
| The tabs « Récents » and « Favoris » | A shelf of the home and a filter of the library: the same games shown three times otherwise |
| The tab « Manettes » | A setting, in the menu |
| The header's « Bureau » | Looks like a back button and ends the session. It is in the menu and in « Accès rapide », with a question when something would be lost |
| The pill « Mode jeu actif » | The user is looking at the game mode |
| The side panel « Pendant que tu joues » | A third of the home for three states, two of them constants. Its real rows are kept elsewhere |
| The chips « Proton », « Carte NVIDIA », « Manette connectée », « Sauvegardes dans Documents » | Unchecked or repeated on every game. The checked ones are rows of « Sur cet ordinateur » |
| « Y Appeler Sherlock » on every game | He has nothing to read on most of them. Y becomes the search |
| « Déplacer », « Réparer » as actions of a game | See 6.5 |
| The global pause of the downloads | It stops Steam (#864) |
| « Terminal », the notification line and the bubble in « Accès rapide » | See 6.8 |
| Onboarding: welcome, « Où installer tes jeux », « Prêt », « Bientôt » | See 6.1 |
| The sheet « Avant de jouer » | A state of the launch screen |
| The small grey notice at the bottom right | Banners and toasts |

## 10. Decisions the author should confirm

1. **Y searches, Sherlock is offered where a game failed.** The board's « Y Appeler Sherlock »
   goes. Alternative: keep Y for Sherlock and search with ⧉.
2. **The home loses « Pendant que tu joues ».** Alternative: keep it as a narrow strip under the
   hero with only the rows that are read.
3. **« Revenir au bureau » leaves the header** for the menu and « Accès rapide ». On a laptop
   with a mouse that is two clicks instead of one.
4. **« Mettre en veille » and « Éteindre » in the menu.** The audit left them out (rule 9). A
   living-room mode needs them on the controller; the lot is last and waits for a yes.
5. **« Lanceurs » shows only with a second launcher**; Steam's interface is « Ouvrir Steam » in
   the menu. ADR 0062 (J-32) says « a shelf on the home »: a nuance to accept or refuse.
6. **« Déplacer » and the global pause go** until Steam can do them without being stopped.
7. **Three steps at the first start**, with no install-location step.

## 11. Implementation plan

Twenty lots, in order, each one pull request of about 600 changed lines at most, each with its
capture tests at 1920 × 1080 and 1280 × 720, dark and light, and its paragraph of
`docs/games.md`. The IDs follow J-34 and are a proposal. Paths are under `desktop/`.
« ftl » is `sherlock-ui/locales/{fr,en}/games.ftl`.

Already in flight, kept as they are and built upon: #882 (controller over a game), #883 (Steam's
questions), #884 (install through Steam), #885 (texts), #886 (Steam stopped or hung), and the
work on #868, #869, #870, #876.

| Lot | What | Files | Issues | Rule 9 |
| --- | --- | --- | --- | --- |
| J-35 | The input model: the last input used, the new button map (Y, ≡, ⧉, LT RT), the keyboard map, the hint bar computed from the focused part with marks or key caps | `games-app/src/pad.rs`, `app.rs`, `focus.rs`, `view.rs` (hints), `sherlock-ui/src/games.rs`, ftl | Closes #871 except the search | No |
| J-36 | The panel component, and the menu on it: the account (from #868), « Manettes », « Carte graphique » (the setting of #870), « Ouvrir Steam », « Revenir au bureau » | new `games-app/src/view/panel.rs`, `view/menu.rs`, `app.rs`, `games.rs`, ftl | Finishes #868 | No |
| J-37 | The shell: three sections, the new header with its status parts, the named back button, B's rules, the focus given back | `app.rs` (`Tab`, `Screen`), `view.rs`, `games.rs`, ftl, `app/tests.rs` | Part of #880 | No |
| J-38 | The home: the hero across the page and its states, the shelves of wide tiles, the side panel removed | `view.rs` → new `view/home.rs`, `picture.rs` (header pictures), `games.rs`, ftl | Closes #870 with J-43 and J-46 | No |
| J-39 | The library: columns from the width, filter and sort, the states under a cover, the search (typing, results above the keyboard, cleared on leaving) | new `view/library.rs`, `osk.rs`, `app.rs`, `games.rs`, ftl | Closes #871 with J-35 | No |
| J-40 | Banners, toasts and the message screen as components; one typed error per case with its sentence; the capture's toast | new `view/notice.rs`, `app.rs`, `quick.rs`, `games/src/source.rs` and `client.rs` (error types), ftl | Closes #872. Part of #881 | No |
| J-41 | The game's page: its states, « Sur cet ordinateur », the favourite button | new `view/page.rs`, `app.rs`, `games/src/source/steam.rs` (last launch, location), ftl | Display part of #876 | No |
| J-42 | The « Options » panel: favourite, Proton, « Compteur de performances » per game, verify, open in Steam, the uninstall sheet. « Déplacer » and « Réparer » leave the page | new `view/options.rs`, `app.rs` (`Sheet`, `Target`), `games/src/source/steam.rs` (verify and uninstall by Steam's addresses), ftl | Part of #864 | No |
| J-43 | The graphics card for real: per game and by default, given to the game and not to Steam's client, read back after a launch | `games-app/src/offload.rs`, `games/src/source/steam.rs` (launch options), `view/options.rs`, `view/menu.rs`, ftl | Closes #874. Part of #870 | **Yes: driver** |
| J-44 | The launch screen: its states, cancel, the two failures, the checks before the launch folded in, the game's journal always written | new `view/launch.rs`, `app.rs`, `app/steps.rs`, `surroundings.rs`, `games/src/source/steam.rs`, ftl | Closes #866. Part of #873 | No |
| J-45 | The downloads: three groups, buttons on the rows, the finished list, the pause only as Steam's own | new `view/downloads.rs`, `app.rs`, `games/src/source/steam.rs`, ftl | Closes #864 with J-42 | No |
| J-46 | « Accès rapide » on the panel component: the game's strip, « Performances », « Outils », the containers' line when true; « Terminal », the constant line and the bubble removed; the same panel in the interface | `quick.rs`, new `view/quick.rs`, `app.rs`, ftl | Closes #870 with J-38 and J-43 | No |
| J-47 | The windows of the mode: the group « Fenêtres », desktop shortcuts off in the game mode except Sherlock's and the lock's | `compositor/src/launcher.rs`, `mode_switch.rs`, `handlers.rs`, `games-app/src/quick.rs`, ftl | Closes #878 | **Yes if the lock's shortcut path changes** |
| J-48 | Leaving the mode asks when something would be lost: from the menu, « Accès rapide » and Super + G on both sides | `games-app/src/app.rs`, `compositor/src/launcher.rs`, `session/sherlockos-session`, ftl, `sherlock-ui/locales/*/compositor.ftl` | Closes #877 | **Yes: the session, next to the lock** |
| J-49 | Discord's states everywhere they show (tile, menu row, first start), the install's progress, the controller-only sentence | `quick.rs`, `view/quick.rs`, `view/menu.rs`, ftl | Finishes #869 | No |
| J-50 | The first start in three steps; every wait of the sign-in ends; « Où installer », « Prêt », « Bientôt » removed | `onboarding.rs`, `view/onboarding.rs`, `app/steps.rs`, ftl | Closes #876 with J-41 | No |
| J-51 | Sherlock's sheet: the new layout, « Annulable », the journal view, its three ways in, no fix whose tool is missing | new `view/sherlock.rs`, `app.rs`, `games/src/compat.rs`, `sherlock-ui/locales/*/games-compat.ftl` | Closes #873 with J-44 and a pass on the laptop | **Yes: Sherlock's consents (how a fix is agreed to)** |
| J-52 | « Manettes »: the page under the menu, « Utilisée », the card « Boutons », Bluetooth pairing | new `view/controllers.rs`, `pad.rs`, `system-services` (BlueZ), ftl | — | No |
| J-53 | « Mettre en veille » and « Éteindre » in the menu. Only after decision 4 | `view/menu.rs`, `system-services` (logind), ftl | — | **Yes: sleep goes through the lock** |
| J-54 | The references: the capture tests of every board state become the visual references, `docs/games.md` « The interface » rewritten, `Jeu.dc.html` and `JeuClair.dc.html` replaced by the new boards in `LISEZMOI.md` | `games-app/src/captures.rs`, `visual-check/references`, `docs/games.md`, `docs/design/LISEZMOI.md` | Closes #880 | No |

Notes on the order:

- J-35 to J-37 change how the whole interface is driven: they go first and in that order, so
  that no pull request leaves a function without a way to reach it (the menu exists before the
  tabs it replaces go).
- `view.rs` is 2 174 lines today. Each screen lot moves its screen to a file of its own under
  `view/`, which keeps every lot within its size and lets several of them run in parallel after
  J-37 (J-38 to J-42 touch different files, except `app.rs` and the ftl files).
- Not in this plan, because they change no screen: #862 (#884), #863 (#886), #865 (#883), #867
  (#882), #875 (the game scheduler: rule 9, kernel; the design makes no claim about it), and the
  rest of #881 (idle inhibition, the portal).

## 12. What this design did not verify

- Nothing was built or run. The boards are drawings: no board was tried with a controller.
- Whether Steam can pause one download, verify and uninstall by its addresses without being
  stopped is #864's question. 6.5 and 6.6 depend on its answer.
- Whether the card a game renders on can be read after a launch is #874's. The row « Carte
  graphique » shows the setting until it can.
- The window of Steam drawn as a dashed box is Steam's own: its real size and what it holds
  were not observed for the launch questions (#883 says the same).
- Bluetooth pairing from the interface (J-52) and the two power actions (J-53) are new
  functions, not reorganisations.
- The renders use Inter and Space Grotesk from the web at render time, in a browser. The
  interface's own renderer spaces text slightly differently.
