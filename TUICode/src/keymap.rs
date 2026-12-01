//! Key bindings: `(context, key) -> Action`.
use crate::action::Action;
use crate::config::Config;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy, PartialEq)]
pub enum Context {
    Editor,
    /// The three below fall back to the editor bindings.
    Prompt,
    Explorer,
    /// A list to choose from (command palette).
    List,
    /// The completion popup is open.
    Completion,
    /// Keys go to the program, except the few bound here.
    Terminal,
}

type Key = (KeyCode, KeyModifiers);
type Table = HashMap<Key, Action>;

const EDITOR: &[(&str, &str)] = &[
    ("ctrl+s", "save"),
    ("alt+s", "save_as"),
    ("ctrl+shift+s", "save_as"),
    ("ctrl+o", "open"),
    ("ctrl+n", "new"),
    ("ctrl+w", "close"),
    ("ctrl+q", "quit"),
    ("ctrl+pagedown", "next_file"),
    ("f6", "next_file"),
    ("ctrl+pageup", "prev_file"),
    ("shift+f6", "prev_file"),
    ("ctrl+z", "undo"),
    ("ctrl+y", "redo"),
    ("ctrl+shift+z", "redo"),
    ("ctrl+c", "copy"),
    ("ctrl+x", "cut"),
    ("ctrl+v", "paste"),
    ("ctrl+a", "select_all"),
    ("ctrl+f", "find"),
    ("ctrl+r", "replace"),
    ("ctrl+h", "replace"),
    ("f3", "find_next"),
    ("shift+f3", "find_prev"),
    ("enter", "newline"),
    ("shift+enter", "newline"),
    ("backspace", "backspace"),
    ("shift+backspace", "backspace"),
    ("delete", "delete"),
    ("ctrl+backspace", "delete_word_left"),
    ("alt+backspace", "delete_word_left"),
    ("ctrl+delete", "delete_word_right"),
    ("alt+delete", "delete_word_right"),
    ("tab", "indent"),
    ("shift+tab", "outdent"),
    ("esc", "cancel"),
    ("f1", "palette"),
    ("ctrl+g", "git_diff"),
    ("alt+down", "next_change"),
    ("alt+up", "prev_change"),
    ("ctrl+p", "find_file"),
    ("ctrl+k", "search_project"),
    ("ctrl+shift+f", "search_project"),
    ("ctrl+shift+p", "palette"),
    ("ctrl+b", "toggle_explorer"),
    ("ctrl+e", "focus_explorer"),
    ("ctrl+\\", "split_right"),
    // What older terminals send for Ctrl+\ and Ctrl+].
    ("ctrl+4", "split_right"),
    ("ctrl+]", "split_down"),
    ("ctrl+5", "split_down"),
    // Brackets and backslash need several modifiers on some layouts (AZERTY).
    ("f7", "split_right"),
    ("f8", "split_down"),
    ("f4", "next_pane"),
    ("shift+f4", "prev_pane"),
    ("f5", "refresh"),
    ("ctrl+j", "toggle_terminal"),
    ("f10", "toggle_terminal"),
    ("ctrl+alt+right", "wider"),
    ("ctrl+alt+left", "narrower"),
    ("ctrl+alt+up", "taller"),
    ("ctrl+alt+down", "shorter"),
    ("ctrl+space", "complete"),
    ("f12", "goto_definition"),
    ("shift+f12", "find_references"),
    ("f2", "rename_symbol"),
    ("ctrl+t", "go_back"),
    ("f9", "next_diagnostic"),
    ("shift+f9", "prev_diagnostic"),
    // Option+arrows in macOS Terminal.
    ("alt+b", "move_word_left"),
    ("alt+f", "move_word_right"),
];

/// Cursor keys; each is also bound with Shift to the `select_` variant.
const MOTIONS: &[(&str, &str)] = &[
    ("left", "left"),
    ("right", "right"),
    ("up", "up"),
    ("down", "down"),
    ("ctrl+left", "word_left"),
    ("alt+left", "word_left"),
    ("ctrl+right", "word_right"),
    ("alt+right", "word_right"),
    ("home", "home"),
    ("end", "end"),
    ("pageup", "page_up"),
    ("pagedown", "page_down"),
    ("ctrl+home", "doc_start"),
    ("ctrl+end", "doc_end"),
];

