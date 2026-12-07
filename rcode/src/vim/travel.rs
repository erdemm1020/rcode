//! Moving, and applying an operator to the text moved over.
use super::keys::Key;
use super::motion::{Kind, Target, motion};
use super::{Operator, Vim};
use crate::clipboard::Clipboard;
use crate::text::Document;

impl Vim {
    /// Moves, or applies the pending operator to the text moved over. False when
    /// the key is not a motion.
    pub(super) fn travel(
        &mut self,
        key: Key,
        doc: &mut Document,
        clipboard: &mut Clipboard,
    ) -> bool {
        let name = match key {
            Key::Char(c) => c,
            // Half and whole pages, as vertical motions.
            Key::Ctrl(c @ ('d' | 'u' | 'f' | 'b')) => {
                let page = if matches!(c, 'd' | 'u') { doc.page / 2 } else { doc.page };
                let count = self.count().unwrap_or(1) * page.max(1);
                let direction = if matches!(c, 'd' | 'f') { 'j' } else { 'k' };
                self.vertical(doc, clipboard, direction, count);
                return true;
            }
            _ => return false,
        };
        match name {
            'j' | 'k' => {
                let count = self.count().unwrap_or(1);
                self.vertical(doc, clipboard, name, count);
            }
            ';' | ',' => {
                let Some((kind, c)) = self.last_find else {
                    self.cancel();
                    return true;
                };
                // `,` looks the other way.
                let kind = match (name, kind.is_lowercase()) {
                    (',', true) => kind.to_ascii_uppercase(),
                    (',', false) => kind.to_ascii_lowercase(),
                    _ => kind,
                };
                let count = self.count().unwrap_or(1);
                match super::motion::find(doc, kind, c, count) {
                    Some(target) => self.apply_motion(doc, clipboard, Some(target)),
                    None => self.cancel(),
                }
            }
            'h' | 'l' | 'w' | 'W' | 'b' | 'B' | 'e' | 'E' | '0' | '^' | '$' | 'G' | '%' | '{'
            | '}' => {
                // `cw` stops at the end of the word, like `ce`.
                let change = self.pending.operator.is_some_and(|o| o.0 == Operator::Change);
                let operating = self.pending.operator.is_some();
                let count = self.count();
                let target = match name {
                    'w' | 'W' if operating => {
                        super::motion::operated_word(doc, name == 'W', count.unwrap_or(1), change)
                    }
                    _ => motion(doc, name, count),
                };
                self.apply_motion(doc, clipboard, target);
            }
            _ => return false,
        }
        true
    }

    fn vertical(
        &mut self,
        doc: &mut Document,
        clipboard: &mut Clipboard,
        direction: char,
        count: usize,
    ) {
        let cursor = doc.cursor();
        let column = self.column.unwrap_or_else(|| doc.visual_col(cursor));
        let line = doc.line_of(cursor);
        let last = doc.rope().len_lines() - 1;
        let line = match direction {
            'j' => line.saturating_add(count).min(last),
            _ => line.saturating_sub(count),
        };
        let pos = doc.pos_at_visual(line, column).min(super::last_of(doc, line));
        self.apply_motion(doc, clipboard, Some(Target { pos, kind: Kind::Linewise }));
        self.column = Some(column);
    }

    pub(super) fn apply_motion(
        &mut self,
        doc: &mut Document,
        clipboard: &mut Clipboard,
        target: Option<Target>,
    ) {
        let Some(target) = target else { return self.cancel() };
        self.column = None;
        if self.pending.operator.is_none() {
            let visual = self.is_visual();
            let last = super::last_of(doc, doc.line_of(target.pos));
            // Visual mode may reach the line break.
            let pos = if visual { target.pos } else { target.pos.min(last) };
            doc.set_cursor(pos, false);
            self.pending.count = None;
            if visual {
                self.pending.shown.clear();
            }
            return;
        }
        let from = doc.cursor();
        let (first, last) = (from.min(target.pos), from.max(target.pos));
        match target.kind {
            Kind::Linewise => self.operate(doc, clipboard, first..last, true),
            Kind::Exclusive => self.operate(doc, clipboard, first..last, false),
            Kind::Inclusive => {
                let end = (last + 1).min(doc.rope().len_chars());
                self.operate(doc, clipboard, first..end, false);
            }
        }
    }
}
