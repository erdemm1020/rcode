//! Key bindings: `(context, key) -> Action`.
use crate::action::Action;
use crate::config::Config;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::collections::{BTreeMap, HashMap};

mod defaults;
mod names;

use defaults::*;
pub use names::config_name;
use names::{Key, describe, kept_by_terminal, normalize, parse_key};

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

/// Which shortcuts are written beside the commands.
#[derive(Clone, Copy, Default, PartialEq)]
enum Shown {
    #[default]
    Control,
    /// Command, except the keys a terminal keeps for itself.
    Terminal,
    /// A window of our own receives every key.
    Window,
}

pub struct Keymap {
    editor: Table,
    prompt: Table,
    explorer: Table,
    list: Table,
    completion: Table,
    terminal: Table,
    vim: Table,
    shown: Shown,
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
        let (mut list, completion) = (defaults(LIST), defaults(COMPLETION));
        mirror(&mut editor, &config.keys);
        mirror(&mut prompt, &config.prompt_keys);
        mirror(&mut explorer, &config.explorer_keys);
        mirror(&mut list, &BTreeMap::new());
        let mut terminal = defaults(TERMINAL);
        overlay(&mut terminal, &config.terminal_keys, &mut errors);
        let shown = Shown::default();
        (Self { editor, prompt, explorer, list, completion, terminal, vim, shown }, errors)
    }

    pub fn resolve(&self, context: Context, event: KeyEvent) -> Option<Action> {
        let key = normalize(event.code, event.modifiers);
        let ctrl = event.modifiers.contains(KeyModifiers::CONTROL);
        let alt = event.modifiers.contains(KeyModifiers::ALT);
        // Command is never text, nor meant for a program or for Vim.
        let command = event.modifiers.contains(KeyModifiers::SUPER);
        match context {
            Context::VimNormal => {
                if let Some(action) = self.vim.get(&key) {
                    return Some(action.clone());
                }
                if command {
                    return self.editor.get(&key).cloned();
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
            return match command {
                true => bound,
                false => Some(bound.unwrap_or(Action::TerminalKey(event))),
            };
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
        self.best(bound.map(|(key, _)| *key))
    }

    pub fn shortcut(&self, action: &Action) -> Option<String> {
        let tables = [&self.editor, &self.explorer, &self.terminal].into_iter().flatten();
        self.best(tables.filter(|(_, a)| *a == action).map(|(key, _)| *key))
    }

    /// Whether the shortcuts shown are the Command ones.
    pub fn show_command(&mut self, on: bool) {
        self.shown = if on { Shown::Terminal } else { Shown::Control };
    }

    /// The same in a window of our own, `command` telling whether there is one.
    pub fn show_in_window(&mut self, command: bool) {
        self.shown = if command { Shown::Window } else { Shown::Control };
    }

    /// Writes shortcuts as `old` did: a new configuration keeps that.
    pub fn show_like(&mut self, old: &Keymap) {
        self.shown = old.shown;
    }

    /// The key to write: Command when it can be pressed, then the shortest.
    fn best(&self, keys: impl Iterator<Item = Key>) -> Option<String> {
        let ranked = keys.map(|key| {
            let rank = match key.1.contains(KeyModifiers::SUPER) {
                false => 1,
                true if self.shown == Shown::Window => 0,
                true if self.shown == Shown::Terminal && !kept_by_terminal(key) => 0,
                true => 2,
            };
            (rank, describe(key))
        });
        ranked.min_by_key(|(rank, text)| (*rank, text.len(), text.clone())).map(|best| best.1)
    }
}

/// Gives Command what Control does, unless Command already means something else
/// or the user chose for that key. Quitting stays on Control: Command+Q closes
/// the terminal itself. Space is Spotlight's; deleting differs on macOS.
fn mirror(table: &mut Table, user: &BTreeMap<String, String>) {
    let chosen: Vec<Key> = user.keys().filter_map(|text| parse_key(text)).collect();
    let copies: Vec<(Key, Action)> = table
        .iter()
        .filter_map(|(&(code, mods), action)| {
            let left_out = match code {
                KeyCode::Char(c) => c == 'q' || c == ' ' || c.is_ascii_digit(),
                KeyCode::Backspace | KeyCode::Delete => true,
                _ => false,
            };
            let key = (code, (mods - KeyModifiers::CONTROL) | KeyModifiers::SUPER);
            let wanted = mods.contains(KeyModifiers::CONTROL) && !left_out;
            (wanted && !chosen.contains(&key)).then(|| (key, action.clone()))
        })
        .collect();
    for (key, action) in copies {
        table.entry(key).or_insert(action);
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
