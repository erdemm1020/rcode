//! Commands of normal and visual modes that are not motions.
use super::keys::{Key, operator};
use super::{Effect, Mode, Operator, Pending, Vim, Wait};
use crate::clipboard::Clipboard;
use crate::text::{Document, is_identifier};

impl Vim {
    /// Keys of visual mode that act on the selection. False for motions.
    pub(super) fn visual(
        &mut self,
        key: Key,
        doc: &mut Document,
        clipboard: &mut Clipboard,
    ) -> bool {
        let Key::Char(c) = key else { return false };
        let linewise = self.mode == Mode::VisualLine;
        match c {
            'd' | 'x' | 'c' | 's' | 'y' | '>' | '<' => {
                let wanted = match c {
                    'x' => 'd',
                    's' => 'c',
                    c => c,
                };
                let Some(range) = self.selection(doc) else { return true };
                self.mode = Mode::Normal;
                self.pending.operator = operator(wanted).map(|o| (o, 1));
                // A line range is given by positions inside its lines.
                let end = if linewise { range.end.saturating_sub(1) } else { range.end };
                self.operate(doc, clipboard, range.start..end.max(range.start), linewise);
            }
            'p' | 'P' => {
                let Some(range) = self.selection(doc) else { return true };
                self.mode = Mode::Normal;
                self.put_over(doc, clipboard, range);
            }
            '~' | 'u' | 'U' => {
                let Some(range) = self.selection(doc) else { return true };
                self.mode = Mode::Normal;
                self.change_case(doc, range, c);
            }
            'o' => {
                let head = doc.cursor();
                doc.set_cursor(self.anchor, false);
                self.anchor = head;
            }
            'v' | 'V' => {
                let wanted = if c == 'v' { Mode::Visual } else { Mode::VisualLine };
                self.mode = if self.mode == wanted { Mode::Normal } else { wanted };
            }
            'i' | 'a' => self.pending.wait = Wait::Object { around: c == 'a' },
            '"' => self.pending.wait = Wait::Register,
            _ => return false,
        }
        if self.mode == Mode::Normal {
            self.pending = Pending::default();
        }
        true
    }

    /// Normal mode commands that are neither operators nor motions.
    pub(super) fn command(
        &mut self,
        key: Key,
        doc: &mut Document,
        clipboard: &mut Clipboard,
    ) -> Vec<Effect> {
        if key == Key::Char('"') {
            self.pending.wait = Wait::Register;
            return Vec::new();
        }
        if key == Key::Char('r') {
            self.pending.wait = Wait::Replace;
            return Vec::new();
        }
        if key == Key::Ctrl('w') {
            self.pending.wait = Wait::Window;
            return Vec::new();
        }
        let typed = self.pending.count.take();
        let count = typed.unwrap_or(1);
        let cursor = doc.cursor();
        let line = doc.line_of(cursor);
        let (start, end) = (doc.line_start(line), doc.line_end(line));
        let one = |effect| vec![effect];
        match key {
            Key::Char('i') => self.insert(doc),
            Key::Char('a') => {
                doc.set_cursor((cursor + 1).min(end), false);
                self.insert(doc);
            }
            Key::Char('I') => {
                let first = doc.first_non_blank(line);
                doc.set_cursor(first, false);
                self.insert(doc);
            }
            Key::Char('A') => {
                doc.set_cursor(end, false);
                self.insert(doc);
            }
            Key::Char('o') => {
                self.insert(doc);
                doc.set_cursor(end, false);
                doc.newline();
            }
            Key::Char('O') => {
                self.insert(doc);
                self.open_above(doc, line);
            }
            Key::Char(c @ ('x' | 'X' | 's' | 'D' | 'C')) => {
                let range = match c {
                    'X' => cursor.saturating_sub(count).max(start)..cursor,
                    'D' | 'C' => cursor..end,
                    _ => cursor..cursor.saturating_add(count).min(end),
                };
                let kind = if matches!(c, 's' | 'C') { Operator::Change } else { Operator::Delete };
                self.pending.operator = Some((kind, 1));
                self.operate(doc, clipboard, range, false);
            }
            Key::Char(c @ ('S' | 'Y')) => {
                let kind = if c == 'S' { Operator::Change } else { Operator::Yank };
                self.pending.operator = Some((kind, count));
                self.lines(doc, clipboard);
            }
            Key::Char('~') => {
                let to = cursor.saturating_add(count).min(end);
                self.change_case(doc, cursor..to, '~');
                doc.set_cursor(to, false);
            }
            Key::Char('J') => self.join(doc, count),
            Key::Char(c @ ('p' | 'P')) => self.put(doc, clipboard, c == 'p', count),
            Key::Char('u') => {
                for _ in 0..count {
                    doc.undo();
                }
            }
            Key::Ctrl('r') => {
                for _ in 0..count {
                    doc.redo();
                }
            }
            Key::Char('.') => return self.repeat(doc, clipboard),
            Key::Char('v' | 'V') => {
                self.anchor = cursor;
                self.mode = match key {
                    Key::Char('v') => Mode::Visual,
                    _ => Mode::VisualLine,
                };
            }
            Key::Char(':') => return one(Effect::CommandLine),
            Key::Char(c @ ('/' | '?')) => {
                return one(Effect::SearchPrompt { forward: c == '/' });
            }
            Key::Char(c @ ('n' | 'N')) => return one(Effect::SearchNext { reverse: c == 'N' }),
            Key::Char(c @ ('*' | '#')) => return self.search_word(doc, c == '*'),
            _ => {}
        }
        Vec::new()
    }

    /// Makes the last change again.
    fn repeat(&mut self, doc: &mut Document, clipboard: &mut Clipboard) -> Vec<Effect> {
        let Some(change) = self.last.clone() else { return Vec::new() };
        self.replaying = true;
        self.keys.clear();
        self.pending = Pending::default();
        for key in change.keys {
            // These keys only change the document.
            self.key(key, doc, clipboard);
        }
        if self.mode == Mode::Insert {
            return vec![Effect::Replay(change.typed)];
        }
        self.replaying = false;
        Vec::new()
    }

    /// `*` and `#`: the next whole word like the one under the cursor.
    fn search_word(&mut self, doc: &mut Document, forward: bool) -> Vec<Effect> {
        let cursor = doc.cursor();
        let end = doc.line_end(doc.line_of(cursor));
        let Some(inside) = (cursor..end).find(|&p| is_identifier(doc.rope().char(p))) else {
            return Vec::new();
        };
        let (from, to) = (doc.identifier_start(inside), doc.identifier_end(inside));
        let query = doc.rope().slice(from..to).to_string();
        let matches = crate::text::search::find_all(doc.rope(), &query, true);
        let whole = |&&at: &&usize| {
            doc.identifier_start(at) == at && doc.identifier_end(at) == at + (to - from)
        };
        let found = match forward {
            true => matches
                .iter()
                .filter(whole)
                .find(|&&at| at > from)
                .or_else(|| matches.iter().find(whole)),
            false => matches
                .iter()
                .rev()
                .filter(whole)
                .find(|&&at| at < from)
                .or_else(|| matches.iter().rev().find(whole)),
        };
        if let Some(&at) = found {
            doc.set_cursor(at, false);
        }
        vec![Effect::Searched { query, forward }]
    }
}
