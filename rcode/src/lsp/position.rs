//! Conversion between char indices and protocol positions.
use ropey::Rope;

/// The unit of `Position::character`, negotiated with each server.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Encoding {
    Utf8,
    Utf16,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Position {
    pub line: usize,
    pub character: usize,
}

pub fn to_position(rope: &Rope, char_idx: usize, encoding: Encoding) -> Position {
    let line = rope.char_to_line(char_idx);
    let start = rope.line_to_char(line);
    let character = match encoding {
        Encoding::Utf8 => rope.char_to_byte(char_idx) - rope.char_to_byte(start),
        Encoding::Utf16 => rope.char_to_utf16_cu(char_idx) - rope.char_to_utf16_cu(start),
    };
    Position { line, character }
}

/// Positions past the end of a line or of the text are clamped.
pub fn from_position(rope: &Rope, position: Position, encoding: Encoding) -> usize {
    if position.line >= rope.len_lines() {
        return rope.len_chars();
    }
    let start = rope.line_to_char(position.line);
    let slice = rope.line(position.line);
    let mut len = slice.len_chars();
    for ending in ['\n', '\r'] {
        if len > 0 && slice.char(len - 1) == ending {
            len -= 1;
        }
    }
    let end = start + len;
    match encoding {
        Encoding::Utf8 => {
            let byte = rope.char_to_byte(start).saturating_add(position.character);
            rope.byte_to_char(byte.min(rope.char_to_byte(end)))
        }
        Encoding::Utf16 => {
            let unit = rope.char_to_utf16_cu(start).saturating_add(position.character);
            rope.utf16_cu_to_char(unit.min(rope.char_to_utf16_cu(end)))
        }
    }
}
