# rcode

Éditeur de code léger et rapide, dans le terminal (`rcode`, `rcode-tui`) ou dans une fenêtre
(`rcode-gui`, GPUI). Linux, macOS, Windows.

## État

Les 8 phases sont terminées. Lint, tests et build passent sous Linux et Windows (GitHub).
La fenêtre (`gui/`) est publiée depuis la 0.7.0, avec une application macOS : essayée à la
main sous macOS seulement.
Reste surtout : essayer à la main sous Linux et Windows (voir Limites).

## Architecture

Deux crates : `rcode` (la lib, `rcode` et `rcode-tui`) et `gui/` (`rcode-gui`), à part pour
que la version terminal ne grossisse pas (pas de workspace, chacun son `Cargo.lock`).
Le thread principal possède tout l'état :

```
saisie / LSP / PTY / Git / recherche  (threads)
        └── mpsc<Event> ──> App ── keymap ──> Action ──> dispatch ──> rendu ratatui
```

- Fenêtre (`gui/`) : le même `App`. Elle possède un `Terminal<TestBackend>` hors écran,
  `ui::draw_text` y calcule toute la géométrie et n'y dessine que le texte de l'éditeur et du
  terminal ; ces cellules sont peintes en natif, et tout l'habillage est repeint à partir de
  l'état de l'`App` (`ui::shared` donne les textes communs). Même grille de cellules : la souris
  marche sans code de plus. La saisie devient des évènements crossterm donnés à `App::handle`.
  `App::in_window` : onglets sur deux rangées, `Cmd` affiché, pas d'images en cellules, souris
  toujours active, un cran de molette par ligne. Un élément nouveau de l'interface doit être
  dessiné deux fois : `src/ui/` et `gui/src/`.
- Application Mac (`scripts/mac-app.sh`, `gui/src/mac.rs`) : lancée par le système (dans un
  `.app`, sans terminal), elle reprend l'environnement du shell de connexion (3 s au plus) et
  rouvre le dernier dossier (`sessions/last`). GPUI laisse « Quitter » du Dock fermer sans
  rien demander : `mac::guard_quit` ajoute `applicationShouldTerminate:` à sa classe, qui
  refuse tant que `App::would_lose`. Ouvrir par le système passe par `App::open_from_system`,
  qui ne remplace jamais les onglets quand quelque chose serait perdu.
- Taille : `gui.font_size` (12) est celle du code ; l'interface a un point de plus, les icônes
  de l'explorateur cinq. La grille suit le code, donc l'explorateur prend un cinquième de
  colonnes en plus dans la fenêtre (`App::explorer_columns`) ; la largeur gardée reste celle
  du terminal.
- Une image par évènement seulement ; des images de suite uniquement pendant une animation
  (`motion.rs` : curseur 70 ms, fenêtres 110 ms).
- Pas de tokio : `std::thread` + `std::sync::mpsc`. Aucun travail bloquant sur le thread principal.
  Messages : `app::Message`. Threads : lecture du terminal,
  analyse syntaxique, recherche, Git, images, pause du survol, marché en ligne, trois par serveur de langage et trois par terminal
  (écriture, lecture, attente). La boucle appelle `App::tick` chaque seconde.
  Sans `App::attach` rien n'est analysé ; sans `App::set_connector` aucun serveur ne démarre.
- Toute commande est une `Action`. Clavier, souris et palette passent par le même dispatch.
- Keymap : `(contexte, mode, touches) -> Action`, chargée du TOML. Vim = un mode de plus.
- `Cmd` (`SUPER`, `"cmd+..."` dans le TOML) : `keymap::mirror` copie les raccourcis `Ctrl` après
  ceux de l'utilisateur (sauf `q`, espace, chiffres, effacement). Jamais du texte, ni envoyé au
  programme du terminal ou au moteur Vim. Affiché seulement si `App::set_command_key` (macOS et
  protocole Kitty), hors touches que le terminal garde (`names::kept_by_terminal`).
