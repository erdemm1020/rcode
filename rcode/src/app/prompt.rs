//! The input bar at the bottom: file names, search, confirmations.
use super::App;
use crate::action::Action;
use crate::config::home_dir;
use crate::text::Motion;
use std::path::PathBuf;

/// A one-line text input.
#[derive(Default)]
pub struct Field {
    pub text: String,
    /// In chars.
    pub cursor: usize,
}

impl Field {
    pub fn new(text: String) -> Self {
        let cursor = text.chars().count();
        Self { text, cursor }
    }

    pub fn byte_at(&self, chars: usize) -> usize {
        self.text.char_indices().nth(chars).map_or(self.text.len(), |(i, _)| i)
    }

    /// Applies an editing action; true when the text changed.
    pub(super) fn edit(&mut self, action: &Action) -> bool {
        match action {
            Action::InsertChar(c) => self.insert(c.encode_utf8(&mut [0; 4])),
            Action::InsertText(text) => self.insert(text),
            Action::Backspace => self.backspace(),
            Action::Delete => self.delete(),
            Action::Move(motion) => {
                self.move_cursor(*motion);
                return false;
            }
            _ => return false,
        }
        true
    }

    fn insert(&mut self, text: &str) {
        // Terminals often paste line breaks as a lone carriage return.
        let line = text.split(['\r', '\n']).next().unwrap_or("");
        self.text.insert_str(self.byte_at(self.cursor), line);
        self.cursor += line.chars().count();
    }

    fn delete(&mut self) {
        if self.cursor < self.text.chars().count() {
            self.text.remove(self.byte_at(self.cursor));
        }
    }

    fn backspace(&mut self) {
        if self.cursor > 0 {
            self.cursor -= 1;
            self.delete();
        }
    }

    fn move_cursor(&mut self, motion: Motion) {
        let len = self.text.chars().count();
        self.cursor = match motion {
            Motion::Left => self.cursor.saturating_sub(1),
            Motion::Right => len.min(self.cursor + 1),
            Motion::Home => 0,
            Motion::End => len,
            _ => self.cursor,
        };
    }
}

/// What a "yes" will do.
#[derive(Clone)]
pub enum Pending {
    Quit {
        /// Documents with unsaved changes.
        unsaved: usize,
        /// Terminals running a command.
        running: usize,
    },
    CloseTerminal(usize),
    Close,
    ClosePane,
    Overwrite(PathBuf),
    Delete(PathBuf),
}

pub enum PromptKind {
    Open,
    SaveAs,
    Find,
    Replace,
    /// In this folder.
    NewFile(PathBuf),
    NewFolder(PathBuf),
    Rename(PathBuf),
    /// Rename the symbol at this position.
    RenameSymbol(usize),
    /// Vim's `:`.
    VimCommand,
    /// Vim's `/` and `?`, from the position `origin`.
    VimSearch {
        forward: bool,
        origin: usize,
    },
    Confirm(Pending),
}

pub struct Prompt {
    pub kind: PromptKind,
    pub fields: Vec<Field>,
    pub active: usize,
    pub case_sensitive: bool,
    /// Where incremental search starts.
    pub origin: usize,
}

impl Prompt {
    pub fn new(kind: PromptKind) -> Self {
        let count = match kind {
            PromptKind::Replace => 2,
            PromptKind::Confirm(_) => 0,
            _ => 1,
        };
        let fields = (0..count).map(|_| Field::default()).collect();
        Self { kind, fields, active: 0, case_sensitive: false, origin: 0 }
    }

    pub fn is_search(&self) -> bool {
        matches!(self.kind, PromptKind::Find | PromptKind::Replace | PromptKind::VimSearch { .. })
    }
}

fn expand_home(text: &str) -> PathBuf {
    match (text.strip_prefix("~/"), home_dir()) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => PathBuf::from(text),
    }
}

impl App {
    pub(super) fn ask(&mut self, kind: PromptKind) {
        self.prompt = Some(Prompt::new(kind));
    }

    /// Fills the first field of the open input.
    pub(super) fn prefill(&mut self, text: String) {
        if let Some(prompt) = self.prompt.as_mut() {
            prompt.fields[0] = Field::new(text);
        }
    }

    pub(super) fn prompt_action(&mut self, action: Action) {
        use Action::*;
        let Some(prompt) = self.prompt.as_mut() else { return };
        if let PromptKind::Confirm(pending) = &prompt.kind {
            match action {
                InsertChar('o' | 'O' | 'y' | 'Y') => {
                    let pending = pending.clone();
                    self.prompt = None;
                    self.confirmed(pending);
                }
                InsertChar('n' | 'N') | Cancel => self.prompt = None,
                Scroll { .. } | ExplorerScroll(_) | TerminalMouse(_) => self.run(action),
                _ => {}
            }
            return;
        }
        let action = match action {
            Paste => InsertText(self.clipboard.get()),
            other => other,
        };
        match action {
            ToggleCase => prompt.case_sensitive = !prompt.case_sensitive,
            NextField => return prompt.active = (prompt.active + 1) % prompt.fields.len(),
            Cancel => {
                if let PromptKind::VimSearch { origin, .. } = prompt.kind {
                    self.workspace.doc_mut().set_cursor(origin, false);
                }
                return self.prompt = None;
            }
            Confirm => return self.submit(),
            FindNext | FindPrev if prompt.is_search() => {
                return self.search_step(action == FindNext);
            }
            ReplaceAll => return self.replace_all(),
            Find
            | Replace
            | Scroll { .. }
            | ExplorerScroll(_)
            | TerminalMouse(_)
            | ResizeTo { .. } => {
                return self.run(action);
            }
            // These leave the input.
            Quit
            | Palette
            | PlaceCursor { .. }
            | SelectWord(_)
            | SelectLine(_)
            | FocusPane(_)
            | ActivateTab(_)
            | CloseTab(_)
            | ExplorerClick(_)
            | ExplorerKeep(_)
            | KeepTab
            | ActivateTerminal(_)
            | CloseTerminalTab(_)
            | NewTerminal => {
                self.prompt = None;
                return self.run(action);
            }
            other => {
                if !prompt.fields[prompt.active].edit(&other) {
                    return;
                }
            }
        }
        // The query or the case option changed.
        self.incremental_search();
    }

    fn submit(&mut self) {
        let Some(prompt) = &self.prompt else { return };
        match prompt.kind {
            PromptKind::Find => self.search_step(true),
            PromptKind::Replace if prompt.active == 0 => self.search_step(true),
            PromptKind::Replace => self.replace_one(),
            PromptKind::VimSearch { forward, .. } => {
                let Some(prompt) = self.prompt.take() else { return };
                self.vim_search_done(prompt.fields[0].text.clone(), forward);
            }
            PromptKind::Confirm(_) => {}
            // The remaining kinds take one name.
            _ => {
                let Some(mut prompt) = self.prompt.take() else { return };
                let text = std::mem::take(&mut prompt.fields[0].text);
                if text.is_empty() {
                    return;
                }
                match prompt.kind {
                    PromptKind::Open => {
                        self.open_path(&expand_home(&text));
                    }
                    PromptKind::SaveAs => self.save_to(expand_home(&text)),
                    PromptKind::NewFile(base) => self.create_entry(&base, &text, false),
                    PromptKind::NewFolder(base) => self.create_entry(&base, &text, true),
                    PromptKind::Rename(path) => self.rename_entry(&path, &text),
                    PromptKind::RenameSymbol(at) => self.rename_symbol(at, text),
                    PromptKind::VimCommand => self.vim_command(&text),
                    _ => {}
                }
            }
        }
    }
}
