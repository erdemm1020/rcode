//! Deleting, yanking, putting and the other changes.
use super::{Operator, Pending, Register, Vim};
use crate::clipboard::Clipboard;
use crate::text::Document;
use std::ops::Range;

impl Vim {
    /// Keeps `text` for `p`. What is yanked also goes to the system clipboard.
    fn keep(&mut self, clipboard: &mut Clipboard, text: String, linewise: bool, yanked: bool) {
        if yanked || self.pending.clipboard {
            clipboard.set(&text);
        }
        self.register = Register { text, linewise };
    }

    fn taken(&self, clipboard: &mut Clipboard) -> (String, bool) {
        if self.pending.clipboard {
            let text = clipboard.get();
            let linewise = text.ends_with('\n');
            return (text, linewise);
        }
        (self.register.text.clone(), self.register.linewise)
    }

    /// `dd`, `yy`...: the pending operator on whole lines from the cursor.
    pub(super) fn lines(&mut self, doc: &mut Document, clipboard: &mut Clipboard) {
        let typed = self.pending.count.take().unwrap_or(1);
        let before = self.pending.operator.map_or(1, |o| o.1);
        let count = typed.saturating_mul(before);
        let cursor = doc.cursor();
        let line = doc.line_of(cursor).saturating_add(count - 1);
        let line = line.min(doc.rope().len_lines() - 1);
        let end = doc.line_start(line).max(cursor);
        self.operate(doc, clipboard, cursor..end, true);
    }

    /// Applies the pending operator to `range`; `linewise` takes the lines
    /// containing its ends.
    pub(super) fn operate(
        &mut self,
        doc: &mut Document,
        clipboard: &mut Clipboard,
        range: Range<usize>,
        linewise: bool,
    ) {
        let Some((operator, _)) = self.pending.operator.take() else { return };
        let (first, last) = (doc.line_of(range.start), doc.line_of(range.end));
        let ending = doc.line_ending().as_str();
        match operator {
            Operator::Indent | Operator::Outdent => {
                // A range stopping at the start of a line leaves it alone.
                let stops = !linewise && last > first && range.end == doc.line_start(last);
                let last = if stops { last - 1 } else { last };
                doc.shift_lines(first, last, operator == Operator::Indent);
                let pos = doc.first_non_blank(first);
                doc.set_cursor(pos, false);
            }
            _ if linewise => {
                let (from, to) = (doc.line_start(first), doc.line_start(last + 1));
                let mut text = doc.rope().slice(from..to).to_string();
                if !text.ends_with('\n') {
                    text.push_str(ending);
                }
                self.keep(clipboard, text, true, operator == Operator::Yank);
                match operator {
                    Operator::Yank => {
                        if doc.line_of(doc.cursor()) != first {
                            doc.set_cursor(from, false);
                        }
                    }
                    Operator::Change => {
                        // The lines make way for one, at the same indentation.
                        self.insert(doc);
                        let indent_end = doc.first_non_blank(first);
                        let end = doc.line_end(last);
                        doc.replace_range(indent_end..end, "");
                    }
                    _ => {
                        // The last line has no ending of its own: take the one before.
                        let at_end = last + 1 >= doc.rope().len_lines() && first > 0;
                        let from = if at_end { doc.line_end(first - 1) } else { from };
                        doc.replace_range(from..to, "");
                        let line = first.min(doc.rope().len_lines() - 1);
                        let pos = doc.first_non_blank(line);
                        doc.set_cursor(pos, false);
                    }
                }
            }
            _ => {
                let text = doc.rope().slice(range.clone()).to_string();
                if !text.is_empty() {
                    self.keep(clipboard, text, false, operator == Operator::Yank);
                }
                match operator {
                    Operator::Yank => doc.set_cursor(range.start, false),
                    Operator::Change => {
                        self.insert(doc);
                        doc.set_cursor(range.start, false);
                        doc.replace_range(range, "");
                    }
                    _ => {
                        let start = range.start;
                        doc.replace_range(range, "");
                        doc.set_cursor(start, false);
                    }
                }
            }
        }
        if self.mode != super::Mode::Insert {
            self.pending = Pending::default();
        }
    }

