//! Colours, read from TOML.
use ratatui::style::{Color, Modifier, Style};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;
use toml::{Table, Value};

pub const BUILTIN: &[(&str, &str)] = &[
    ("one-dark", include_str!("../themes/one-dark.toml")),
    ("one-light", include_str!("../themes/one-light.toml")),
    ("terminal", include_str!("../themes/terminal.toml")),
];
const DEFAULT: &str = "one-dark";

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct File {
    /// A built-in theme providing what this one leaves out.
    inherits: Option<String>,
    ui: Table,
    syntax: Table,
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct Detail {
    fg: Option<String>,
    bg: Option<String>,
    bold: bool,
    italic: bool,
    underline: bool,
}

macro_rules! theme {
    ($($field:ident),*) => {
        pub struct Theme {
            $(pub $field: Style,)*
            syntax: HashMap<String, Style>,
        }

        impl Theme {
            fn plain() -> Self {
                Theme { $($field: Style::new(),)* syntax: HashMap::new() }
            }

            fn build(ui: Table, syntax: Table) -> Result<Self, String> {
                let mut theme = Self::plain();
                for (key, value) in ui {
                    let style = style(&key, value)?;
                    match key.as_str() {
                        $(stringify!($field) => theme.$field = style,)*
                        _ => return Err(format!("élément inconnu : {key}")),
                    }
                }
                for (key, value) in syntax {
                    let style = style(&key, value)?;
                    theme.syntax.insert(key, style);
                }
                Ok(theme)
            }
        }
    };
}

theme!(
    text,
    current_line,
    gutter,
    gutter_current,
    selection,
    search_match,
    status,
    label,
    hint,
    separator,
    tab_bar,
    tab_shown,
    tab_focused,
    panel,
    panel_root,
    panel_selected,
    panel_focused,
    popup,
    popup_border,
    error,
    error_gutter,
    warning,
    warning_gutter,
    information,
    git_added,
    git_modified,
    git_deleted,
    ghost,
    link
);

fn color(text: &str) -> Result<Color, String> {
    text.parse().map_err(|_| format!("couleur invalide : {text}"))
}

/// `"#rrggbb"` or `{ fg, bg, bold, italic, underline }`.
fn style(key: &str, value: Value) -> Result<Style, String> {
    let detail = match value {
        Value::String(fg) => Detail { fg: Some(fg), ..Detail::default() },
        other => other.try_into().map_err(|e| format!("{key} : {}", e.message()))?,
    };
    let mut style = Style::new();
    if let Some(fg) = detail.fg {
        style = style.fg(color(&fg)?);
    }
    if let Some(bg) = detail.bg {
        style = style.bg(color(&bg)?);
    }
    for (wanted, modifier) in [
        (detail.bold, Modifier::BOLD),
        (detail.italic, Modifier::ITALIC),
        (detail.underline, Modifier::UNDERLINED),
    ] {
        if wanted {
            style = style.add_modifier(modifier);
        }
    }
    Ok(style)
}

fn parse(text: &str) -> Result<File, String> {
    toml::from_str(text).map_err(|e| e.message().to_string())
}

fn builtin(name: &str) -> Option<&'static str> {
    BUILTIN.iter().find(|b| b.0 == name).map(|b| b.1)
}

/// The theme made of a user's file over the built-in one of its name, or over
/// the parent it asks for.
fn merge(base: Option<&str>, user: Option<File>) -> Result<Theme, String> {
    let base = match (base, &user) {
        (Some(text), _) => text,
        (None, Some(user)) => {
            let parent = user.inherits.as_deref().unwrap_or(DEFAULT);
            builtin(parent).ok_or_else(|| format!("thème parent inconnu : {parent}"))?
        }
        (None, None) => return Err("thème introuvable".into()),
    };
    let mut theme = parse(base)?;
    if let Some(user) = user {
        theme.ui.extend(user.ui);
        theme.syntax.extend(user.syntax);
    }
    Theme::build(theme.ui, theme.syntax)
}

fn resolve(name: &str, folder: Option<&Path>) -> Result<Theme, String> {
    if name.contains(['/', '\\']) || name.contains("..") {
        return Err("nom de thème invalide".into());
    }
    let path = folder.map(|f| f.join(format!("{name}.toml")));
    let user = match path.filter(|p| p.exists()) {
        Some(path) => Some(parse(&std::fs::read_to_string(path).map_err(|e| e.to_string())?)?),
        None => None,
    };
    merge(builtin(name), user)
}

impl Theme {
    /// A theme from the text of a file, as it would be once installed.
    pub fn from_text(text: &str) -> Result<Self, String> {
        merge(None, Some(parse(text)?))
    }

    /// The theme `name`; on failure, the default one and a message.
    pub fn load(name: &str, folder: Option<&Path>) -> (Self, Option<String>) {
        match resolve(name, folder) {
            Ok(theme) => (theme, None),
            Err(e) => (Self::default(), Some(format!("Thème {name} : {e}"))),
        }
    }

    /// Style of a capture; `"a.b.c"` falls back to `"a.b"`, then `"a"`.
    pub fn syntax(&self, mut capture: &str) -> Style {
        loop {
            if let Some(style) = self.syntax.get(capture) {
                return *style;
            }
            match capture.rsplit_once('.') {
                Some((prefix, _)) => capture = prefix,
                None => return Style::new(),
            }
        }
    }
}

impl Default for Theme {
    fn default() -> Self {
        // The built-in file is checked by the tests; unstyled if it were broken.
        resolve(DEFAULT, None).unwrap_or_else(|_| Self::plain())
    }
}
