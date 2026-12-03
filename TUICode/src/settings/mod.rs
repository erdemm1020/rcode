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

pub struct Setting {
    pub label: &'static str,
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

macro_rules! switch {
    ($label:literal, $section:ident, $key:ident) => {
        Setting {
            label: $label,
            section: stringify!($section),
            key: stringify!($key),
            kind: Kind::Switch(|c| &mut c.$section.$key),
        }
    };
}

macro_rules! number {
    ($label:literal, $section:ident, $key:ident, $type:ty, $min:literal..$max:literal, $step:literal) => {
        Setting {
            label: $label,
            section: stringify!($section),
            key: stringify!($key),
            kind: Kind::Number {
                read: |c| c.$section.$key as i64,
                write: |c, v| c.$section.$key = v as $type,
                min: $min,
                max: $max,
                step: $step,
            },
        }
    };
}

macro_rules! choice {
    ($label:literal, $section:ident, $key:ident, $values:expr, $extra:literal) => {
        Setting {
            label: $label,
            section: stringify!($section),
            key: stringify!($key),
            kind: Kind::Choice { value: |c| &mut c.$section.$key, values: $values, extra: $extra },
        }
    };
}

pub const SETTINGS: &[Setting] = &[
    choice!("Éditeur : contrôles", editor, controls, &["classic", "vim"], false),
    choice!("Apparence : thème", ui, theme, &["one-dark", "one-light", "terminal"], true),
    switch!("Apparence : icônes", ui, icons),
    number!("Éditeur : largeur de tabulation", editor, tab_width, usize, 1..16, 1),
    switch!("Éditeur : indenter avec des espaces", editor, insert_spaces),
    switch!("Éditeur : indentation automatique", editor, auto_indent),
    switch!("Éditeur : fermeture automatique", editor, auto_close),
    switch!("IA : suggestions en ligne (envoie le code à Claude)", ai, enabled),
    choice!(
        "IA : modèle Claude",
        ai,
        model,
        &["claude-haiku-5-5", "claude-sonnet-5-5", "claude-opus-5-5"],
        false
    ),
    number!("IA : délai avant suggestion (ms)", ai, delay, u32, 0..2000, 100),
    switch!("Éditeur : enregistrement automatique", editor, autosave),
    number!("Éditeur : délai avant enregistrement (s)", editor, autosave_delay, u32, 1..60, 1),
    switch!("Explorateur : aperçu temporaire au simple clic", editor, preview_tabs),
    switch!("Éditeur : numéros de ligne", editor, line_numbers),
    switch!("Éditeur : souris", editor, mouse),
    switch!("Explorateur : fichiers cachés", explorer, show_hidden),
    number!("Explorateur : largeur", explorer, width, u16, 10..100, 2),
    number!("Terminal : hauteur", terminal, height, u16, 3..100, 1),
    switch!("Langages : serveurs", lsp, enabled),
    switch!("Langages : complétion pendant la frappe", lsp, auto_complete),
    switch!("Git : activé", git, enabled),
    choice!(
        "Images : protocole",
        images,
        protocol,
        &["auto", "kitty", "iterm2", "sixel", "halfblocks", "off"],
        false
    ),
];
