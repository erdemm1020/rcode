//! Key bindings: `(context, key) -> Action`.
use crate::action::Action;
use crate::config::Config;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::collections::{BTreeMap, HashMap};

mod defaults;
mod names;

use defaults::*;
pub use names::config_name;
use names::{Key, describe, normalize, parse_key};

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
    /// Vim normal and visual modes: plain keys go to the engine.
    VimNormal,
    /// Vim insert mode: the editor's keys, and Escape for the engine.
    VimInsert,
}

type Table = HashMap<Key, Action>;

pub struct Keymap {
    editor: Table,
    prompt: Table,
    explorer: Table,
    list: Table,
    completion: Table,
    terminal: Table,
    vim: Table,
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
        if config.editor.controls == "vim" {
            explorer.extend(defaults(VIM_EXPLORER));
        }
        let mut vim = defaults(VIM);
        overlay(&mut vim, &config.vim_keys, &mut errors);
        overlay(&mut explorer, &config.explorer_keys, &mut errors);
        let (list, completion) = (defaults(LIST), defaults(COMPLETION));
        let mut terminal = defaults(TERMINAL);
        overlay(&mut terminal, &config.terminal_keys, &mut errors);
        (Self { editor, prompt, explorer, list, completion, terminal, vim }, errors)
    }

    pub fn resolve(&self, context: Context, event: KeyEvent) -> Option<Action> {
        let key = normalize(event.code, event.modifiers);
        let ctrl = event.modifiers.contains(KeyModifiers::CONTROL);
        let alt = event.modifiers.contains(KeyModifiers::ALT);
        match context {
            Context::VimNormal => {
                if let Some(action) = self.vim.get(&key) {
                    return Some(action.clone());
                }
                let engine =
                    ctrl && !alt && matches!(event.code, KeyCode::Char(c) if VIM_CTRL.contains(c));
                if !engine && (ctrl || alt || matches!(event.code, KeyCode::F(_))) {
                    if let Some(action) = self.editor.get(&key) {
                        return Some(action.clone());
                    }
                    // AltGr types characters Vim needs, such as braces.
                    let typed = ctrl && alt && matches!(event.code, KeyCode::Char(_));
                    return typed.then_some(Action::VimKey(event));
                }
                return Some(Action::VimKey(event));
            }
            Context::VimInsert => {
                let leave = event.code == KeyCode::Esc
                    || (ctrl && !alt && matches!(event.code, KeyCode::Char('c' | '[')));
                return match leave {
                    true => Some(Action::VimKey(event)),
                    false => self.resolve(Context::Editor, event),
                };
            }
            _ => {}
        }
        if context == Context::Terminal {
            let bound = self.terminal.get(&key).cloned();
            return Some(bound.unwrap_or(Action::TerminalKey(event)));
        }
        let local = match context {
            Context::Editor | Context::Terminal | Context::VimNormal | Context::VimInsert => None,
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
    /// The editor keys running the action called `name`, as written in the
    /// configuration.
    pub fn keys_of(&self, name: &str) -> Vec<String> {
        let Some(action) = Action::from_name(name) else { return Vec::new() };
        let mut keys: Vec<String> = self
            .editor
            .iter()
            .filter(|(_, bound)| **bound == action)
            .filter_map(|(&(code, mods), _)| config_name(KeyEvent::new(code, mods)))
            .collect();
        keys.sort();
        keys
    }

    /// The binding of `action` while the terminal has the keys.
    pub fn terminal_shortcut(&self, action: &Action) -> Option<String> {
        let bound = self.terminal.iter().filter(|(_, a)| *a == action);
        bound.map(|(key, _)| describe(*key)).min_by_key(|text| (text.len(), text.clone()))
    }

    pub fn shortcut(&self, action: &Action) -> Option<String> {
        [&self.editor, &self.explorer, &self.terminal]
            .into_iter()
            .flatten()
            .filter(|(_, a)| *a == action)
            .map(|(key, _)| describe(*key))
            .min_by_key(|text| (text.len(), text.clone()))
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
