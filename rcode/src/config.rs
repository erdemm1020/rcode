//! TOML settings.
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub editor: Editor,
    pub ui: Ui,
    pub explorer: Explorer,
    pub lsp: Lsp,
    pub git: Git,
    pub images: Images,
    pub terminal: Terminal,
    pub ai: Ai,
    pub gui: Gui,
    /// `"ctrl+s" = "save"`; the action `"none"` removes a binding.
    pub keys: BTreeMap<String, String>,
    pub prompt_keys: BTreeMap<String, String>,
    pub explorer_keys: BTreeMap<String, String>,
    pub terminal_keys: BTreeMap<String, String>,
    /// Added to the Vim normal mode.
    pub vim_keys: BTreeMap<String, String>,
}

/// The window of `rcode-gui`; the terminal version ignores these.
#[derive(Deserialize, Clone, PartialEq, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Gui {
    /// Empty: a code font found on the system.
    pub font: String,
    pub font_size: u16,
    /// Gliding caret, fading popups.
    pub animations: bool,
}

impl Default for Gui {
    fn default() -> Self {
        Self { font: String::new(), font_size: 12, animations: true }
    }
}

/// Suggestions written by a language model. They send code to a third party.
#[derive(Deserialize, Clone, PartialEq, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Ai {
    pub enabled: bool,
    /// The Claude model asked.
    pub model: String,
    /// Milliseconds without typing before asking.
    pub delay: u32,
}

impl Default for Ai {
    fn default() -> Self {
        Self { enabled: false, model: "claude-haiku-5-5".into(), delay: 400 }
    }
}

#[derive(Deserialize, Clone, PartialEq, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Images {
    /// `auto`, `kitty`, `iterm2`, `sixel`, `halfblocks` or `off`.
    pub protocol: String,
}

impl Default for Images {
    fn default() -> Self {
        Self { protocol: "auto".into() }
    }
}

#[derive(Deserialize, Clone, PartialEq, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Git {
    /// Show the branch, the changed files and lines.
    pub enabled: bool,
}

impl Default for Git {
    fn default() -> Self {
        Self { enabled: true }
    }
}

#[derive(Deserialize, Clone, PartialEq, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Terminal {
    /// Rows of the panel, tab bar included.
    pub height: u16,
    /// Empty: the user's own shell.
    pub shell: String,
    /// The program opened on the right as Claude Code.
    pub claude: String,
}

impl Default for Terminal {
    fn default() -> Self {
        Self { height: 12, shell: String::new(), claude: "claude".into() }
    }
}

#[derive(Deserialize, Clone, PartialEq, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Ui {
    /// Nerd Font icons; text symbols otherwise.
    pub icons: bool,
    /// A built-in theme, or a file in the `themes` folder.
    pub theme: String,
}

impl Default for Ui {
    fn default() -> Self {
        Self { icons: true, theme: "one-dark".into() }
    }
}

#[derive(Deserialize, Clone, PartialEq, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Explorer {
    pub width: u16,
    pub show_hidden: bool,
    /// Deleted files go to the system's trash.
    pub use_trash: bool,
}

impl Default for Explorer {
    fn default() -> Self {
        Self { width: 30, show_hidden: true, use_trash: true }
    }
}

#[derive(Deserialize, Clone, PartialEq, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Lsp {
    /// Start the language servers.
    pub enabled: bool,
    /// Suggest completions while typing.
    pub auto_complete: bool,
    /// Say what is under a resting pointer.
    pub hover: bool,
}

impl Default for Lsp {
    fn default() -> Self {
        Self { enabled: true, auto_complete: true, hover: true }
    }
}

