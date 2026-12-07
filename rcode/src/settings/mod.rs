//! The settings that the settings screen offers, and writing them to the file.
mod edit;

pub use edit::set_value;

use crate::config::Config;

pub enum Kind {
    Switch(fn(&mut Config) -> &mut bool),
    Number {
        read: fn(&Config) -> i64,
        write: fn(&mut Config, i64),
        min: i64,
        max: i64,
        step: i64,
    },
    /// `extra`: the user's own themes are added to the values.
    Choice {
        value: fn(&mut Config) -> &mut String,
        values: &'static [&'static str],
        extra: bool,
    },
}

/// The pages of the settings window; the last one lists the shortcuts.
pub const CATEGORIES: [&str; 8] = [
    "Éditeur",
    "Apparence",
    "Explorateur",
    "Terminal",
    "Langages",
    "Git et images",
    "IA",
    "Raccourcis",
];

pub struct Setting {
    /// One of `CATEGORIES`.
    pub category: &'static str,
    pub label: &'static str,
    /// One or two sentences under the list.
    pub help: &'static str,
    pub section: &'static str,
    pub key: &'static str,
    pub kind: Kind,
}

impl Setting {
    /// The value as shown on the screen.
    pub fn shown(&self, config: &Config) -> String {
        // The accessors want a mutable configuration: read from a copy.
        let mut copy = config.clone();
        match &self.kind {
            Kind::Switch(value) => if *value(&mut copy) { "oui" } else { "non" }.into(),
            Kind::Number { read, .. } => read(config).to_string(),
            Kind::Choice { value, .. } => value(&mut copy).clone(),
        }
    }

    pub fn switched_on(&self, config: &Config) -> Option<bool> {
        match &self.kind {
            Kind::Switch(value) => Some(*value(&mut config.clone())),
            _ => None,
        }
    }

    /// Gives back the value the editor starts with.
    pub fn reset(&self, config: &mut Config) {
        let mut default = Config::default();
        match &self.kind {
            Kind::Switch(value) => *value(config) = *value(&mut default),
            Kind::Number { read, write, .. } => write(config, read(&default)),
            Kind::Choice { value, .. } => *value(config) = value(&mut default).clone(),
        }
    }

    /// Moves to the next value (or the previous one, with a negative `delta`) and
    /// returns it as written in TOML.
    pub fn change(&self, config: &mut Config, delta: i64, themes: &[String]) -> String {
        match &self.kind {
            Kind::Switch(value) => {
                let value = value(config);
                *value = !*value;
                value.to_string()
            }
            Kind::Number { read, write, min, max, step } => {
                let next = (read(config) + delta * step).clamp(*min, *max);
                write(config, next);
                next.to_string()
            }
            Kind::Choice { value, values, extra } => {
                let mut all: Vec<&str> = values.to_vec();
                if *extra {
                    all.extend(themes.iter().map(String::as_str));
                }
                let value = value(config);
                let here = all.iter().position(|v| v == value).unwrap_or(0) as i64;
                let next = (here + delta).rem_euclid(all.len().max(1) as i64) as usize;
                if let Some(chosen) = all.get(next) {
                    *value = chosen.to_string();
                }
                format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
            }
        }
    }
}

macro_rules! setting {
    ($category:literal, $label:literal, $help:literal, $section:ident, $key:ident, $kind:expr) => {
        Setting {
            category: $category,
            label: $label,
            help: $help,
            section: stringify!($section),
            key: stringify!($key),
            kind: $kind,
        }
    };
}

macro_rules! switch {
    ($category:literal, $label:literal, $section:ident, $key:ident, $help:literal) => {
        setting!($category, $label, $help, $section, $key, Kind::Switch(|c| &mut c.$section.$key))
    };
}

macro_rules! number {
    ($category:literal, $label:literal, $section:ident, $key:ident, $type:ty,
     $min:literal..$max:literal, $step:literal, $help:literal) => {
        setting!(
            $category,
            $label,
            $help,
            $section,
            $key,
            Kind::Number {
                read: |c| c.$section.$key as i64,
                write: |c, v| c.$section.$key = v as $type,
                min: $min,
                max: $max,
                step: $step,
            }
        )
    };
}

macro_rules! choice {
    ($category:literal, $label:literal, $section:ident, $key:ident, $values:expr, $extra:literal,
     $help:literal) => {
        setting!(
            $category,
            $label,
            $help,
            $section,
            $key,
            Kind::Choice { value: |c| &mut c.$section.$key, values: $values, extra: $extra }
        )
    };
}

