//! Vim controls: a state machine turning keys into changes of a document.
mod command;
mod keys;
mod motion;
mod normal;
mod object;
mod operator;
mod travel;

pub use command::{Command, parse_command};

use crate::action::Action;
use crate::text::Document;
use ratatui::crossterm::event::KeyEvent;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Mode {
    #[default]
    Normal,
    Insert,
    Visual,
    VisualLine,
}

/// What only the application can do.
pub enum Effect {
    Run(Action),
    /// Insertions to apply again, then `finish_replay`.
    Replay(Vec<Action>),
    CommandLine,
    SearchPrompt {
        forward: bool,
    },
    /// `n` or `N`.
    SearchNext {
        reverse: bool,
    },
    /// A search made here, for `n` to continue.
    Searched {
        query: String,
        forward: bool,
    },
}

#[derive(Clone, Copy, PartialEq)]
enum Operator {
    Delete,
    Change,
    Yank,
    Indent,
    Outdent,
}

/// What the next key completes.
#[derive(Clone, Copy, PartialEq, Default)]
enum Wait {
    #[default]
    Nothing,
    /// After `g`.
    G,
    /// After `f`, `F`, `t` or `T`.
    Find(char),
    Replace,
    /// After `i` or `a` following an operator or in visual mode.
    Object {
        around: bool,
    },
    Register,
    /// After Ctrl+W.
    Window,
}

/// A command being typed.
#[derive(Default)]
struct Pending {
    count: Option<usize>,
    operator: Option<(Operator, usize)>,
    wait: Wait,
    /// `"+` was typed: use the system clipboard.
    clipboard: bool,
    /// What the status bar shows.
    shown: String,
}

#[derive(Default)]
struct Register {
    text: String,
    linewise: bool,
}

/// A change that `.` can make again.
#[derive(Clone, Default)]
struct Change {
    keys: Vec<KeyEvent>,
    typed: Vec<Action>,
}

#[derive(Default)]
pub struct Vim {
    mode: Mode,
    pending: Pending,
    register: Register,
    /// Where the visual selection started.
    anchor: usize,
    /// Column kept by `j` and `k`.
    column: Option<usize>,
    last_find: Option<(char, char)>,
    /// Keys of the command under way.
    keys: Vec<KeyEvent>,
    /// The change being made by an insertion.
    change: Change,
    last: Option<Change>,
    /// Undo history position where the insertion started.
    group: Option<usize>,
    replaying: bool,
}

impl Vim {
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// The command typed so far, such as `2d`.
    pub fn pending(&self) -> &str {
        &self.pending.shown
    }

    pub fn is_visual(&self) -> bool {
        matches!(self.mode, Mode::Visual | Mode::VisualLine)
    }

    /// Enters insert mode; everything until Escape is one undo step.
    fn insert(&mut self, doc: &mut Document) {
        self.group.get_or_insert_with(|| doc.begin_group());
        self.mode = Mode::Insert;
    }

    /// Records an editing action made in insert mode.
    pub fn inserted(&mut self, action: &Action) {
        if self.mode == Mode::Insert && !self.replaying {
            self.change.typed.push(action.clone());
        }
    }

    /// Back to normal mode.
    pub fn escape(&mut self, doc: &mut Document) {
        if self.mode == Mode::Insert {
            if let Some(mark) = self.group.take() {
                doc.end_group(mark);
            }
            if !self.replaying {
                self.last = Some(std::mem::take(&mut self.change));
            }
            let cursor = doc.cursor();
            let start = doc.line_start(doc.line_of(cursor));
            let left = if cursor > start { cursor - 1 } else { cursor };
            doc.set_cursor(left, false);
        }
        self.mode = Mode::Normal;
        self.pending = Pending::default();
        self.keys.clear();
        clamp(doc);
    }

    pub fn finish_replay(&mut self, doc: &mut Document) {
        self.escape(doc);
        self.replaying = false;
    }

    /// Another document gets the keys: `doc`, the one left, if it still exists.
    pub fn leave(&mut self, doc: Option<&mut Document>) {
        match doc {
            Some(doc) => self.escape(doc),
            None => {
                (self.mode, self.group) = (Mode::Normal, None);
                self.pending = Pending::default();
                self.keys.clear();
            }
        }
    }

    /// Puts the normal mode cursor back on a character.
    pub fn settle(&mut self, doc: &mut Document) {
        if self.mode == Mode::Normal && doc.selection().is_none() {
            clamp(doc);
        }
    }

    /// After a click or a drag: a selection becomes a visual one.
    pub fn after_mouse(&mut self, doc: &mut Document) {
        if self.mode == Mode::Insert {
            return;
        }
        match doc.selection() {
            Some(range) => {
                let forward = doc.cursor() == range.end;
                let (first, last) = (range.start, range.end - 1);
                let (anchor, head) = if forward { (first, last) } else { (last, first) };
                self.anchor = anchor;
                self.mode = Mode::Visual;
                doc.set_cursor(head, false);
            }
            None => {
                self.mode = Mode::Normal;
                clamp(doc);
            }
        }
        self.column = None;
    }

    /// The characters highlighted in visual mode.
    pub fn selection(&self, doc: &Document) -> Option<std::ops::Range<usize>> {
        let length = doc.rope().len_chars();
        let (head, anchor) = (doc.cursor(), self.anchor.min(length));
        let (first, last) = (anchor.min(head), anchor.max(head));
        match self.mode {
            Mode::Visual => Some(first..(last + 1).min(length)),
            Mode::VisualLine => {
                let end = doc.line_of(last) + 1;
                Some(doc.line_start(doc.line_of(first))..doc.line_start(end))
            }
            _ => None,
        }
    }
}

/// The last position the normal mode cursor may take on a line.
fn last_of(doc: &Document, line: usize) -> usize {
    let (start, end) = (doc.line_start(line), doc.line_end(line));
    if end > start { end - 1 } else { start }
}

/// In normal mode the cursor sits on a character, not past the line.
fn clamp(doc: &mut Document) {
    let cursor = doc.cursor();
    let last = last_of(doc, doc.line_of(cursor));
    if cursor > last || doc.selection().is_some() {
        doc.set_cursor(cursor.min(last), false);
    }
}
