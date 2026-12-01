use super::history::{Change, Kind};
use super::{Document, search};
use ropey::Rope;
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

    fn apply(&mut self, range: Range<usize>, text: &str) -> Change {
        let at = range.start;
        let removed = self.rope.slice(range.clone()).to_string();
        self.mutate(range, text);
        Change { at, removed, inserted: text.to_string() }
    }

    /// Records already applied changes and places the selection at `after`.
    fn commit(&mut self, kind: Kind, changes: Vec<Change>, after: (usize, usize)) {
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

    pub fn newline(&mut self) {
        let range = self.target();
        let start = self.line_start(self.line_of(range.start));
        let indent: String = self
            .rope
            .slice(start..range.start)
            .chars()
            .take_while(|&c| c == ' ' || c == '\t')
            .collect();
        let text = format!("{}{indent}", self.line_ending.as_str());
        self.splice(range, &text, Kind::Other);
    }

    pub fn backspace(&mut self) {
        match self.selection() {
            Some(r) => self.splice(r, "", Kind::Other),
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

    /// Applies edits given in positions of the current text, as one undo step.
    /// The cursor goes after edit `cursor_at`, else stays on the same text.
    /// Returns false, changing nothing, if two edits overlap.
    pub fn apply_edits(
        &mut self,
        edits: Vec<(Range<usize>, String)>,
        cursor_at: Option<usize>,
    ) -> bool {
        let len = self.rope.len_chars();
        let mut order: Vec<usize> = (0..edits.len()).collect();
        order.sort_by_key(|&i| (edits[i].0.start, edits[i].0.end));
        let valid = !self.read_only
            && edits.iter().all(|(r, _)| r.start <= r.end && r.end <= len)
            && order.windows(2).all(|w| edits[w[0]].0.end <= edits[w[1]].0.start);
        if !valid {
            return false;
        }
        // Where the cursor ends up, following the edits from the top.
        let (mut shift, mut cursor) = (0isize, None);
        let head = self.head;
        for &i in &order {
            let (range, text) = &edits[i];
            let new_len = text.chars().count();
            let start = range.start.saturating_add_signed(shift);
            if cursor_at == Some(i) {
                cursor = Some(start + new_len);
                break;
            }
            if cursor_at.is_none() && cursor.is_none() && range.end > head {
                cursor = Some(match range.start < head {
                    true => start + new_len,
                    false => head.saturating_add_signed(shift),
                });
            }
            shift += new_len as isize - range.len() as isize;
        }
        // Back to front, so earlier positions stay valid.
        let changes: Vec<Change> =
            order.iter().rev().map(|&i| self.apply(edits[i].0.clone(), &edits[i].1)).collect();
        let cursor = cursor.unwrap_or_else(|| head.saturating_add_signed(shift));
        let cursor = cursor.min(self.rope.len_chars());
        self.commit(Kind::Other, changes, (cursor, cursor));
        true
    }

    /// Replaces every match as one undo step and returns the count.
    pub fn replace_all(&mut self, query: &str, with: &str, case_sensitive: bool) -> usize {
        if self.read_only {
            return 0;
        }
        let matches = search::find_all(&self.rope, query, case_sensitive);
        let len = query.chars().count();
        // Back to front, so earlier positions stay valid.
        let changes: Vec<Change> =
            matches.iter().rev().map(|&at| self.apply(at..at + len, with)).collect();
        let pos = self.head.min(self.rope.len_chars());
        let pos = pos.min(self.line_end(self.line_of(pos)));
        self.commit(Kind::Other, changes, (pos, pos));
        matches.len()
    }

    /// Turns the text into `new`, changing only what differs.
    pub(super) fn adopt(&mut self, new: &Rope) {
        let (old_len, new_len) = (self.rope.len_chars(), new.len_chars());
        let same = |a: &(char, char)| a.0 == a.1;
        let prefix = self.rope.chars().zip(new.chars()).take_while(same).count();
        let mut old_end = self.rope.chars_at(old_len);
        let mut new_end = new.chars_at(new_len);
        let mut suffix = 0;
        while suffix < old_len.min(new_len) - prefix
            && old_end.prev().is_some_and(|c| new_end.prev() == Some(c))
        {
            suffix += 1;
        }
        let (head, (line, col)) = (self.head, self.line_col(self.head));
        let text = new.slice(prefix..new_len - suffix).to_string();
        let change = self.apply(prefix..old_len - suffix, &text);
        // Before or after the change the cursor stays on its text; inside it,
        // on its line and column.
        let cursor = if head <= prefix {
            head
        } else if head >= old_len - suffix {
            head + new_len - old_len
        } else {
            let line = line.min(self.rope.len_lines() - 1);
            (self.line_start(line) + col).min(self.line_end(line))
        };
        self.commit(Kind::Other, vec![change], (cursor, cursor));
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
