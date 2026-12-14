# Game mode: closer to a console

Lot G-13. An audit of the Games interface as it is drawn today, compared with the PlayStation 5,
the Xbox, the Steam Deck and Steam Big Picture; then what to change, in order. The first lot of
changes (section 4) is built in this pull request. The rest (section 5) is a proposal for later
lots.

The interface already has most of what a console has: a blurred picture of the focused game
behind every screen, a parallax that follows the focus, shelves that slide, controller hints at
the bottom that follow the last input, a header driven by LB and RB. What it lacks is scale and
emphasis: from three metres, the focus, the names and the hints read small, and the home looks
like a web page laid out in cards rather than a console's home.

All sizes below are in layout pixels (`sherlock_ui::games`). The game mode lays out at least
1440 × 900 and grows with the screen up to a scale of 2: a 1920 × 1080 television is laid out at
1600 × 900 (scale 1.2), a 1280 × 720 screen or a Steam Deck at 1280 × 720 or 1280 × 800
(scale 1). A size of 16 is thus 19 pixels on a 1080p television.

## 1. The screens audited

From the references of `desktop/visual-check/references/games-*.png`, at 1080p (dark) and 720p
(light):

| Screen | References |
| --- | --- |
| « Accueil » | `games-home-dark-1080p`, `games-home-light-720p`, `games-home-playing-*`, `games-home-first-game-*` |
| « Bibliothèque » | `games-library-dark-1080p`, `games-library-light-720p`, `games-search-*` |
| A game's page | `games-page-installed-*`, `games-page-download-*`, `games-page-failed-dark-1080p` |
| « Accès rapide » | `games-quick-access-dark-1080p`, `games-quick-access-light-720p` |
| « Menu » | `games-menu-*`, `games-menu-power-*` |
| « Téléchargements » | `games-downloads-*`, `games-downloads-empty-*`, `games-paused-download-*` |
| The launchers | the last shelf of the home (`launchers-dark`, a capture with no reference) |

## 2. What consoles do that we do not

| | PS5 | Xbox | Steam Deck, Big Picture | Games today |
| --- | --- | --- | --- | --- |
| Focused game's art | Fills the top of the home, changes with the focus | Behind the home, changes with the focus | Behind the library and the game's page | Blurred and dimmed behind every screen (opacity 0.6), but the home's hero stays on the game to resume whatever the focus |
| Focus | Tile grows a lot, white ring | Tile grows, thick white ring | Tile grows, glow | Ring of 3 in the accent, cover grows to 107 % over 150 ms; tiles of the home do not grow |
| Motion | Springs | Springs | Eased, quick | Eased tweens, no overshoot |
| Shelves | One line of large tiles, the focused one larger | Lines of tiles | Lines of covers | Lines of 248 × 116 tiles on the home, a grid of covers in the library |
| Hints | Bottom right, large | Bottom, large | Bottom bar, large | Bottom left, text of 13, marks of 24 |
| Margins | Wide | Wide (title-safe area) | Medium | 48 at every size: 3 % of a 1080p television |
| Texts | Few, large | Few | Few | Names of 15, second lines of 13 |
| Borders | None | None | Few | Panels and rows outlined in several places |

## 3. Problems, in order

1. **The focus is hard to see from the sofa.** The ring is 3 (3.6 pixels at 1080p) in the
   accent green; on a green cover (« Nébuleuse » in `games-library-dark-1080p`) it disappears.
   The cover grows by 7 %, the home's tiles not at all: the focus on a shelf is a thin line.
2. **The hints are small.** The text is 13 (15.6 pixels at 1080p), the marks 24 with letters of
   12. Consoles draw them about a third larger.
3. **The names under the covers are small.** 15 and 13, i.e. 18 and 15.6 pixels at 1080p: below
   the 20 pixels or so that television guidelines give as a floor for text read from three
   metres.
4. **The margins do not grow with the screen.** 48 at 720p and at 1080p alike. On a television the
   header and the hints hug the edges, where overscan or a bezel cuts them.
5. **The focus snaps.** The growth is a tween of 150 ms that ends flat; the rest of SherlockOS
   uses springs with a slight overshoot (`docs/identity.md`).
6. **The home's hero does not follow the focus.** Moving along « Récents » changes the blurred
   background but not the hero, which keeps the game to resume: the top half of the screen
   speaks of another game than the one focused.
7. **The hero is a card, not the screen.** It is a rounded panel with a border inside the margins
   (`games-home-*`); consoles let the art run to the edges, under the header.
8. **The home's second shelf is cut halfway at 1080p** (« Favoris » in `games-home-dark-1080p`):
   its title shows and the top of its tiles, which reads as a layout error rather than as a hint
   to scroll.
9. **Empty states have no picture.** « Installe ton premier jeu » (`games-home-first-game-*`) is a
   large empty panel; « Aucun téléchargement » is an icon in the middle of an empty screen.
10. **Lines and borders where consoles have none.** « Sur cet ordinateur » on a game's page is an
    outlined panel with dividers; the downloads are outlined rows whose widths differ from row to
    row (« Orbite Basse » is shorter: it has two buttons).
11. **A missing picture is a name on a plain tile.** Fine as a fallback, but with many games
    without art (other launchers, non-Steam games) a shelf becomes a list of grey boxes.
12. **« Accès rapide » cuts its last tools at 1440 × 900** (`games-quick-access-dark-1080p`:
    « Capture » and « Installer Discord » are cut at the bottom). Its rows belong to lot G-12
    (Discord and the launchers kept reachable); noted here, not changed.

