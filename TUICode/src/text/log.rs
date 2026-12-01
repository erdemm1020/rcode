//! Records changes so that parsers can follow the text.
use ropey::Rope;

/// Beyond this many pending edits, reparsing everything is cheaper.
const LIMIT: usize = 500;

/// One change, in bytes, in `(row, byte column)` points and UTF-16 columns.
#[derive(Clone)]
pub struct TextEdit {
    pub start_byte: usize,
    pub old_end_byte: usize,
    pub new_end_byte: usize,
    pub start: (usize, usize),
    pub old_end: (usize, usize),
    pub new_end: (usize, usize),
    /// Columns of `start` and `old_end` counted in UTF-16 units.
    pub start_utf16: usize,
    pub old_end_utf16: usize,
    /// The inserted text.
    pub text: String,
}

#[derive(Default)]
pub(super) struct EditLog {
    edits: Vec<TextEdit>,
    overflowed: bool,
}

fn point(rope: &Rope, byte: usize) -> (usize, usize) {
    let row = rope.byte_to_line(byte);
    (row, byte - rope.line_to_byte(row))
}

fn utf16_column(rope: &Rope, char_idx: usize) -> usize {
    let start = rope.line_to_char(rope.char_to_line(char_idx));
    rope.char_to_utf16_cu(char_idx) - rope.char_to_utf16_cu(start)
}

impl EditLog {
    /// Called before chars `start..end` are replaced.
    pub fn begin(&self, rope: &Rope, start: usize, end: usize) -> Option<TextEdit> {
        if self.overflowed {
            return None;
        }
        let (start_byte, old_end_byte) = (rope.char_to_byte(start), rope.char_to_byte(end));
        let (start_utf16, old_end_utf16) = (utf16_column(rope, start), utf16_column(rope, end));
        let (start, old_end) = (point(rope, start_byte), point(rope, old_end_byte));
        Some(TextEdit {
            start_byte,
            old_end_byte,
            new_end_byte: start_byte,
            start,
            old_end,
            new_end: start,
            start_utf16,
            old_end_utf16,
            text: String::new(),
        })
    }

    /// Called once `inserted` bytes are in place.
    pub fn finish(&mut self, rope: &Rope, edit: Option<TextEdit>, inserted: &str) {
        let Some(mut edit) = edit else { return };
        if self.edits.len() == LIMIT {
            self.edits = Vec::new();
            self.overflowed = true;
            return;
        }
        edit.new_end_byte = edit.start_byte + inserted.len();
        edit.new_end = point(rope, edit.new_end_byte);
        edit.text = inserted.to_string();
        self.edits.push(edit);
    }

    /// `None` when there were too many to keep.
    pub fn take(&mut self) -> Option<Vec<TextEdit>> {
        let edits = std::mem::take(&mut self.edits);
        (!std::mem::take(&mut self.overflowed)).then_some(edits)
    }
}