- `text/` ne dépend ni de ratatui ni de crossterm.
- Un document peut être affiché par plusieurs vues : `Document::focus_view` donne à chacune
  son curseur ; toute modification passe par `Document::mutate`, qui décale les autres.
- Onglet temporaire (`editor.preview_tabs`, `workspace/preview.rs`) : seul un clic dans
  l'explorateur en crée un, un seul par panneau. `View` garde la révision à l'ouverture : toute
  modification le rend définitif sans code de plus. Double clic (explorateur ou onglet),
  `Entrée` dans l'explorateur et `keep_tab` le gardent.
- Liens (`app/link.rs`) : `Ctrl` ou `Alt` + survol demande la définition (`Ask::Hover`, erreurs
  muettes, la demande précédente est annulée) et ne souligne que s'il y en a une. La définition
  demandée sur la définition elle-même liste les références.
- Sans serveur, ou s'il ne trouve rien (`app/lookup.rs`) : d'abord le fichier nommé dans la ligne
  (`project/linked.rs` : include, import, `mod`, lien Markdown), puis les définitions lues dans
  les arbres Tree-sitter du projet (`project/definitions.rs`, thread `lookup`, dernier gagne par
  usage). En C et C++, une réponse dans un en-tête est remplacée par l'unique corps trouvé.
- Menu contextuel (`app/menu.rs`, `ui/menu.rs`) : une liste d'`Action` selon la cible ; le menu
  donne d'abord le focus à la cible, puis l'action passe par `run` comme au clavier. Ouvert, il
  passe avant la palette. `Ctrl` + clic droit suit le lien (certains terminaux macOS).
- Syntaxe : `Document` journalise ses changements (`take_edits`), l'arbre est corrigé aussitôt,
  le worker reparse un clone du rope ; un résultat en retard est recalé puis rafraîchi.
