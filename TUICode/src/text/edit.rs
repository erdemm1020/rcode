use super::Document;
use super::history::{Change, Kind};
use std::ops::Range;

impl Document {
    /// The only way the text changes: the other views' cursors follow.
    fn mutate(&mut self, range: Range<usize>, text: &str) {
        let (start, end) = (range.start, range.end);
        let edit = self.log.begin(&self.rope, start, end);
        self.rope.remove(range);
        self.rope.insert(start, text);
        self.log.finish(&self.rope, edit, text);
        self.revision += 1;
        let inserted = text.chars().count();
        // Added closing characters move with the text, or vanish with it.
        self.added.retain(|&p| p < start || p >= end);
        for pos in &mut self.added {
            if *pos >= end {
                *pos = *pos - (end - start) + inserted;
            }
        }
        for (anchor, head) in self.marks.values_mut() {
            for pos in [anchor, head] {
                if *pos > start {
                    *pos = match *pos >= end {
                        true => *pos - (end - start) + inserted,
                        false => start + inserted,
                    };
                }
            }
        }
    }

    pub(super) fn apply(&mut self, range: Range<usize>, text: &str) -> Change {
        let at = range.start;
        let removed = self.rope.slice(range.clone()).to_string();
        self.mutate(range, text);
        Change { at, removed, inserted: text.to_string() }
    }

    /// Records already applied changes and places the selection at `after`.
    pub(super) fn commit(&mut self, kind: Kind, changes: Vec<Change>, after: (usize, usize)) {
        if changes.is_empty() {
            return;
        }
        self.history.record(kind, changes, (self.anchor, self.head), after);
        (self.anchor, self.head) = after;
        self.goal_col = None;
    }

    fn splice(&mut self, range: Range<usize>, text: &str, kind: Kind) {
        if self.read_only || (range.is_empty() && text.is_empty()) {
            return;
        }
        let end = range.start + text.chars().count();
        let change = self.apply(range, text);
        self.commit(kind, vec![change], (end, end));
    }

    fn target(&self) -> Range<usize> {
        self.selection().unwrap_or(self.head..self.head)
    }

    pub fn replace_range(&mut self, range: Range<usize>, text: &str) {
        self.splice(range, text, Kind::Other);
    }

    pub fn insert_char(&mut self, c: char) {
        let range = self.target();
        // A new word starts a new undo step.
        if !c.is_whitespace() && range.start > 0 && self.rope.char(range.start - 1).is_whitespace()
        {
            self.history.break_group();
        }
        self.splice(range, c.encode_utf8(&mut [0; 4]), Kind::Typing);
    }

    /// Inserts foreign text (paste), converted to this file's line ending.
    pub fn insert_text(&mut self, text: &str) {
        let mut text = text.replace("\r\n", "\n").replace('\r', "\n");
        text = text.replace('\n', self.line_ending.as_str());
        self.splice(self.target(), &text, Kind::Other);
    }

    pub fn backspace(&mut self) {
        match self.selection() {
            Some(r) => self.splice(r, "", Kind::Other),
            None if self.in_added_pair() => {
                self.splice(self.head - 1..self.head + 1, "", Kind::Deleting);
            }
            None => self.splice(self.prev_boundary(self.head)..self.head, "", Kind::Deleting),
        }
    }

    pub fn delete_forward(&mut self) {
        match self.selection() {
            Some(r) => self.splice(r, "", Kind::Other),
            None => self.splice(self.head..self.next_boundary(self.head), "", Kind::Deleting),
        }
    }

    pub fn delete_word_left(&mut self) {
        let range = self.selection().unwrap_or_else(|| self.word_left(self.head)..self.head);
        self.splice(range, "", Kind::Other);
    }

    pub fn delete_word_right(&mut self) {
        let range = self.selection().unwrap_or_else(|| self.head..self.word_right(self.head));
        self.splice(range, "", Kind::Other);
    }

