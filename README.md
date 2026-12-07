# rcode

Éditeur de code léger et rapide, dans le terminal ou dans une fenêtre. macOS, Linux, Windows.

*A small and fast code editor written in Rust, in the terminal or in a window. The interface is
in French.*

| Commande | Ce qui s'ouvre |
|---|---|
| `rcode` ou `rcode-tui` | L'éditeur dans le terminal |
| `rcode-gui` | L'éditeur dans sa fenêtre (voir [La fenêtre](#la-fenêtre-rcode-gui)) |

- Souris et raccourcis classiques, ou mode Vim
- Explorateur, onglets (déplaçables), écrans divisés, palette de commandes, terminal intégré
- Rouvrir un dossier rend ses onglets, ses divisions et ses curseurs
- Retour à la ligne en option (`Alt+Z`)
- Coloration Tree-sitter : C, C++, Rust, HTML, CSS, JavaScript, TypeScript, TSX, Python, C#,
  Markdown, YAML, XML (dont XAML, AXAML, `.csproj`, SVG) ; les scripts et styles d'une page sont
  colorés aussi
- Web : les couleurs écrites s'affichent dans leur couleur, les balises HTML et XML se ferment seules
- Serveurs de langage : complétion, erreurs, informations au survol, définition, références,
  renommage, corrections rapides, formatage ; `Ctrl` + clic sur un nom mène à sa définition
- Menu contextuel au clic droit : texte, onglets, explorateur, terminal
- Onglets temporaires, comme dans VS Code : un clic dans l'explorateur montre le fichier, un
  double clic le garde
- Recherche de fichiers et de texte dans le projet, remplacement avec aperçu
- Git : branche, lignes modifiées, diff, indexation et commit
- Claude Code, avec votre abonnement, dans un panneau à droite
- Images (PNG, JPEG, GIF, WebP, BMP), réglages en TOML ou dans une fenêtre à part
- 3 thèmes fournis et un marché de 32 autres
- Suggestions de code écrites par Claude, en option (voir plus bas : le code est envoyé à Anthropic)
- Enregistrement automatique en option : `[editor] autosave = true`, après une pause dans la frappe

## Installation

### Homebrew (macOS et Linux)

```sh
brew install erdemm1020/tap/rcode
```

### Programme prêt (Windows, macOS, Linux)

