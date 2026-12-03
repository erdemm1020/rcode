use super::history::{History, Sel};
use super::io::Stamp;
use super::layout;
use super::log::{EditLog, TextEdit};
use super::smart::Rules;
use ropey::Rope;
use std::collections::HashMap;
use std::{ops::Range, path::Path, path::PathBuf};
use unicode_segmentation::UnicodeSegmentation;

/// Longest grapheme cluster considered when stepping the cursor.
const WINDOW: usize = 32;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum LineEnding {
    Lf,
    CrLf,
}

impl LineEnding {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lf => "\n",
            Self::CrLf => "\r\n",
        }
    }
}

pub struct Document {
    pub(super) rope: Rope,
    pub(super) path: Option<PathBuf>,
    pub(super) anchor: usize,
    pub(super) head: usize,
    /// Visual column kept across vertical moves.
    pub(super) goal_col: Option<usize>,
    pub(super) history: History,
    pub(super) line_ending: LineEnding,
    pub(super) bom: bool,
    pub(super) disk: Option<Stamp>,
    /// The view owning the current selection, and those of the other views.
    view: Option<usize>,
    pub(super) marks: HashMap<usize, Sel>,
    pub(super) log: EditLog,
    /// Counts modifications of the text.
    pub(super) revision: u64,
    pub(super) saves: u64,
    /// Name of a document that is not a file, shown instead of the path.
    title: Option<String>,
    /// A generated text, which cannot be edited.
    pub(super) read_only: bool,
    /// The file is a picture: its text stays empty and is never written.
    pub(super) image: bool,
    /// Positions of the closing characters the editor added.
    pub(super) added: Vec<usize>,
    /// How typing is helped, according to the language.
    pub rules: Rules,
    pub tab_width: usize,
    pub insert_spaces: bool,
    /// Lines moved by PageUp / PageDown.
    pub page: usize,
    /// Width of the rows long lines are folded into; `None` leaves them whole.
    pub wrap: Option<usize>,
}

impl Document {
    pub fn new(text: &str) -> Self {
        let rope = Rope::from_str(text);
        let crlf = rope.len_lines() > 1 && rope.line(0).to_string().ends_with("\r\n");
        Self {
            rope,
            path: None,
            anchor: 0,
            head: 0,
            goal_col: None,
            history: History::default(),
            line_ending: if crlf { LineEnding::CrLf } else { LineEnding::Lf },
            bom: false,
            disk: None,
            view: None,
            marks: HashMap::new(),
            log: EditLog::default(),
            revision: 0,
            saves: 0,
            title: None,
            read_only: false,
            image: false,
            added: Vec::new(),
            rules: Rules::default(),
            tab_width: 4,
            insert_spaces: true,
            page: 20,
            wrap: None,
        }
    }

    /// A diff to read.
    pub fn diff(title: &str, text: &str) -> Self {
        let mut doc = Self::new(text);
        (doc.title, doc.read_only) = (Some(title.to_string()), true);
        doc
    }

    /// A tab showing a picture.
    pub fn picture(path: &Path) -> Self {
        let mut doc = Self::new("");
        (doc.path, doc.read_only, doc.image) = (Some(path.to_path_buf()), true, true);
        doc.disk = doc.disk_stamp();
        doc
    }

    pub fn is_image(&self) -> bool {
        self.image
    }

    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    pub fn rope(&self) -> &Rope {
        &self.rope
    }

