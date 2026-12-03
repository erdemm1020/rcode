# rcode

Éditeur de code dans le terminal, léger et rapide. macOS, Linux, Windows.

*A small and fast terminal code editor written in Rust. The interface is in French.*

- Souris et raccourcis classiques, ou mode Vim
- Explorateur, onglets, écrans divisés, palette de commandes, terminal intégré
- Coloration Tree-sitter : C, C++, Rust, JavaScript, TypeScript, TSX, Python, C#, Markdown, YAML
- Serveurs de langage : complétion, erreurs, définition, références, renommage ; `Ctrl` + clic
  sur un nom mène à sa définition
- Menu contextuel au clic droit : texte, onglets, explorateur, terminal
- Onglets temporaires, comme dans VS Code : un clic dans l'explorateur montre le fichier, un
  double clic le garde
- Recherche de fichiers et de texte dans le projet, Git (branche, lignes modifiées, diff)
- Images (PNG, JPEG, GIF, WebP, BMP), réglages en TOML ou dans une fenêtre à part, thèmes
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
`rcode` dans un dossier du `PATH`. Les empreintes sont dans `SHA256SUMS`.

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
cargo install --locked --git https://github.com/erdemm1020/rcode rcode
```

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

## Raccourcis principaux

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
| `Ctrl+G` | Diff Git |

Certains terminaux gardent des raccourcis pour eux. Tous se changent dans la configuration.

## Souris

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

[config.example.toml](TUICode/config.example.toml) liste les réglages et leurs valeurs par défaut.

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
| Python | `pyright-langserver` |
| C# | `csharp-ls` |
| Markdown | `marksman` |
| YAML | `yaml-language-server` |

Git doit aussi être installé pour les fonctions Git.

> Un serveur de langage peut exécuter du code du projet ouvert, et `git` aussi à travers la
> configuration d'un dépôt. Pour un projet auquel vous ne faites pas confiance :
> `[lsp] enabled = false` et `[git] enabled = false`.

## État

Version jeune. Les tests automatiques passent sous macOS, Linux et Windows ; l'éditeur n'a pas
encore été essayé à la main sous Linux ni sous Windows. Les limites connues sont décrites dans
[TUICode/CLAUDE.md](TUICode/CLAUDE.md). Signaler un problème dans les
[issues](https://github.com/erdemm1020/rcode/issues).

## Développement

```sh
cd TUICode
cargo test
cargo clippy --all-targets -- -D warnings
```

## Licence

[MIT](LICENSE). Les archives publiées contiennent les licences des dépendances
(`THIRD-PARTY-LICENSES.txt`).
