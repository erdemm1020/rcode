# rcode

Éditeur de code dans le terminal, léger et rapide. macOS, Linux, Windows.

*A small and fast terminal code editor written in Rust. The interface is in French.*

- Souris et raccourcis classiques, ou mode Vim
- Explorateur, onglets, écrans divisés, palette de commandes, terminal intégré
- Coloration Tree-sitter : C, C++, Rust, JavaScript, TypeScript, TSX, Python, C#, Markdown, YAML
- Serveurs de langage : complétion, erreurs, définition, références, renommage
- Recherche de fichiers et de texte dans le projet, Git (branche, lignes modifiées, diff)
- Images (PNG, JPEG, GIF, WebP, BMP), réglages en TOML ou à l'écran, thèmes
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
| `F1` | Palette : toutes les commandes et les réglages |
| `Ctrl+S` / `Ctrl+O` / `Ctrl+N` | Enregistrer / ouvrir / nouveau |
| `Ctrl+W` / `Ctrl+Q` | Fermer l'onglet / quitter |
| `Ctrl+P` / `Ctrl+K` | Trouver un fichier / chercher dans le projet |
| `Ctrl+F` / `Ctrl+R` | Chercher / remplacer |
| `Ctrl+B` / `Ctrl+E` | Afficher l'explorateur / y aller |
| `F10` ou `Ctrl+J` | Terminal |
| `F7` / `F8` / `F4` | Diviser à droite / en bas / changer de panneau |
| `Ctrl+Espace` | Complétion |
| `F12` / `Maj+F12` / `F2` | Définition / références / renommer |
| `F9` | Diagnostic suivant |
| `Ctrl+G` | Diff Git |

Certains terminaux gardent des raccourcis pour eux. Tous se changent dans la configuration.

## Configuration

- macOS et Linux : `~/.config/rcode/config.toml`
- Windows : `%APPDATA%\rcode\config.toml`

[config.example.toml](TUICode/config.example.toml) liste les réglages et leurs valeurs par défaut.

## Serveurs de langage

rcode les utilise s'ils sont installés et dans le `PATH` :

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