## 4. Built in this lot

Low risk: sizes and motion, no change to the focus path, the targets or the texts.

| | Before | After |
| --- | --- | --- |
| Focus ring (`games::RING`) | 3 | 4 |
| Focus growth (`games::FOCUS_SCALE`) | 107 %, covers of the library only | 108 %, the home's tiles too, with the glow |
| Focus motion | Tween of 150 ms, eased out (`FOCUS_GROW`) | Spring `FOCUS_SPRING` (420, 32: damping ratio 0.78, overshoot of about 0.1 %, settled in about 250 ms) |
| Glow under the focus (`games::GLOW`) | 36 | 40 |
| A focused cover at the edge of its line | Cut by the line's edge | Moved in just enough to show whole (`view::grown`) |
| Hints (`HINT_SIZE`, `BUTTON_GLYPH`, `GLYPH_SIZE`, `HINT_GAP`) | 13, marks 24, letters 12, gap 22 | 15, marks 28, letters 13, gap 28 |
| Names under covers and tiles (`NAME_SIZE`, `BADGE_SIZE`) | 15 and 13 | 16 and 14 |
| Margin (`games::margin`) | 48 everywhere | 48 up to 1280 wide, 64 from 1600 wide (a 1080p television), in between on a line: 56 at 1440 × 900 |

720p and the Steam Deck keep their margin of 48 and their layout: one shelf whole under the
hero, six covers across the library. The home's tiles grow into the room taken from the gap
under the shelf's title (`games::tile_lift`), so a shelf keeps its height.

Before and after, captures of the real interface (the visual tests' renders):

| Screen | Before | After |
| --- | --- | --- |
| Home, dark, 1080p | ![](images/console/before-home-dark-1080p.png) | ![](images/console/after-home-dark-1080p.png) |
| Home, light, 720p | ![](images/console/before-home-light-720p.png) | ![](images/console/after-home-light-720p.png) |
| Library, dark, 1080p | ![](images/console/before-library-dark-1080p.png) | ![](images/console/after-library-dark-1080p.png) |
| Library, light, 720p | ![](images/console/before-library-light-720p.png) | ![](images/console/after-library-light-720p.png) |

## 5. Proposed for later lots

In order of value for the effort.

1. **The hero follows the focus** (problem 6). On a shelf, the hero shows the focused game: its
   picture, its name, its line; A still opens the game's page from the tile, and the hero's own
   buttons come back to the game to resume when the focus goes up. Needs a decision: either the
   hero's « Jouer » follows the last tile focused (PS5), or the hero only shows and its buttons
   stay on the game to resume (simpler, but the button then names another game than the picture).
   Touches `App::hero`, `targets`, the tests of the home and about ten references.
2. **A full-bleed hero** (problem 7). The hero's picture runs from the top edge to under the
   first shelf and across the whole width, under the header, fading into the page; no border,
   no radius. The header gets a veil of its own. Before: a rounded card inside the margins.
   After: the screen itself is the game's art, the shelves float over its lower edge.
3. **A focus ring that shows on every picture** (problem 1). The accent ring disappears on green
   art. Proposal: the ring of « Jouer » (cream on the dark page, ink on the light one) with a
   gap of 2 of the page's colour between it and the picture, as the Xbox does. This changes the
   rule « every focusable part has a ring of the accent » of `games.rs`: an author's decision.
4. **Bigger tiles on the home** (problems 3 and 8). Tiles of 300 × 140 at 1080p, the focused one
   of the first shelf larger still (PS5); the second shelf either fully shown or not at all, with
   its title only as a hint.
5. **Fewer borders** (problem 10). « Sur cet ordinateur » as plain rows on the page's veil, no
   panel; the downloads' rows all as wide, the buttons in a column of fixed width.
6. **Empty states with art** (problem 9). The discs of the onboarding (`games::DISCS`) behind
   « Installe ton premier jeu » and « Aucun téléchargement », and the empty hero as tall as a
   full one.
7. **Missing pictures** (problem 11). A tile without art draws the game's name over a gradient
   made from its name's hash in the palette's colours, as the captures' made-up art does, rather
   than a plain box.
8. **Hints on the right** (Big Picture, PS5). Moving the hints to the bottom right frees the
   left for the busy line. Low value, noted for completeness.

## 5b. The settings of the console (lot J-59)

The owner's complaint after the beta 4: the game mode could not join a Wi-Fi network, choose a
headset or see what was left on the disk without going back to the desktop. Every console has
settings of its own; the game mode now has « Paramètres », from « Menu » and from « Accès
rapide » (over a game too), laid out as the Steam Deck's: the sections on the left, their rows
on the right, the panels' rows (G-13), LB RB between sections, B back. A password is typed on a
page of its own, the on-screen keyboard with its symbols (⇧ twice). What it holds, what was left
out and why: `docs/games.md`, « Paramètres ». To keep « Menu » on a 720p screen without
scrolling, « Premiers pas » moved to « Système ».

## 6. What was verified, what was not

- Verified: the visual tests' renders at 1440 × 900, 1920 × 1080 and 1280 × 720, both themes;
  the tests of the home that check that one shelf shows whole under the hero at 720p and that no
  name is cut; the spring's overshoot and settling time (`sherlock-ui` tests).
- Not verified: on a television at three metres, and with a controller in hand. The sizes above
  follow the consoles' habits and the guidelines' floor; they were not measured on a screen.