Télécharger l'archive du système dans les
[versions publiées](https://github.com/erdemm1020/rcode/releases/latest), l'extraire et placer
`rcode`, `rcode-tui` et `rcode-gui` dans un dossier du `PATH`. Sous macOS, la fenêtre est
`rcode.app` (à glisser dans Applications) ; `rcode-gui` n'y est qu'un lien vers elle. Les empreintes sont dans `SHA256SUMS`.

| Système | Archive |
|---|---|
| macOS, Apple Silicon | `…-aarch64-apple-darwin.tar.gz` |
| macOS, Intel | `…-x86_64-apple-darwin.tar.gz` |
| Linux x86_64 (glibc 2.35 ou plus) | `…-x86_64-unknown-linux-gnu.tar.gz` |
| Linux ARM 64 (glibc 2.35 ou plus) | `…-aarch64-unknown-linux-gnu.tar.gz` |
| Windows x86_64 | `…-x86_64-pc-windows-msvc.zip` |

Les programmes ne sont pas signés. Sous macOS, après un téléchargement par le navigateur :
`xattr -d com.apple.quarantine rcode`. Windows peut afficher un avertissement SmartScreen.

### Depuis le code source

Avec [Rust](https://rustup.rs) et un compilateur C :

```sh
cargo install --locked --git https://github.com/erdemm1020/rcode rcode       # terminal
cargo install --locked --git https://github.com/erdemm1020/rcode rcode-gui   # fenêtre
```

La fenêtre est longue à compiler. Sous Debian ou Ubuntu, elle demande d'abord : `pkg-config
libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libfontconfig-dev libfreetype-dev
libx11-xcb-dev libxcb1-dev`.

## Mise à jour

```sh
rcode --update          # installation Homebrew
brew upgrade rcode      # la même chose, avec Homebrew seul
```

Pour les autres installations, `rcode --update` indique quoi faire. rcode ne cherche jamais
de nouvelle version tout seul.

## Utilisation

```sh
rcode                    # fichier vide
rcode .                  # ouvrir un dossier
rcode a.rs b.rs          # plusieurs fichiers en onglets
rcode src/main.rs:42     # aller à une ligne
rcode --install-font     # police des icônes (JetBrainsMono Nerd Font)
```

Après l'installation de la police, la choisir dans les réglages du terminal. Sans elle,
désactiver les icônes avec `[ui] icons = false`.

## La fenêtre (`rcode-gui`)

```sh
rcode-gui .              # mêmes arguments que rcode
```

### Application Mac

Sous macOS, la fenêtre est aussi une application `rcode.app`, avec son icône. Elle est dans
l'archive publiée ; avec Homebrew, `cp -R "$(brew --prefix rcode)/rcode.app" /Applications/` ;
depuis le code source, `rcode/scripts/mac-app.sh --install`.

- Lancée du Dock ou du Finder, elle rouvre le dernier dossier et reprend les réglages de votre
  shell (`PATH`…), pour trouver les serveurs de langage, `git` et `claude`.
- On peut lui donner un fichier ou un dossier : glisser sur l'icône, « Ouvrir avec », ou
  `open -a rcode dossier`.
- « Quitter » depuis le Dock demande d'abord, s'il reste du travail non enregistré.
- La variable `ANTHROPIC_API_KEY` des suggestions doit être exportée par le shell : une clé
  donnée seulement au moment de lancer `rcode` n'arrive pas jusqu'à l'application.
- Non notariée : après un téléchargement par le navigateur,
  `xattr -dr com.apple.quarantine rcode.app`.

C'est le même éditeur : mêmes commandes, mêmes raccourcis, même configuration, mêmes thèmes,
même session. Le programme est à part : la version terminal ne grossit pas.

- `Cmd` (macOS) et `Ctrl` marchent sans réglage ; `Cmd+Q` quitte, après confirmation s'il reste
  des modifications. Les accents et les touches mortes sont ceux du système.
- On peut déposer un fichier sur la fenêtre pour l'ouvrir. Une image s'affiche telle quelle.
- Le curseur glisse et les menus apparaissent en fondu ; rien ne bouge quand vous ne faites rien.
- Réglages : `Ctrl+,`, catégorie « Apparence », ou dans la configuration :

```toml
[gui]
font = ""            # vide : une police de code présente sur le système
font_size = 12       # texte du code, 8 à 32
animations = true
```

Il faut une carte graphique (celle intégrée au processeur suffit). Avec la police des icônes
(`rcode --install-font`), les icônes s'affichent.

Limites : lancée d'un terminal par `rcode-gui`, elle l'occupe jusqu'à sa fermeture
(`rcode-gui . &`) ; pas d'icône ni de menu sous Linux et Windows ; jamais essayée à la main sous Linux ni
sous Windows (sous Linux, elle n'a été vue qu'avec un écran Wayland virtuel, pas en X11).

## Raccourcis principaux

Sous macOS, `Cmd` peut remplacer `Ctrl` (voir [Touche Cmd](#touche-cmd-macos)).

| Touches | Action |
|---|---|
| `F1` | Palette : toutes les commandes |
| `Ctrl+,` ou `Maj+F1` | Fenêtre des réglages |
| `Ctrl+S` / `Ctrl+O` / `Ctrl+N` | Enregistrer / ouvrir / nouveau |
| `Ctrl+W` / `Ctrl+Q` | Fermer l'onglet / quitter |
| `Ctrl+P` / `Ctrl+K` | Trouver un fichier / chercher dans le projet |
| `Ctrl+F` / `Ctrl+R` | Chercher / remplacer |
| `Ctrl+B` / `Ctrl+E` | Afficher l'explorateur / y aller |
| `F10` ou `Ctrl+J` | Terminal |
| `F7` / `F8` / `F4` | Diviser à droite / en bas / changer de panneau |
| `Ctrl+Espace` | Complétion |
| `F12` / `Maj+F12` / `F2` | Définition / références / renommer |
| `Ctrl` (ou `Alt`) + clic | Aller à la définition ; sur la définition : les références |
| `Ctrl+T` | Revenir après un saut |
| `Maj+F10` ou clic droit | Menu contextuel |
| `F9` | Diagnostic suivant |
| `Ctrl+G` / `Alt+G` | Diff Git / indexer et commiter |
| `Alt+K` | Informations sur ce qui est sous le curseur |
| `Ctrl+.` ou `Alt+Entrée` | Correction rapide |
| `Alt+Maj+F` | Formater le document |
| `Alt+Z` | Retour à la ligne |
| `Ctrl+Maj+PagePréc` / `PageSuiv` | Déplacer l'onglet |
| `Alt+T` | Marché des thèmes |
| `Alt+C` / `Alt+Maj+C` | Claude Code / lui envoyer la sélection |

Certains terminaux gardent des raccourcis pour eux. Tous se changent dans la configuration.
Sous macOS, les raccourcis avec `Alt` demandent que la touche Option soit transmise comme `Alt`
(Ghostty : `macos-option-as-alt = left`, et l'Option de droite continue d'écrire `{` `[` `|` sur
un clavier français) ; sinon, passer par `F1` ou le clic droit.

### Touche Cmd (macOS)

`Cmd` fait ce que fait `Ctrl`, dans les terminaux qui la transmettent (protocole clavier Kitty :
Ghostty, kitty, WezTerm…). Terminal.app ne la transmet pas.

- Comme sur Mac : `Cmd+G` / `Cmd+Maj+G` occurrence suivante / précédente, `Cmd+Alt+F` remplacer,
  `Cmd+←` / `→` début / fin de ligne, `Cmd+↑` / `↓` début / fin du fichier.
- **Quitter reste `Ctrl+Q`** : `Cmd+Q` ferme le terminal lui-même.
- Dans le terminal intégré, `Cmd` sert à copier (`Cmd+C`), coller (`Cmd+V`), masquer le panneau
  (`Cmd+J`) et ouvrir la palette (`Cmd+Maj+P`) ; `Ctrl+C` interrompt toujours le programme.
- Pour changer : `"cmd+s" = "save"` dans `[keys]`, `"none"` pour retirer.

Ghostty reçoit les touches avant rcode. Sans réglage, `Cmd+S`, `O`, `P`, `B`, `R`, `X`, `C`,
`V`, `Z`, `K`, `J`, `E` et `G` arrivent jusqu'à l'éditeur ; il garde notamment `Cmd+F`, `A`,
`W`, `N`, `T`, `Maj+P`, `,` et les flèches. **Attention** : pour `Cmd+←` il envoie `Ctrl+A` (tout
sélectionner) et pour `Cmd+→` `Ctrl+E` (explorateur). Pour les laisser à rcode, ajouter à la
configuration de Ghostty :

```
keybind = cmd+f=unbind
keybind = cmd+a=unbind
keybind = cmd+shift+p=unbind
keybind = cmd+left=unbind
keybind = cmd+right=unbind
keybind = cmd+up=unbind
keybind = cmd+down=unbind
```

Ces touches ne font alors plus rien de particulier dans le shell (recherche, tout sélectionner,
début et fin de ligne, saut d'invite).

## Souris

- **Survol** : après une courte pause sur un nom, ce que le serveur de langage en dit, et les
  erreurs à cet endroit (`[lsp] hover = false` pour ne pas l'avoir).
- **Glisser un onglet** le déplace.
- **`Ctrl` + survol** : un nom dont la définition est connue, ou un chemin (`#include`, `import`,
  `mod`, lien Markdown), est souligné ; un clic y mène. `Alt` fait la même chose. Sans serveur de
  langage, rcode cherche lui-même la définition dans le projet, par le nom : c'est moins précis
  qu'un serveur (voir plus bas). Un terminal ne signale pas la touche seule : le soulignement
  suit les mouvements de la souris.
- **Clic droit** : un menu selon l'endroit. Dans le texte : définition, références, renommer,
  annuler, couper, copier, coller, chercher, enregistrer. Sur un onglet : fermer les autres,
  diviser, copier le chemin. Dans l'explorateur : ouvrir à côté, créer, renommer, supprimer,
  copier le chemin. Dans le terminal : copier, coller, nouveau, fermer (sauf si le programme
  utilise lui-même la souris). Au clavier : `Maj+F10`, flèches, `Entrée`, `Échap`.
- **Un clic dans l'explorateur** ouvre un onglet temporaire (titre en italique), remplacé par le
  fichier suivant. Il reste après un double clic (sur le fichier ou sur l'onglet), `Entrée` dans
  l'explorateur, une modification, ou `F1`, « Onglet : garder ouvert ». Pour ne pas en avoir :
  `[editor] preview_tabs = false`, ou « Explorateur : aperçu temporaire au simple clic » dans les
  réglages (catégorie Explorateur).

## Configuration

- macOS et Linux : `~/.config/rcode/config.toml`
- Windows : `%APPDATA%\rcode\config.toml`

[config.example.toml](rcode/config.example.toml) liste les réglages et leurs valeurs par défaut.

### Fenêtre des réglages

`Ctrl+,`, `Maj+F1`, ou clic droit, « Réglages… ». Catégories à gauche, réglages à droite,
explication en bas. Chaque changement s'applique et s'enregistre aussitôt ; un point marque ce
qui diffère de l'origine.

| Touches | Action |
|---|---|
| `↑` `↓` (ou `j` `k`) | Choisir |
| `←` `→`, `Entrée`, `Espace` | Changer ; sur un raccourci : saisir la nouvelle touche |
| `Tab` / `Maj+Tab`, `1` à `8` | Changer de catégorie |
| `/` | Chercher dans tous les réglages et raccourcis |
| `r` ou `Suppr` | Revenir à la valeur d'origine |
| `o` | Ouvrir le fichier de configuration |
| `q` ou `Échap` | Fermer |

La souris fonctionne aussi : catégorie, valeur, `‹` `›`, `[×]`.

## Web

HTML, CSS et JavaScript sont colorés sans rien installer, y compris à l'intérieur de
`<script>` et `<style>`. En CSS, HTML, JavaScript et TypeScript, `#ff6347`, `rgb(…)`,
`hsl(…)` et, en CSS, les noms comme `tomato` s'affichent sur leur propre couleur
(`[editor] color_preview = false` pour ne pas le faire ; il faut un terminal en couleurs
24 bits). En HTML, taper `>` ajoute la balise fermante, `Entrée` indente entre les deux, et
`Ctrl` + clic sur un `href` ou un `src` ouvre le fichier.

## Projet

- **Chercher et remplacer** : `Ctrl+K`, puis `Ctrl+R` (ou `F1`, « Projet : chercher et
  remplacer »). Chaque ligne montre l'avant et l'après. `Tab` passe d'un champ à l'autre,
  `Suppr` écarte une ligne, `Alt+Entrée` remplace partout. Les fichiers sont modifiés dans
  l'éditeur, **sans être enregistrés** : chaque changement se relit et s'annule.
- **Git** (`Alt+G`) : `Espace` indexe ou retire un fichier, `a` indexe tout (sauf les
  conflits), `u` retire tout, `Entrée` montre le diff, `c` écrit le message puis `Entrée` fait
  le commit. Les crochets (`hooks`) du dépôt s'exécutent. rcode n'envoie rien : pour `push`,
  passer par le terminal.
- **Session** : `rcode dossier` rouvre les onglets, divisions et curseurs laissés la dernière
  fois (`[editor] restore_session = false` pour ne pas le faire).
- **Corbeille** : un fichier supprimé dans l'explorateur va à la corbeille du système
  (`[explorer] use_trash = false` pour supprimer définitivement).
- **Formater à l'enregistrement** : `[editor] format_on_save = true`, avec un serveur de
  langage qui sait formater.

## Thèmes

`Alt+T`, ou `F1`, « Thèmes : ouvrir le marché ». La liste montre un aperçu de chaque thème.
`Entrée` l'installe et l'utilise, `i` l'installe seulement, `Suppr` deux fois le retire, `/`
cherche, `u` demande à GitHub s'il y en a de nouveaux. Les thèmes installés sont des fichiers
de `themes/`, dans le dossier de configuration, modifiables à volonté ; un fichier existant
n'est jamais écrasé.

Les thèmes du marché reprennent les palettes de : Dracula Theme, Arctic Ice Studio (Nord),
morhetz (Gruvbox), Ethan Schoonover (Solarized), Wimer Hazenberg (Monokai, version de
VS Code), enkia (Tokyo Night), Catppuccin, Rosé Pine, rebelot (Kanagawa), sainnhe
(Everforest), dempfi (Ayu), Primer (GitHub), Sarah Drasner (Night Owl), Material Theme
(Palenight), jolaleye (Horizon), Robb Owen (SynthWave '84) et cocopon (Iceberg). Merci à eux.

## Claude Code

`Alt+C` ouvre [Claude Code](https://code.claude.com) (le programme `claude`, installé à part)
dans un panneau à droite, avec **votre abonnement** : rcode lui retire `ANTHROPIC_API_KEY` et
`ANTHROPIC_AUTH_TOKEN`, et ne touche jamais à vos identifiants. `Alt+Maj+C` (ou clic droit,
« Envoyer à Claude Code ») colle la sélection, ou le nom du fichier, **sans l'envoyer** : vous
complétez puis validez. Dans un dossier nouveau, répondez d'abord à la question de confiance de
Claude Code, puis envoyez. `F4` revient à l'éditeur, `F10` ou `Ctrl+J` masque le panneau.

## Suggestions de Claude

Après une courte pause dans la frappe, rcode peut demander à Claude la suite du code. La
suggestion s'affiche en gris après le curseur : `Tab` l'accepte, `Échap` la refuse, toute autre
frappe l'efface. `F1` propose aussi « IA : suggérer maintenant ».

**C'est désactivé par défaut, et il faut savoir ce que cela envoie.** Une fois activé, à chaque
pause, environ 6000 caractères avant le curseur et 2000 après sont envoyés à l'API d'Anthropic,
avec le nom et le langage du fichier. Les fichiers qui semblent contenir des secrets (`.env`,
`*.pem`, `id_rsa`, noms contenant `secret`, `password`, `credential`, dossiers `.ssh`, `.aws`…)
ne sont jamais envoyés, mais aucun filtre n'est parfait : n'activez pas cette option dans un
projet confidentiel. Relisez ce que vous acceptez.

1. Créer une clé API sur [console.anthropic.com](https://console.anthropic.com). L'abonnement
   Claude ne suffit pas, et l'API est payante à l'usage.
2. La donner par la variable d'environnement `ANTHROPIC_API_KEY` (rcode ne l'écrit jamais dans
   un fichier).
3. Activer : `Ctrl+,`, catégorie « IA », « Suggestions en ligne », ou dans la configuration :

```toml
[ai]
enabled = true
model = "claude-haiku-5-5"   # rapide et économique ; sonnet et opus : plus lents et plus chers
delay = 400                  # millisecondes sans frappe avant de demander
```

Chaque pause coûte une requête : augmentez `delay` pour en envoyer moins. Les requêtes passent
par le programme `curl` du système.

## Serveurs de langage

rcode les utilise s'ils sont installés et dans le `PATH` (avec rustup :
`rustup component add rust-analyzer`) :

| Langage | Serveur |
|---|---|
| Rust | `rust-analyzer` |
| C, C++ | `clangd` |
| JavaScript, TypeScript, TSX | `typescript-language-server` |
| HTML, CSS | `vscode-html-language-server`, `vscode-css-language-server` |
| Python | `pyright-langserver` |
| C# | `csharp-ls` |
| Markdown | `marksman` |
| YAML | `yaml-language-server` |
| XML, XAML | `lemminx` |

Les serveurs du web s'installent avec Node.js :
`npm install -g typescript typescript-language-server vscode-langservers-extracted`.

Git doit aussi être installé pour les fonctions Git.

> Un serveur de langage peut exécuter du code du projet ouvert, et `git` aussi à travers la
> configuration d'un dépôt. Pour un projet auquel vous ne faites pas confiance :
> `[lsp] enabled = false` et `[git] enabled = false`.

## État

Version jeune. Les tests automatiques passent sous macOS, Linux et Windows ; l'éditeur n'a pas
encore été essayé à la main sous Linux ni sous Windows. Les limites connues sont décrites dans
[rcode/CLAUDE.md](rcode/CLAUDE.md). Signaler un problème dans les
[issues](https://github.com/erdemm1020/rcode/issues).

## Développement

```sh
cd rcode
cargo test
cargo clippy --all-targets -- -D warnings
cargo run --bin rcode -- .

cd gui                   # la fenêtre, à part
cargo test
cargo run --release -- ..
```

## Licence

[MIT](LICENSE). Les archives publiées contiennent les licences des dépendances
(`THIRD-PARTY-LICENSES.txt`).