/// Grouped by category, in the order of the window.
pub const SETTINGS: &[Setting] = &[
    choice!(
        "Éditeur",
        "Contrôles",
        editor,
        controls,
        &["classic", "vim"],
        false,
        "classic : souris et raccourcis habituels. vim : modes et commandes de Vim."
    ),
    number!(
        "Éditeur",
        "Largeur de tabulation",
        editor,
        tab_width,
        usize,
        1..16,
        1,
        "Colonnes d'une tabulation et d'un niveau d'indentation. Un langage peut l'imposer."
    ),
    switch!(
        "Éditeur",
        "Indenter avec des espaces",
        editor,
        insert_spaces,
        "Tab insère des espaces plutôt qu'une tabulation."
    ),
    switch!(
        "Éditeur",
        "Indentation automatique",
        editor,
        auto_indent,
        "Indente après une accolade ouvrante et aligne les fermantes."
    ),
    switch!(
        "Éditeur",
        "Fermeture automatique",
        editor,
        auto_close,
        "Ajoute la parenthèse, l'accolade ou le guillemet fermant."
    ),
    switch!(
        "Éditeur",
        "Numéros de ligne",
        editor,
        line_numbers,
        "Affiche les numéros à gauche du texte."
    ),
    switch!(
        "Éditeur",
        "Souris",
        editor,
        mouse,
        "Désactivée, le terminal reprend la souris : cette fenêtre se ferme au clavier."
    ),
    switch!(
        "Éditeur",
        "Enregistrement automatique",
        editor,
        autosave,
        "Enregistre les fichiers nommés après une pause dans la frappe."
    ),
    number!(
        "Éditeur",
        "Délai avant enregistrement (s)",
        editor,
        autosave_delay,
        u32,
        1..60,
        1,
        "Secondes sans frappe avant l'enregistrement automatique."
    ),
    switch!(
        "Éditeur",
        "Formater à l'enregistrement",
        editor,
        format_on_save,
        "Ctrl+S met le code en forme avec le serveur de langage, puis enregistre."
    ),
    switch!(
        "Éditeur",
        "Retour à la ligne",
        editor,
        word_wrap,
        "Les longues lignes continuent dessous au lieu de sortir de l'écran (Alt+Z)."
    ),
    switch!(
        "Éditeur",
        "Aperçu des couleurs",
        editor,
        color_preview,
        "En CSS, HTML et JavaScript, une couleur écrite s'affiche dans sa couleur."
    ),
    switch!(
        "Éditeur",
        "Retrouver la session",
        editor,
        restore_session,
        "Rouvrir un dossier rend ses onglets, ses divisions et ses curseurs."
    ),
    choice!(
        "Apparence",
        "Thème",
        ui,
        theme,
        &["one-dark", "one-light", "terminal"],
        true,
        "terminal reprend les couleurs du terminal. Vos thèmes : dossier themes."
    ),
    switch!(
        "Apparence",
        "Icônes",
        ui,
        icons,
        "Demande une police Nerd Font : rcode --install-font."
    ),
    number!(
        "Apparence",
        "Fenêtre : taille du texte",
        gui,
        font_size,
        u16,
        8..32,
        1,
        "rcode-gui seulement. La police se choisit dans le fichier : [gui] font."
    ),
    switch!(
        "Apparence",
        "Fenêtre : animations",
        gui,
        animations,
        "rcode-gui seulement : curseur qui glisse et fenêtres en fondu."
    ),
    switch!(
        "Explorateur",
        "Aperçu temporaire au simple clic",
        editor,
        preview_tabs,
        "Un clic montre le fichier dans un onglet en italique ; un double clic le garde."
    ),
    switch!(
        "Explorateur",
        "Fichiers cachés",
        explorer,
        show_hidden,
        "Montre les fichiers dont le nom commence par un point."
    ),
    switch!(
        "Explorateur",
        "Supprimer vers la corbeille",
        explorer,
        use_trash,
        "Un fichier supprimé se récupère dans la corbeille du système. Sinon, perdu."
    ),
    number!(
        "Explorateur",
        "Largeur",
        explorer,
        width,
        u16,
        10..100,
        2,
        "Colonnes de l'explorateur. Sa bordure se glisse aussi à la souris."
    ),
    number!(
        "Terminal",
        "Hauteur du panneau",
        terminal,
        height,
        u16,
        3..100,
        1,
        "Lignes du terminal intégré, onglets compris."
    ),
    switch!(
        "Langages",
        "Serveurs de langage",
        lsp,
        enabled,
        "Complétion, erreurs, renommage. Un serveur peut exécuter du code du projet."
    ),
    switch!(
        "Langages",
        "Complétion pendant la frappe",
        lsp,
        auto_complete,
        "Propose sans attendre Ctrl+Espace."
    ),
    switch!(
        "Langages",
        "Informations au survol",
        lsp,
        hover,
        "La souris arrêtée sur un nom dit son type, sa documentation et ses erreurs."
    ),
    switch!(
        "Git et images",
        "Git",
        git,
        enabled,
        "Branche, lignes modifiées, diff. À couper pour un dépôt auquel vous ne vous fiez pas."
    ),
    choice!(
        "Git et images",
        "Protocole des images",
        images,
        protocol,
        &["auto", "kitty", "iterm2", "sixel", "halfblocks", "off"],
        false,
        "auto interroge le terminal à la première image."
    ),
    switch!(
        "IA",
        "Suggestions en ligne",
        ai,
        enabled,
        "Envoie le code autour du curseur à Claude. Demande ANTHROPIC_API_KEY ; payant."
    ),
    choice!(
        "IA",
        "Modèle Claude",
        ai,
        model,
        &["claude-haiku-5-5", "claude-sonnet-5-5", "claude-opus-5-5"],
        false,
        "haiku : rapide et économique. sonnet et opus : plus lents et plus chers."
    ),
    number!(
        "IA",
        "Délai avant suggestion (ms)",
        ai,
        delay,
        u32,
        0..2000,
        100,
        "Pause dans la frappe avant de demander. Plus long : moins de requêtes."
    ),
];