- Web : une page est analysée par la grammaire HTML, puis chaque `<script>` et `<style>` par la
  sienne (`syntax/layers.rs`, dans le thread d'analyse ; les arbres suivent les modifications).
  Aperçu des couleurs : `syntax/colors.rs` les trouve, `ui/editor.rs` n'en montre que sur du
  code coloré. Balises fermées et indentation : `text/tags.rs` (`close_tags` du langage).
- Langages et thèmes de l'utilisateur : `languages/<nom>.toml` et `themes/<nom>.toml` dans le
  dossier de configuration, fusionnés clé par clé avec ceux fournis.
- LSP : positions dans l'unité négociée (UTF-8, sinon UTF-16) ; changements incrémentaux tirés
  du journal du document ; une réponse n'est appliquée que si le texte visé n'a pas changé.
- Les tests utilisent un faux serveur en mémoire (`tests/support/fake_lsp.rs`) et un vrai
  `/bin/sh` pour le terminal (Unix). Lancer sous `caffeinate -i` : la veille fausse les délais.
- Un renommage n'écrit jamais sur le disque.
- Chemins : comparer avec `workspace::identity` (jamais `canonicalize` seul, qui ajoute `\\?\`
  sous Windows), y compris dans les tests ; afficher les listes avec `slashed`.
- Recherche : seule la dernière demande compte (numéro partagé) ; le texte non enregistré
  remplace celui du disque.
- Git : `--no-optional-locks` et `core.fsmonitor=false`. Les lignes sont comparées à `HEAD`
  avec le texte de l'éditeur ; le diff ouvert est un document en lecture seule.
- Un fichier changé sur le disque est rechargé s'il n'a pas de modification (annulable),
  sinon signalé une fois.
- Suggestions (`ai/`, `app/suggest.rs`) : désactivées par défaut, car le code part chez un tiers.
  `App::set_ai_backend` choisit qui répond (`ai::claude::complete`, via `curl` : la clé
  `ANTHROPIC_API_KEY` et le code passent par l'entrée standard, jamais par les arguments).
  Le thread attend la pause (`delay`), la dernière demande gagne. Une suggestion n'est valable
  que pour le texte et le curseur demandés (`Spot`). Tab (`Indent`) l'accepte, Échap la refuse.
  Jamais pour un fichier de `ai::allowed` refusé, une sélection, un début de ligne suivi de
  texte, ni hors insertion en mode Vim. Paramètres du modèle : `ai::claude::request_body`
  (pas de `thinking` désactivé hors Haiku 5, sinon l'API répond 400).
- Enregistrement automatique (`autosave`, désactivé par défaut) : `App::tick` compte les secondes
  sans frappe par document (`app/autosave.rs`). Jamais pour un document sans nom, en lecture
  seule, changé sur le disque par un autre, ni pour `config.toml`. Un échec n'est pas retenté
  avant la frappe suivante.
- Redimensionnement : les divisions gardent des poids, les glissements passent par
  `Workspace::resize_border`.
- Saisie : `Document::type_char` (à la main) ferme les paires ; `insert_text` (collage) jamais.
  Règles par langage : `pairs`, `indent_after`, `line_comment`.
- Image : document en lecture seule, texte vide, **jamais écrit**. Le terminal n'est interrogé
  qu'à la première image, thread de saisie en pause (`tui::Gate`).
- Ne jamais appeler `Terminal::clear` ni `cursor::position` : la réponse du terminal serait lue
  par le thread de saisie (plantage). Effacer avec `Clear` puis `swap_buffers`.
- Marché de thèmes (`market/`, `app/market.rs`) : les thèmes de `market/` sont embarqués
  (`bundled.rs`, à tenir égal à l'index) ; produits par `scripts/themes.py`, ne pas les éditer à
  la main. La version en ligne se lit sur la branche `main` par `curl` (`App::set_theme_source`).
  Un thème est validé avant d'être écrit ; un fichier existant n'est jamais écrasé.
- Corbeille : `App::set_trash` (`recycle.rs`), absent des tests. Un échec ne supprime rien.
- Session (`workspace/session.rs`, `app/session.rs`) : JSON par dossier dans `sessions/`,
  écrit à la fermeture et au fil du temps ; les fichiers donnés au lancement passent devant.
- Survol, formatage, corrections (`lsp/features.rs`, `app/info.rs`, `format.rs`, `fixes.rs`) :
  un `applyEdit` du serveur n'est accepté que pendant une commande choisie par l'utilisateur.
  Un serveur muet ne retient pas un enregistrement plus de 3 s.
- Remplacer dans le projet (`app/replace.rs`) : appliqué aux documents, jamais écrit ; tout ou
  rien à la préparation ; refusé tant que la recherche court ou à la limite de résultats.
- Fenêtre Git (`git/panel.rs`, `app/git_panel.rs`) : seul endroit qui écrit dans le dépôt
  (`add`, `reset`, `commit -F -`), noms pris à la lettre, jamais de `push`. Une commande à la
  fois. « Tout indexer » laisse les conflits.
- Retour à la ligne (`text/wrap.rs`, `app/wrap.rs`) : une rangée est une tranche de colonnes de
  sa ligne. Tout passage écran <-> texte passe par `text_rows`, `position_at` et `cell_of` ;
  `Document::wrap` (posé à chaque dessin) fait monter et descendre par rangées. Vim `j`/`k`
  restent par lignes.
- Claude Code (`app/claude.rs`) : un onglet du panneau terminal, affiché à droite. Clé et jeton
  d'API retirés de son environnement. Le texte n'est collé qu'une fois le collage entre
  crochets activé (sinon chaque saut de ligne l'enverrait) et jamais validé.
- Vim : le moteur (`vim/`) agit sur `Document` et renvoie des `Effect` à l'application. En
  mode normal le clavier devient `Action::VimKey`, sauf `[vim_keys]` et les touches à
  modificateur laissées à l'éditeur. En insertion tout passe par les actions habituelles,
  enregistrées pour `.` et annulées d'un bloc (`begin_group`/`end_group`).
- Fenêtre des réglages (`app/settings_window.rs`, `ui/settings.rs`) : les lignes sont recalculées
  à partir de la configuration à chaque usage (`settings_rows`) ; hors recherche, les lettres
  sont des commandes. Un réglage nouveau demande catégorie et aide dans `settings/mod.rs`.
  « Défaut » retire la clé du fichier.
- Réglages : `App::apply_config` est le seul endroit qui applique un changement à chaud. Un
  fichier de configuration invalide n'est jamais réécrit.
- Analyse syntaxique : 5 s au plus la première fois, 250 ms ensuite (`syntax/worker.rs`).
- Aucune couleur en dur dans `ui` (sauf les icônes et l'aperçu des couleurs) : tout vient de
  `Theme`.
- `ui` calcule la géométrie, la rend à `App::set_screen` (défilement, souris), puis dessine.
- Focus : menu > fenêtre Git > marché > réglages > palette > saisie > complétion > éditeur,
  explorateur ou terminal (`Focus`). Chacun a son contexte de raccourcis.
- Terminal : aucun raccourci de l'éditeur sauf la table `terminal_keys`, le reste devient
  `Action::TerminalKey`. La sortie attend dans un tampon borné (le programme patiente) avec un
  seul message en file ; la boucle redessine au moins toutes les 16 ms.
- Rendu des seules lignes visibles. LSP, Tree-sitter, Git, PTY initialisés à la demande.
- Les workers reçoivent un clone du rope (O(1)) et renvoient un résultat versionné ; périmé = ignoré.

## Structure

```
src/
  main.rs, lib.rs, bin/rcode-tui.rs
  launch.rs       démarrage commun aux deux programmes (arguments, `App`)
  cli.rs          arguments (parsés à la main)
  recycle.rs      corbeille du système
  market/         catalogue de thèmes : embarqué, en ligne, installation
  action.rs       enum Action + noms utilisés dans le TOML
  keymap/         raccourcis (mod), defaults, names (lecture et écriture des touches)
  config.rs       TOML
  clipboard.rs    arboard, repli OSC 52 (SSH)
  icons.rs        icônes Nerd Font et repli texte
  fonts.rs        --install-font
  update.rs       --update (Homebrew ; sinon indique quoi faire)
  ai/             suggestions : contexte et fichiers exclus (context), requête Claude et curl
                  (claude), thread qui attend la pause (worker)
  theme.rs        chargement des thèmes
  text/           document, édition, batch, mouvements, historique, recherche, fichiers, colonnes,
                  smart (fermeture automatique, indentation)
  app/            état (mod), dispatch, editor, files, filetree, find, prompt, palette,
                  view (géométrie, défilement), mouse, mouse_terminal, menu, entries, settings_window,
                  link, lookup, tui, syntax (synchronisation, messages),
                  code (requêtes, réponses, diagnostics), completion, navigate, rename, terminal,
                  search, git, resize, watch (fichiers changés sur le disque), pictures,
                  vim, settings, git_panel, market, session, info, format, fixes, replace,
                  wrap, claude, mouse_tabs
  ui/             editor, tabs, explorer, palette, menu, settings, completion, terminal, info,
                  git_panel, market, bars (état, saisie)
  workspace/      modèle sans état d'interface : documents, panneaux, onglets (mod, close, preview),
                  layout (arbre des divisions), paths, explorer, fsops, palette (commandes),
                  session
  syntax/         grammar, language (registre), highlight, layers (langages imbriqués), colors,
                  color_names, state, worker
  lsp/            connection, transport, client (un serveur), manager (documents),
                  requests, receive, protocol, position, uri
  terminal/       pty (threads), screen (vt100, historique, sélection), input (octets), panel
  project/        files (parcours, classement), grep, worker, definitions, linked, lookup
  git/            diff (Myers), repo (commande git), worker
  images/         décodage, détection du protocole, worker
  vim/            moteur : keys, normal, travel, motion, object, operator, command (`:`)
  settings/       liste des réglages, modification du TOML sans perdre les commentaires
languages/*.toml  un fichier par langage : grammaire, indentation, racines, serveur
themes/*.toml     one-dark, one-light, terminal
market/*.toml     thèmes du marché (produits par scripts/themes.py)
tests/            tests d'intégration, un fichier par domaine
gui/macos/        Info.plist, icon.swift (dessine rcode.icns, gardé dans le dépôt)
gui/src/          main (fenêtre, messages), view (état, ordre du dessin), fonts, events,
                  system (fichiers donnés par le système), mac (app : environnement, dossier,
                  « Quitter » du Dock, barre des menus),
                  input (touches, molette), grid, paint, colors (thème -> couleurs), motion,
                  text (cellules), chrome (titre, explorateur, onglets, barres), popups,
                  windows (réglages, Git, thèmes)
config.example.toml  doit rester égal aux valeurs par défaut (testé)
scripts/          release.sh (publier), package.sh, formula.py, third_party.py, version.sh
```

Hors de ce dossier : `../README.md` (public, à tenir à jour avec les raccourcis et les
fonctions), `../LICENSE` (MIT, copie ici) et `../.github/`.

## Choix techniques

| Besoin | Choix |
|---|---|
| TUI | ratatui 0.30, crossterm 0.29 |
| Texte | ropey 1.6 (la 2.0 est en bêta) |
| Config | serde + toml |
| Presse-papiers | arboard |
| Graphèmes, largeurs | unicode-segmentation, unicode-width |
| Syntaxe | tree-sitter direct (incrémental, requêtes sur la zone visible) |
| Grammaires | crates liées statiquement (seul code C) |
| LSP | client maison, serde_json seul (types utiles lus à la main) |
| Terminal | portable-pty + vt100 |
| Recherche | ignore ; recherche de texte et classement maison |
| Git | commande `git` en sous-processus |
| Images | image + ratatui-image 11 (sans chafa) |
| Corbeille | trash 5 (les trois systèmes) |
| Police | `curl` + `tar` du système |
| Fenêtre | `gpui-pre` =0.3.12 (GPUI de Zed publié sur crates.io), sans bibliothèque de composants |

`gpui-pre` reste fixé à 0.3.12 : la 0.3.16 ne compile pas avec Rust stable (1.99). La
fonction `runtime-shaders` (par défaut) évite d'avoir l'outil Metal d'Apple ; les shaders
précompilés (`--no-default-features`) n'ont jamais été essayés.

Toute autre dépendance doit être justifiée. Dépendance ajoutée à la phase qui l'utilise.

## Limites assumées

- Fenêtre sous Linux : compilée, lint et tests passés dans Ubuntu 22.04 (aarch64), affichage et
  frappe vus sous Wayland virtuel (`sway` sans écran, `grim`, `wtype`). Sous X11 virtuel
  (`Xvfb`) la fenêtre reste vide, comme un programme GPUI de 15 lignes : X11 reste à essayer
  sur une vraie machine. Programme de ~43 Mo ; `libxcb` et `libxkbcommon-x11` nécessaires.
  En root, un test du terminal échoue (invite `#`), avant la fenêtre aussi.
- Application Mac : signée pour la machine seulement (pas notariée) ; macOS peut redemander
  l'accès à Documents après une reconstruction. La barre des menus est courte et sans
  raccourcis affichés. Une clé `ANTHROPIC_API_KEY` non exportée par le shell n'y arrive pas.
  Fin de session macOS avec du travail non enregistré : elle est annulée.
- Fenêtre : jamais essayée à la main sous Linux ni Windows ; touches mortes jamais essayées au
  vrai clavier. Lancée d'un terminal, elle l'occupe. Une seule fenêtre par processus. Ni
  icône ni fichier `.desktop` sous Linux, ni icône sous Windows.
- Fenêtre : ~28 Mo sur le disque, ~75 à 95 Mo de mémoire (dont ~40 pour la carte graphique),
  première image en ~90 ms (~190 la première fois), 0,5 à 3 ms par image, moins de 0,5 % du processeur au repos.
  Fichier Rust de 10 Mo : ~320 Mo.
- Fichiers surveillés par examen chaque seconde (pas de notification du système).
- Recherche : 1000 résultats au plus, fichiers de 16 Mo au plus, binaires et non UTF-8 ignorés,
  pas de regex ni de remplacement dans le projet.
- Git : indexation par fichier entier (pas par bloc), ni push, ni branches. Un commit signé
  dont la phrase de passe se demande dans le terminal échoue. Un dépôt non fiable
  peut faire exécuter des commandes par `git` (filtres de sa configuration) :
  `[git] enabled = false`.
- Les tailles réglées à la souris ne sont pas conservées d'une session à l'autre.
- Images : réduites au besoin, jamais agrandies ; GIF : première image ; ni zoom ni SVG.
- Un terminal qui ne répond pas à la question sur les images fait perdre une frappe
  (`[images] protocol = "halfblocks"` l'évite).
- Indentation automatique par caractères, sans analyse : rien pour `return` en Python, etc.
- Terminal : historique de 5000 lignes ; pas de recherche, pas de liens. Les demandes de copie
  des programmes (OSC 52) sont ignorées.
- Détection d'une commande en cours (confirmation avant fermeture) : Unix seulement.
- Un serveur de langage peut exécuter du code du projet (ex. `build.rs` avec rust-analyzer) :
  `[lsp] enabled = false` pour un projet non fiable. Aucun écran de confiance.
- Serveur arrêté : pas de relance automatique (palette : « redémarrer les serveurs »).
- LSP : pas de signatures, ni de renommage de fichiers ; formatage du document entier.
- Fichier > 16 Mo : non envoyé au serveur.
- Aperçus des références lus sur le thread principal (500 lieux, fichiers de 1 Mo au plus).
- C/C++ : sans `compile_commands.json`, clangd peut renommer incomplètement.
- Vim, mode visuel : copier et couper de l'éditeur (`Ctrl` ou `Cmd` + `C`/`X`) prennent la ligne
  entière, pas la sélection (`y`, `d` sont justes).
- Vim : pas de bloc visuel, macros, marques, registres nommés (sauf `"+`), ni d'expressions
  régulières (`/` et `:s` en texte simple) ; `.` ignore un nouveau compteur. La grammaire des
  mouvements et opérateurs est fixe : `[vim_keys]` ajoute des raccourcis, sans la redéfinir.
- Grand fichier avec une erreur de syntaxe près du début (environ 250 Ko et plus) : couleurs
  et erreurs figées jusqu'à ce que le code redevienne valide.
- Sans couleurs : fichier > 16 Mo, ou > 1 Mo avec des lignes de plus de 1000 octets en moyenne
  (sans compter les données : suites de 200 lettres et chiffres ou plus, comme du base64).
- XML : XAML et AXAML sont lus comme du XML ordinaire (pas de lien avec le code C#) ; pas
  d'aperçu des couleurs. La grammaire refuse `<?…?>` suivi de CRLF : `syntax/worker.rs` tait
  cette fausse erreur. Serveur `lemminx` jamais essayé pour de vrai.
- Mémoire des arbres : environ 35 fois la taille du fichier (10 Mo -> 360 Mo).
- C/C++ : les macros peuvent produire de fausses erreurs de syntaxe.
- Markdown : pas de coloration dans les blocs de code.
- Web : tout `<script>` est lu comme du JavaScript, quel que soit son `type` ; blocs de plus
  d'1 Mo ou au-delà de 200 sans couleurs ; pas d'erreurs de syntaxe signalées dans une page ;
  pas de SCSS ni Less ; balises fermées en HTML et XML seulement (pas en JSX). Serveurs HTML et CSS
  jamais essayés pour de vrai.
- Ajouter une grammaire exige de recompiler ; serveur de langage et extensions de fichiers se règlent en TOML.
- UTF-8 uniquement ; les fins de ligne CRLF/LF sont préservées.
- Explorateur : lu à la demande ; relu si un dossier ouvert change (examen chaque seconde).
- Lecture des dossiers et opérations sur fichiers synchrones.
- Suppression toujours confirmée ; corbeille jamais essayée sous Linux ni Windows.
- Liens : le terminal ne signale pas la touche seule, le soulignement n'apparaît ou ne disparaît
  qu'au mouvement de la souris, au clic ou à la frappe suivante.
- Définitions sans serveur : par le nom seul (ni types ni portées), variables locales Rust et
  paramètres ignorés ; fichiers de 1 Mo au plus, 20 000 entrées parcourues au plus,
  `node_modules` et `target` exclus. Plusieurs candidats : liste à choisir.
- Onglet temporaire : un fichier rechargé depuis le disque devient définitif.
- Recherche et « tout remplacer » synchrones (10 Mo : ~60 ms et ~150 ms).
- Une ligne unique de 10 Mo : ~90 ms par déplacement en fin de ligne.
- Pas de regex.
- Retour à la ligne : `Début`/`Fin` vont aux bouts de la ligne entière ; une ligne de plusieurs
  Mo est relue à chaque dessin.
- Claude Code : une question de confiance affichée au premier lancement avale le texte envoyé.
  Passer d'un onglet Claude à un shell déplace le panneau.
- Marché : la mise à jour en ligne n'a que ce qui est poussé sur `main`.
- Linux : compilation, lint et tests passés dans un conteneur Debian (aarch64) ; jamais essayé
  à la main dans un vrai terminal Linux.
- Suggestions : Claude seulement (ni Copilot ni Ollama), première ligne affichée en gris (le
  reste, résumé par « ⏎ +n », est inséré par Tab), une requête à la fois (jusqu'à 20 s, sans
  interruption de `curl`), pas de flux, la suggestion disparaît à la frappe suivante. Jamais
  essayé avec une vraie clé : tests contre un faux serveur seulement.
- Windows : testé sur GitHub seulement, jamais essayé à la main ; les tests du terminal
  intégré sont réservés à Unix. Un collage envoyé comme frappes serait déformé
  par l'indentation et la fermeture automatiques (`auto_indent`, `auto_close`).
- `Ctrl+,` demande aussi le protocole Kitty : repli `Maj+F1`, ou la palette.
- Certains raccourcis (Ctrl+Maj+lettre) exigent le protocole clavier Kitty : prévoir un repli (ex. F1 = palette). Cmd (macOS) n'est transmis que par ces terminaux, et seulement s'ils ne la gardent pas : tout raccourci `Cmd` double un raccourci accessible sans elle. Ghostty transforme `Cmd+←`/`→` en `Ctrl+A`/`E`, indiscernables.

## Conventions

- Nouveau langage intégré : crate dans `grammar.rs`, fichier dans `languages/`, entrée dans
  `language.rs`. Les règles de coloration placées après l'emportent.
- Nouvel élément de thème : `theme!` dans `theme.rs` et les trois fichiers de `themes/`.
- Nouveau réglage : `config.rs`, `config.example.toml`, `settings/mod.rs`, `apply_config`.
- Nouvelle commande : `action.rs`, puis `workspace/palette.rs` si elle est proposée à l'utilisateur.
- Textes de l'interface en français, commentaires du code en anglais.
- Format : `cargo fmt` (voir `rustfmt.toml`).
- Config : `~/.config/rcode/config.toml` (Unix, macOS), `%APPDATA%\rcode\` (Windows).
- Sauvegarde atomique (fichier temporaire + renommage), permissions et liens symboliques conservés.
- Confirmation avant de perdre des modifications ou de supprimer.
- Pas d'`unwrap`/`expect` hors tests ; une erreur s'affiche dans la barre d'état. Le terminal est restauré même en cas de panique.
- Modules petits (~300 lignes max). Tests ciblés, écrits avant le code (`text/`, `cli`, `keymap`, `config`, comportement d'`App`).
- Une phase à la fois : vérifier, mettre à jour ce fichier, expliquer comment tester, s'arrêter.

## Commandes

```sh
cargo check -q
cargo test -q
cargo clippy -q --all-targets -- -D warnings
cargo run -q -- fichier.rs
cargo install --path .        # installe `rcode` et `rcode-tui` dans ~/.cargo/bin
cargo install --path gui      # installe `rcode-gui`
scripts/mac-app.sh --install  # construit `rcode.app` et la copie dans /Applications
```

La fenêtre se vérifie à part, depuis `gui/` : `cargo test`, `cargo clippy --all-targets --
-D warnings`, `cargo run --release -- ..`. Une modification de `src/` peut la casser.

## Intégration continue

`../.github/workflows/rcode.yml` (racine du dépôt) : lint, tests et build `release` sous Linux
et Windows à chaque envoi touchant `rcode/` ; un second travail fait lint et tests de `gui/`
sous Ubuntu, macOS et Windows (bibliothèques : `../.github/linux-gui-deps.sh`). Rust stable le plus récent : un nouveau lint
peut faire échouer sans changement du code. Fins de ligne LF imposées (`.gitattributes`).

## Publication

Dépôt public `erdemm1020/rcode`, formule dans `erdemm1020/homebrew-tap`
(`brew install erdemm1020/tap/rcode`). homebrew-core exige une notoriété que le projet n'a pas.

```sh
scripts/release.sh 0.2.0      # version, tests, tag, construction sur GitHub, formule
```

- Attendre que l'intégration continue soit verte avant de publier. Après un changement des
  paquets ou de leurs dépendances, essayer la construction sans publier :
  `gh workflow run release.yml`.
- Le tag lance `../.github/workflows/release.yml` : 5 cibles, `SHA256SUMS`, version publiée.
  Relancer le script après un échec reprend où il s'est arrêté.
- Programmes non signés. Linux : glibc 2.35 au moins.
- Une archive contient `rcode`, `rcode-gui` et `rcode-tui` (un lien vers `rcode` ; une copie
  sous Windows). Sous macOS, `rcode-gui` est un lien dans `rcode.app`,
  fourni à côté. Le script passe la même version aux deux `Cargo.toml`.
- Toute nouvelle dépendance est ajoutée seule à `THIRD-PARTY-LICENSES.txt` (script) ; refuser
  une licence qui ne permet pas la distribution sous MIT (ex. GPL seule).
- La formule est produite par `scripts/formula.py` : la modifier là, pas dans le tap.

## Avancement

- [x] P1 Édition de base, `rcode` (fichiers), recherche/remplacement, souris, config TOML
- [x] P2 Explorateur, gestion des fichiers, icônes, police, onglets, splits, palette
- [x] P3 Tree-sitter, thèmes, config des langages
- [x] P4 LSP
- [x] P5 Terminal intégré
- [x] P6 Recherche projet, Git ; rechargement automatique, redimensionnement
- [x] P7 Images ; fermeture et indentation automatiques
- [x] P8 Mode Vim, écran de réglages (devenu une fenêtre), optimisation (< 100 ms, fichier 10 Mo)
- [x] Après P8 : thèmes et marché, corbeille, onglets déplaçables, session, survol, formatage,
  corrections, remplacement dans le projet, fenêtre Git, retour à la ligne, Claude Code

Mesures (Apple Silicon, `--release`) : démarrage 5 à 8 ms, frappe sur 10 Mo 5 ms au plus,
processeur au repos moins de 1 %, mémoire 16 Mo (petit fichier) à 550 Mo (10 Mo de Rust).
