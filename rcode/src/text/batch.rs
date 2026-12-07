//! Changing many places at once.
use super::history::{Change, Kind};
use super::{Document, search};
use ropey::Rope;
use std::ops::Range;

impl Document {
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

    /// Indents or outdents whole lines.
    pub fn shift_lines(&mut self, first: usize, last: usize, indent: bool) {
        let unit = match self.insert_spaces {
            true => " ".repeat(self.tab_width),
            false => "\t".to_string(),
        };
        let edits = (first..=last.min(self.rope.len_lines() - 1))
            .filter_map(|line| {
                let start = self.line_start(line);
                if indent {
                    let empty = start == self.line_end(line);
                    return (!empty).then(|| (start..start, unit.clone()));
                }
                let prefix = self.line_prefix(line, self.tab_width);
                let n = match prefix.starts_with('\t') {
                    true => 1,
                    false => prefix.chars().take_while(|&c| c == ' ').count(),
                };
                (n > 0).then(|| (start..start + n, String::new()))
            })
            .collect();
        self.apply_edits(edits, None);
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
}