    fn cut_range(&self) -> Range<usize> {
        self.selection().unwrap_or_else(|| {
            let line = self.line_of(self.head);
            let next = (line + 1).min(self.rope.len_lines());
            self.line_start(line)..self.line_start(next)
        })
    }

    /// The selection, or the whole current line when nothing is selected.
    pub fn copy_text(&self) -> String {
        let mut text = self.rope.slice(self.cut_range()).to_string();
        if self.selection().is_none() && !text.ends_with('\n') {
            text.push_str(self.line_ending.as_str());
        }
        text
    }

    pub fn cut(&mut self) -> String {
        let text = self.copy_text();
        self.splice(self.cut_range(), "", Kind::Other);
        text
    }

    /// First and last line touched by the selection or cursor.
    fn selected_lines(&self) -> (usize, usize) {
        let r = self.target();
        let first = self.line_of(r.start);
        let mut last = self.line_of(r.end);
        if last > first && r.end == self.line_start(last) {
            last -= 1;
        }
        (first, last)
    }

    /// Tab: indents a multi-line selection, otherwise inserts up to the next stop.
    pub fn indent(&mut self) {
        if self.read_only {
            return;
        }
        let r = self.target();
        let unit = |col: usize, doc: &Self| match doc.insert_spaces {
            true => " ".repeat(doc.tab_width - col % doc.tab_width),
            false => "\t".to_string(),
        };
        if self.line_of(r.start) == self.line_of(r.end) {
            let text = unit(self.visual_col(r.start), self);
            return self.splice(r, &text, Kind::Other);
        }
        let (first, last) = self.selected_lines();
        let text = unit(0, self);
        let (mut anchor, mut head) = (self.anchor, self.head);
        let mut changes = Vec::new();
        for line in (first..=last).rev() {
            let at = self.line_start(line);
            if at == self.line_end(line) {
                continue;
            }
            changes.push(self.apply(at..at, &text));
            for pos in [&mut anchor, &mut head] {
                if *pos > at {
                    *pos += text.len();
                }
            }
        }
        self.commit(Kind::Other, changes, (anchor, head));
    }

    pub fn outdent(&mut self) {
        if self.read_only {
            return;
        }
        let (first, last) = self.selected_lines();
        let (mut anchor, mut head) = (self.anchor, self.head);
        let mut changes = Vec::new();
        for line in (first..=last).rev() {
            let at = self.line_start(line);
            let prefix = self.line_prefix(line, self.tab_width);
            let n = match prefix.starts_with('\t') {
                true => 1,
                false => prefix.chars().take_while(|&c| c == ' ').count(),
            };
            if n == 0 {
                continue;
            }
            changes.push(self.apply(at..at + n, ""));
            for pos in [&mut anchor, &mut head] {
                *pos -= n.min(pos.saturating_sub(at));
            }
        }
        self.commit(Kind::Other, changes, (anchor, head));
    }

    /// Starts a series of edits to be undone at once; give the result to
    /// `end_group`.
    pub fn begin_group(&mut self) -> usize {
        self.history.break_group();
        self.history.depth()
    }

    pub fn end_group(&mut self, mark: usize) {
        self.history.squash(mark);
    }

    pub fn undo(&mut self) -> bool {
        let Some(t) = self.history.undo() else { return false };
        let selection = t.before;
        let steps: Vec<_> = t
            .changes
            .iter()
            .rev()
            .map(|c| (c.at..c.at + c.inserted.chars().count(), c.removed.clone()))
            .collect();
        self.replay(steps, selection)
    }

    pub fn redo(&mut self) -> bool {
        let Some(t) = self.history.redo() else { return false };
        let selection = t.after;
        let steps: Vec<_> = t
            .changes
            .iter()
            .map(|c| (c.at..c.at + c.removed.chars().count(), c.inserted.clone()))
            .collect();
        self.replay(steps, selection)
    }

    fn replay(&mut self, steps: Vec<(Range<usize>, String)>, selection: (usize, usize)) -> bool {
        for (range, text) in steps {
            self.mutate(range, &text);
        }
        (self.anchor, self.head) = selection;
        self.goal_col = None;
        true
    }
}