const PROMPT: &[(&str, &str)] = &[
    ("enter", "confirm"),
    ("shift+enter", "find_prev"),
    ("down", "find_next"),
    ("up", "find_prev"),
    ("tab", "next_field"),
    ("shift+tab", "next_field"),
    ("ctrl+a", "replace_all"),
    ("alt+enter", "replace_all"),
    ("ctrl+t", "toggle_case"),
    ("alt+c", "toggle_case"),
];

const EXPLORER: &[(&str, &str)] = &[
    ("enter", "confirm"),
    ("a", "new_file"),
    ("f", "new_folder"),
    ("r", "rename"),
    ("f2", "rename"),
    ("d", "delete_entry"),
    ("delete", "delete_entry"),
    (".", "toggle_hidden"),
];

const LIST: &[(&str, &str)] =
    &[("enter", "confirm"), ("ctrl+t", "toggle_case"), ("alt+c", "toggle_case")];

const TERMINAL: &[(&str, &str)] = &[
    ("ctrl+j", "toggle_terminal"),
    ("f10", "toggle_terminal"),
    ("f4", "focus_editor"),
    ("f1", "palette"),
    ("ctrl+pagedown", "next_terminal"),
    ("ctrl+pageup", "prev_terminal"),
    ("shift+pageup", "terminal_page_up"),
    ("shift+pagedown", "terminal_page_down"),
    ("ctrl+shift+c", "copy"),
    ("ctrl+shift+v", "paste"),
    ("ctrl+alt+up", "taller"),
    ("ctrl+alt+down", "shorter"),
];

const COMPLETION: &[(&str, &str)] = &[("enter", "confirm"), ("tab", "confirm")];

fn normalize(code: KeyCode, mods: KeyModifiers) -> Key {
    let mut mods = mods & (KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SHIFT);
    let chord = mods.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
    match code {
        KeyCode::BackTab => (KeyCode::Tab, mods | KeyModifiers::SHIFT),
        KeyCode::Char(c) if chord && c.is_uppercase() => {
            let lower = c.to_lowercase().next().unwrap_or(c);
            (KeyCode::Char(lower), mods | KeyModifiers::SHIFT)
        }
        KeyCode::Char(_) if !chord => {
            mods.remove(KeyModifiers::SHIFT);
            (code, mods)
        }
        _ => (code, mods),
    }
}

/// Parses `"ctrl+shift+z"`, `"f3"`, `"alt+enter"`...
fn parse_key(text: &str) -> Option<Key> {
    let text = text.to_lowercase();
    let mut parts: Vec<&str> = text.split('+').collect();
    let name = parts.pop()?;
    let mut mods = KeyModifiers::NONE;
    for part in parts {
        mods |= match part {
            "ctrl" => KeyModifiers::CONTROL,
            "alt" => KeyModifiers::ALT,
            "shift" => KeyModifiers::SHIFT,
            _ => return None,
        };
    }
    let code = match name {
        "enter" => KeyCode::Enter,
        "esc" => KeyCode::Esc,
        "tab" => KeyCode::Tab,
        "backspace" => KeyCode::Backspace,
        "delete" => KeyCode::Delete,
        "insert" => KeyCode::Insert,
        "left" => KeyCode::Left,
        "right" => KeyCode::Right,
        "up" => KeyCode::Up,
        "down" => KeyCode::Down,
        "home" => KeyCode::Home,
        "end" => KeyCode::End,
        "pageup" => KeyCode::PageUp,
        "pagedown" => KeyCode::PageDown,
        "space" => KeyCode::Char(' '),
        "plus" => KeyCode::Char('+'),
        _ => {
            let mut chars = name.chars();
            let first = chars.next()?;
            match chars.as_str() {
                "" => KeyCode::Char(first),
                n if first == 'f' => KeyCode::F(n.parse().ok().filter(|n| (1..=12).contains(n))?),
                _ => return None,
            }
        }
    };
    Some(normalize(code, mods))
}