    pub fn text(&self) -> String {
        self.rope.to_string()
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn line_ending(&self) -> LineEnding {
        self.line_ending
    }

    pub fn is_modified(&self) -> bool {
        self.history.is_modified()
    }

    pub fn mark_saved(&mut self) {
        self.history.mark_saved();
    }

    pub fn cursor(&self) -> usize {
        self.head
    }

    pub fn selection(&self) -> Option<Range<usize>> {
        (self.anchor != self.head).then(|| self.anchor.min(self.head)..self.anchor.max(self.head))
    }

    /// Makes the selection that of `view`. A view seen for the first time
    /// starts where the previous one was.
    pub fn focus_view(&mut self, view: usize) {
        if self.view == Some(view) {
            return;
        }
        if let Some(old) = self.view.replace(view) {
            self.marks.insert(old, (self.anchor, self.head));
        }
        if let Some((anchor, head)) = self.marks.remove(&view) {
            (self.anchor, self.head) = (anchor, head);
        }
        self.goal_col = None;
        self.history.break_group();
    }

    pub fn forget_view(&mut self, view: usize) {
        self.marks.remove(&view);
        if self.view == Some(view) {
            self.view = None;
        }
    }

    /// The cursor as the view `view` sees it.
    pub fn cursor_in(&self, view: usize) -> usize {
        match self.marks.get(&view) {
            Some(&(_, head)) if self.view != Some(view) => head.min(self.rope.len_chars()),
            _ => self.head,
        }
    }

    /// Follows a rename on disk.
    pub fn relocate(&mut self, path: PathBuf) {
        self.path = Some(path);
    }

    /// The changes since the last call; `None` means "too many, start over".
    pub fn take_edits(&mut self) -> Option<Vec<TextEdit>> {
        self.log.take()
    }

    /// Changes whenever the text does.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Number of successful saves.
    pub fn save_count(&self) -> u64 {
        self.saves
    }

    pub fn selected_text(&self) -> Option<String> {
        self.selection().map(|r| self.rope.slice(r).to_string())
    }

    pub fn set_cursor(&mut self, pos: usize, extend: bool) {
        self.head = pos.min(self.rope.len_chars());
        if !extend {
            self.anchor = self.head;
        }
        self.goal_col = None;
        self.history.break_group();
        if !self.added.is_empty() {
            let line = self.line_of(self.head);
            let rope = &self.rope;
            self.added.retain(|&p| p < rope.len_chars() && rope.char_to_line(p) == line);
        }
    }

    pub fn line_of(&self, pos: usize) -> usize {
        self.rope.char_to_line(pos.min(self.rope.len_chars()))
    }

    pub fn line_start(&self, line: usize) -> usize {
        self.rope.line_to_char(line)
    }

    /// End of the line's content, before any line ending.
    pub fn line_end(&self, line: usize) -> usize {
        let slice = self.rope.line(line);
        let mut len = slice.len_chars();
        if len > 0 && slice.char(len - 1) == '\n' {
            len -= 1;
            if len > 0 && slice.char(len - 1) == '\r' {
                len -= 1;
            }
        }
        self.line_start(line) + len
    }

    /// At most `max_chars` of the line's content.
    pub fn line_prefix(&self, line: usize, max_chars: usize) -> String {
        let start = self.line_start(line);
        let end = self.line_end(line).min(start.saturating_add(max_chars));
        self.rope.slice(start..end).to_string()
    }

    /// `(line, char column)`, both zero-based.
    pub fn line_col(&self, pos: usize) -> (usize, usize) {
        let line = self.line_of(pos);
        (line, pos - self.line_start(line))
    }

    pub fn visual_col(&self, pos: usize) -> usize {
        let (line, col) = self.line_col(pos);
        layout::col_of(&self.line_prefix(line, col + WINDOW), col, self.tab_width)
    }

    pub fn pos_at_visual(&self, line: usize, col: usize) -> usize {
        let line = line.min(self.rope.len_lines() - 1);
        let prefix = self.line_prefix(line, col.saturating_mul(4).saturating_add(WINDOW));
        self.line_start(line) + layout::char_at_col(&prefix, col, self.tab_width)
    }

    /// Jumps to a one-based line and column, clamped to the text.
    pub fn goto(&mut self, line: usize, col: usize) {
        let line = line.saturating_sub(1).min(self.rope.len_lines() - 1);
        let pos = self.line_start(line).saturating_add(col.saturating_sub(1));
        self.set_cursor(pos.min(self.line_end(line)), false);
    }

    pub(super) fn next_boundary(&self, pos: usize) -> usize {
        let end = self.rope.len_chars().min(pos + WINDOW);
        let window = self.rope.slice(pos..end).to_string();
        window.graphemes(true).next().map_or(pos, |g| pos + g.chars().count())
    }

    pub(super) fn prev_boundary(&self, pos: usize) -> usize {
        if pos == 0 {
            return 0;
        }
        let start = self.line_start(self.line_of(pos - 1)).max(pos.saturating_sub(WINDOW));
        let window = self.rope.slice(start..pos).to_string();
        window.graphemes(true).next_back().map_or(0, |g| pos - g.chars().count())
    }
}