#[derive(Deserialize, Clone, PartialEq, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Editor {
    pub tab_width: usize,
    pub insert_spaces: bool,
    pub line_numbers: bool,
    pub mouse: bool,
    /// Add the closing bracket or quote while typing.
    pub auto_close: bool,
    /// Indent after an opening bracket, and align closing ones.
    pub auto_indent: bool,
    /// Save documents by themselves after a pause in typing.
    pub autosave: bool,
    /// Seconds without typing before an automatic save.
    pub autosave_delay: u32,
    /// A single click in the explorer opens a temporary tab.
    pub preview_tabs: bool,
    /// Format with the language server before saving.
    pub format_on_save: bool,
    /// Opening a folder brings back its tabs and splits.
    pub restore_session: bool,
    /// Fold long lines to the width of their pane.
    pub word_wrap: bool,
    /// Show colour values of web files in their colour.
    pub color_preview: bool,
    /// `classic` or `vim`.
    pub controls: String,
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            tab_width: 4,
            insert_spaces: true,
            line_numbers: true,
            mouse: true,
            auto_close: true,
            auto_indent: true,
            autosave: false,
            autosave_delay: 2,
            preview_tabs: true,
            format_on_save: false,
            word_wrap: false,
            color_preview: true,
            restore_session: true,
            controls: "classic".into(),
        }
    }
}

impl Config {
    pub fn parse(text: &str) -> Result<Self, String> {
        let config: Self = toml::from_str(text).map_err(|e| {
            let line = e.span().map(|s| text[..s.start].matches('\n').count() + 1);
            match line {
                Some(n) => format!("ligne {n} : {}", e.message()),
                None => e.message().to_string(),
            }
        })?;
        if !(1..=16).contains(&config.editor.tab_width) {
            return Err("tab_width doit être entre 1 et 16".into());
        }
        if !(1..=60).contains(&config.editor.autosave_delay) {
            return Err("editor.autosave_delay doit être entre 1 et 60".into());
        }
        if !(8..=32).contains(&config.gui.font_size) {
            return Err("gui.font_size doit être entre 8 et 32".into());
        }
        if config.ai.delay > 5000 {
            return Err("ai.delay doit être entre 0 et 5000".into());
        }
        let model = &config.ai.model;
        let plain = |c: char| c.is_ascii_alphanumeric() || "-._".contains(c);
        if model.is_empty() || model.len() > 64 || !model.chars().all(plain) {
            return Err("ai.model doit être un nom de modèle, comme claude-haiku-5-5".into());
        }
        if !(10..=100).contains(&config.explorer.width) {
            return Err("explorer.width doit être entre 10 et 100".into());
        }
        if !(3..=100).contains(&config.terminal.height) {
            return Err("terminal.height doit être entre 3 et 100".into());
        }
        let protocols = ["auto", "kitty", "iterm2", "sixel", "halfblocks", "off"];
        if !protocols.contains(&config.images.protocol.as_str()) {
            return Err(format!("images.protocol doit valoir : {}", protocols.join(", ")));
        }
        if !["classic", "vim"].contains(&config.editor.controls.as_str()) {
            return Err("editor.controls doit valoir classic ou vim".into());
        }
        Ok(config)
    }

    /// A missing file is not an error; an invalid one yields the defaults and a message.
    pub fn load(path: &Path) -> (Self, Option<String>) {
        let result = match std::fs::read_to_string(path) {
            Ok(text) => Self::parse(&text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Default::default(),
            Err(e) => Err(e.to_string()),
        };
        match result {
            Ok(config) => (config, None),
            Err(e) => (Self::default(), Some(format!("{} : {e}", path.display()))),
        }
    }
}

pub fn home_dir() -> Option<PathBuf> {
    std::env::home_dir()
}

/// `%APPDATA%\rcode\config.toml` on Windows, else `$XDG_CONFIG_HOME` or `~/.config`.
pub fn default_path() -> Option<PathBuf> {
    let var = |name| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let base = if cfg!(windows) {
        var("APPDATA")
    } else {
        var("XDG_CONFIG_HOME").or_else(|| home_dir().map(|h| h.join(".config")))
    };
    Some(base?.join("rcode").join("config.toml"))
}