    /// `p` and `P`.
    pub(super) fn put(
        &mut self,
        doc: &mut Document,
        clipboard: &mut Clipboard,
        after: bool,
        count: usize,
    ) {
        let (text, linewise) = self.taken(clipboard);
        if text.is_empty() {
            return;
        }
        let text = text.repeat(count.min(10_000));
        let cursor = doc.cursor();
        let line = doc.line_of(cursor);
        if linewise {
            let last = line + 1 >= doc.rope().len_lines();
            let (at, text) = if after && last {
                // After a last line without ending, the ending goes first.
                let body = text.trim_end_matches(['\r', '\n']);
                (doc.line_end(line), format!("{}{body}", doc.line_ending().as_str()))
            } else {
                (doc.line_start(line + usize::from(after)), text)
            };
            doc.replace_range(at..at, &text);
            let pos = doc.first_non_blank(line + usize::from(after));
            doc.set_cursor(pos, false);
        } else {
            let end = doc.line_end(line);
            let at = if after && cursor < end { cursor + 1 } else { cursor };
            let length = text.chars().count();
            doc.replace_range(at..at, &text);
            doc.set_cursor(at + length - 1, false);
        }
    }

    /// `p` over a selection.
    pub(super) fn put_over(
        &mut self,
        doc: &mut Document,
        clipboard: &mut Clipboard,
        range: Range<usize>,
    ) {
        let (text, _) = self.taken(clipboard);
        let start = range.start;
        let length = text.chars().count();
        doc.replace_range(range, &text);
        doc.set_cursor(start + length.saturating_sub(1), false);
    }

    /// `r`: every character replaced by `c`.
    pub(super) fn replace(&mut self, doc: &mut Document, c: char, count: usize) {
        let cursor = doc.cursor();
        let end = doc.line_end(doc.line_of(cursor));
        if let Some(to) = cursor.checked_add(count).filter(|&to| to <= end) {
            doc.replace_range(cursor..to, &c.to_string().repeat(count));
            doc.set_cursor(to - 1, false);
        }
        self.pending = Pending::default();
    }

    /// `~` swaps the case, `u` lowers it, `U` raises it.
    pub(super) fn change_case(&mut self, doc: &mut Document, range: Range<usize>, how: char) {
        if range.is_empty() {
            return;
        }
        let text: String = doc
            .rope()
            .slice(range.clone())
            .chars()
            .map(|c| {
                let upper = match how {
                    'u' => false,
                    'U' => true,
                    _ => c.is_lowercase(),
                };
                // Characters whose case changes their length are left alone.
                let mut mapped: Vec<char> = match upper {
                    true => c.to_uppercase().collect(),
                    false => c.to_lowercase().collect(),
                };
                if mapped.len() == 1 { mapped.pop().unwrap_or(c) } else { c }
            })
            .collect();
        let start = range.start;
        doc.replace_range(range, &text);
        doc.set_cursor(start, false);
    }

    /// `J`: the next lines join this one, separated by one space.
    pub(super) fn join(&mut self, doc: &mut Document, count: usize) {
        let group = doc.begin_group();
        for _ in 0..count.saturating_sub(1).max(1) {
            let line = doc.line_of(doc.cursor());
            if line + 1 >= doc.rope().len_lines() {
                break;
            }
            let end = doc.line_end(line);
            let next = doc.first_non_blank(line + 1);
            let blank_before =
                end > doc.line_start(line) && doc.rope().char(end - 1).is_whitespace();
            let closing = next < doc.rope().len_chars() && doc.rope().char(next) == ')';
            let space = if blank_before || closing { "" } else { " " };
            doc.replace_range(end..next, space);
            doc.set_cursor(end, false);
        }
        doc.end_group(group);
    }

    /// `O`: a new line above, indented like this one.
    pub(super) fn open_above(&mut self, doc: &mut Document, line: usize) {
        let start = doc.line_start(line);
        let first = doc.first_non_blank(line);
        let indent = doc.rope().slice(start..first).to_string();
        let ending = doc.line_ending().as_str();
        doc.replace_range(start..start, &format!("{indent}{ending}"));
        doc.set_cursor(start + indent.chars().count(), false);
    }
}
