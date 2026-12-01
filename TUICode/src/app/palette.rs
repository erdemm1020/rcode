//! The command palette, also used to choose files and places in the code.
use super::Focus;
use super::{App, Field};
use crate::action::Action;
use crate::lsp::position::{Encoding, Position};
use crate::text::Motion;
use crate::workspace::palette::{commands, rank};
use std::path::PathBuf;

pub enum Target {
    Command(Action),
    /// Index in `SETTINGS`.
    Setting(usize),
    /// The shortcut of the action with this name.
    Binding(&'static str),
    File(PathBuf),
    Place {
        path: PathBuf,
        position: Position,
        encoding: Encoding,
    },
}

pub struct Item {
    pub label: String,
    /// A command's shortcut, or a preview of the place.
    pub detail: String,
    pub target: Target,
}

impl Item {
    pub fn new(label: String, detail: String, target: Target) -> Self {
        Self { label, detail, target }
    }

    /// The text searched by the query.
    fn key(&self) -> String {
        match self.target {
            Target::Command(_) | Target::File(_) | Target::Setting(_) | Target::Binding(_) => {
                self.label.clone()
            }
            Target::Place { .. } => format!("{} {}", self.label, self.detail),
        }
    }
}

/// Where the rows come from.
#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    /// A fixed list, filtered here.
    List,
    /// Files of the project, found by the search thread.
    Files,
    /// Lines of the project containing the query.
    Text { case_sensitive: bool },
    /// The settings screen, which stays open while values change.
    Settings,
}

pub struct Palette {
    pub query: Field,
    pub mode: Mode,
    pub items: Vec<Item>,
    /// Indices into `items`, best first.
    pub matches: Vec<usize>,
    pub selected: usize,
    /// First visible match.
    pub top: usize,
    /// State of the search, shown beside the query.
    pub note: String,
    /// Name of the action waiting for its new key.
    pub capture: Option<&'static str>,
    /// Ticket of the search under way.
    pub(super) waiting: Option<u64>,
}

impl Palette {
    /// Filters the rows by `query`.
    pub(super) fn rank(&mut self, query: &str) {
        let keys: Vec<String> = self.items.iter().map(Item::key).collect();
        self.matches = rank(query, keys.iter().map(String::as_str));
        (self.selected, self.top) = (0, 0);
    }
}

impl App {
    pub(super) fn command_items(&self) -> Vec<Item> {
        commands()
            .into_iter()
            .map(|c| {
                let shortcut = self.keymap.shortcut(&c.action).unwrap_or_default();
                Item::new(c.label.to_string(), shortcut, Target::Command(c.action))
            })
            .collect()
    }

    pub(super) fn open_palette(&mut self) {
        self.open_list(self.command_items());
    }

    pub(super) fn open_list(&mut self, items: Vec<Item>) {
        self.close_completion();
        let matches = (0..items.len()).collect();
        self.palette = Some(Palette {
            query: Field::default(),
            mode: Mode::List,
            items,
            matches,
            selected: 0,
            top: 0,
            note: String::new(),
            capture: None,
            waiting: None,
        });
        self.view.follow_list = true;
    }

    fn close_palette(&mut self) {
        self.searcher.cancel();
        self.palette = None;
    }

    pub(super) fn palette_action(&mut self, action: Action) {
        use Action::*;
        let Some(palette) = self.palette.as_mut() else { return };
        self.view.follow_list = true;
        let action = match action {
            Paste => InsertText(self.clipboard.get()),
            other => other,
        };
        if palette.mode == Mode::Settings {
            match action {
                Confirm | Move(Motion::Right) => return self.change_setting(1),
                Move(Motion::Left) => return self.change_setting(-1),
                Delete => return self.reset_binding(),
                PaletteClick(index) => {
                    palette.selected = index;
                    return self.change_setting(1);
                }
                _ => {}
            }
        }
        let count = palette.matches.len().max(1) as isize;
        let step = |from: usize, by: isize| (from as isize + by).rem_euclid(count) as usize;
        match action {
            Move(Motion::Up) => palette.selected = step(palette.selected, -1),
            Move(Motion::Down) => palette.selected = step(palette.selected, 1),
            Move(Motion::PageUp) => palette.selected = palette.selected.saturating_sub(10),
            Move(Motion::PageDown) => {
                palette.selected = (palette.selected + 10).min(count as usize - 1);
            }
            Cancel | Palette => self.close_palette(),
            Confirm => self.run_selected(),
            PaletteClick(index) => {
                palette.selected = index;
                self.run_selected();
            }
            Quit => {
                self.close_palette();
                self.run(Quit);
            }
            ToggleCase => {
                if let Mode::Text { case_sensitive } = &mut palette.mode {
                    *case_sensitive = !*case_sensitive;
                    self.search_text();
                }
            }
            other => {
                if palette.query.edit(&other) {
                    match palette.mode {
                        Mode::List | Mode::Settings => {
                            let query = palette.query.text.clone();
                            palette.rank(&query);
                        }
                        Mode::Files => self.finder_changed(),
                        Mode::Text { .. } => self.search_text(),
                    }
                }
            }
        }
    }

    fn run_selected(&mut self) {
        let Some(palette) = self.palette.as_mut() else { return };
        let Some(&index) = palette.matches.get(palette.selected) else { return };
        let target = palette.items.swap_remove(index).target;
        self.close_palette();
        match target {
            // Only the settings screen has these, and it handles them itself.
            Target::Setting(_) | Target::Binding(_) => {}
            Target::Command(action) => {
                use Action::*;
                // Text commands mean the editor, wherever the palette was opened from.
                if matches!(action, Undo | Redo | Copy | Cut | Paste | SelectAll | Indent | Outdent)
                {
                    self.focus = Focus::Editor;
                }
                self.run(action);
            }
            Target::File(path) => {
                self.open_path(&path);
            }
            Target::Place { path, position, encoding } => {
                self.jump(&path, position, encoding);
                self.view.follow = true;
            }
        }
    }
}