pub struct Keymap {
    editor: Table,
    prompt: Table,
    explorer: Table,
    list: Table,
    completion: Table,
    terminal: Table,
}

impl Keymap {
    /// Defaults plus the user's bindings; invalid entries are returned as messages.
    pub fn new(config: &Config) -> (Self, Vec<String>) {
        let mut errors = Vec::new();
        let mut editor = defaults(EDITOR);
        for &(key, motion) in MOTIONS {
            for (key, verb) in [(key.to_string(), "move"), (format!("shift+{key}"), "select")] {
                let action = Action::from_name(&format!("{verb}_{motion}"));
                if let Some((k, a)) = parse_key(&key).zip(action) {
                    editor.insert(k, a);
                }
            }
        }
        let mut prompt = defaults(PROMPT);
        overlay(&mut editor, &config.keys, &mut errors);
        overlay(&mut prompt, &config.prompt_keys, &mut errors);
        let mut explorer = defaults(EXPLORER);
        overlay(&mut explorer, &config.explorer_keys, &mut errors);
        let (list, completion) = (defaults(LIST), defaults(COMPLETION));
        let mut terminal = defaults(TERMINAL);
        overlay(&mut terminal, &config.terminal_keys, &mut errors);
        (Self { editor, prompt, explorer, list, completion, terminal }, errors)
    }

    pub fn resolve(&self, context: Context, event: KeyEvent) -> Option<Action> {
        let key = normalize(event.code, event.modifiers);
        if context == Context::Terminal {
            let bound = self.terminal.get(&key).cloned();
            return Some(bound.unwrap_or(Action::TerminalKey(event)));
        }
        let local = match context {
            Context::Editor | Context::Terminal => None,
            Context::Prompt => Some(&self.prompt),
            Context::Explorer => Some(&self.explorer),
            Context::List => Some(&self.list),
            Context::Completion => Some(&self.completion),
        };
        if let Some(action) = local.and_then(|t| t.get(&key)).or_else(|| self.editor.get(&key)) {
            return Some(action.clone());
        }
        // Ctrl+Alt is how Windows reports AltGr.
        let altgr = event.modifiers.contains(KeyModifiers::CONTROL | KeyModifiers::ALT);
        let plain = (event.modifiers - KeyModifiers::SHIFT).is_empty();
        match event.code {
            KeyCode::Char(c) if plain || altgr => Some(Action::InsertChar(c)),
            _ => None,
        }
    }
}

/// The shortest editor or explorer binding of `action`, for display.
impl Keymap {
    pub fn shortcut(&self, action: &Action) -> Option<String> {
        [&self.editor, &self.explorer, &self.terminal]
            .into_iter()
            .flatten()
            .filter(|(_, a)| *a == action)
            .map(|(key, _)| describe(*key))
            .min_by_key(|text| (text.len(), text.clone()))
    }
}

fn describe((code, mods): Key) -> String {
    let mut text = String::new();
    for (flag, name) in [
        (KeyModifiers::CONTROL, "Ctrl+"),
        (KeyModifiers::ALT, "Alt+"),
        (KeyModifiers::SHIFT, "Shift+"),
    ] {
        if mods.contains(flag) {
            text.push_str(name);
        }
    }
    text + &match code {
        KeyCode::Char(' ') => "Space".into(),
        KeyCode::Char(c) => c.to_uppercase().to_string(),
        KeyCode::F(n) => format!("F{n}"),
        KeyCode::PageUp => "PgUp".into(),
        KeyCode::PageDown => "PgDn".into(),
        other => format!("{other:?}"),
    }
}

fn defaults(list: &[(&str, &str)]) -> Table {
    list.iter().filter_map(|&(key, name)| parse_key(key).zip(Action::from_name(name))).collect()
}

fn overlay(table: &mut Table, user: &BTreeMap<String, String>, errors: &mut Vec<String>) {
    for (text, name) in user {
        let Some(key) = parse_key(text) else {
            errors.push(format!("touche inconnue : {text}"));
            continue;
        };
        if name == "none" {
            table.remove(&key);
        } else if let Some(action) = Action::from_name(name) {
            table.insert(key, action);
        } else {
            errors.push(format!("action inconnue : {name}"));
        }
    }
}
