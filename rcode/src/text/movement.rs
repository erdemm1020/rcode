use super::Document;
use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Motion {
    Left,
    Right,
    Up,
    Down,
    WordLeft,
    WordRight,
    Home,
    End,
    PageUp,
    PageDown,
    DocStart,
    DocEnd,
}

/// A character that may be part of a name.
pub fn is_identifier(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

#[derive(Clone, Copy, PartialEq)]
enum Class {
    Space,
    Word,
    Punct,
}

fn class(c: char) -> Class {
    if c.is_whitespace() {
        Class::Space
    } else if is_identifier(c) {
        Class::Word
    } else {
        Class::Punct
    }
}

impl Document {
    pub fn move_cursor(&mut self, motion: Motion, extend: bool) {
        use Motion::*;
        let (head, line) = (self.head, self.line_of(self.head));
        let collapse = self.selection().filter(|_| !extend);
        let target = match motion {
            Up => return self.move_vertical(-1, extend),
            Down => return self.move_vertical(1, extend),
            PageUp => return self.move_vertical(-(self.page as isize), extend),
            PageDown => return self.move_vertical(self.page as isize, extend),
            Left => collapse.map_or_else(|| self.prev_boundary(head), |r| r.start),
            Right => collapse.map_or_else(|| self.next_boundary(head), |r| r.end),
            WordLeft => self.word_left(head),
            WordRight => self.word_right(head),
            Home => {
                let (start, end) = (self.line_start(line), self.line_end(line));
                let indent = self.rope.chars_at(start).take(end - start);
                let first = start + indent.take_while(|c| c.is_whitespace()).count();
                if head == first { start } else { first }
            }
            End => self.line_end(line),
            DocStart => 0,
            DocEnd => self.rope.len_chars(),
        };
        self.set_cursor(target, extend);
    }

    /// Up and down among the rows of folded lines.
    fn move_rows(&mut self, delta: isize, extend: bool, room: usize) {
        let (line, row, column) = self.visual_row(self.head, room);
        let goal = self.goal_col.unwrap_or(column);
        let (to_line, to_row) = self.step_rows((line, row), delta, room);
        let target = match (to_line, to_row) == (line, row) {
            true if delta < 0 => 0,
            true => self.rope.len_chars(),
            false => self.pos_in_row(to_line, to_row, goal, room),
        };
        self.set_cursor(target, extend);
        self.goal_col = Some(goal);
    }

    fn move_vertical(&mut self, delta: isize, extend: bool) {
        if let Some(room) = self.wrap {
            return self.move_rows(delta, extend, room);
        }
        let goal = self.goal_col.unwrap_or_else(|| self.visual_col(self.head));
        let line = self.line_of(self.head);
        let last = self.rope.len_lines() - 1;
        let target = if delta < 0 && line == 0 {
            0
        } else if delta > 0 && line == last {
            self.rope.len_chars()
        } else {
            self.pos_at_visual(line.saturating_add_signed(delta).min(last), goal)
        };
        self.set_cursor(target, extend);
        self.goal_col = Some(goal);
    }

    pub(super) fn word_right(&self, mut pos: usize) -> usize {
        let mut chars = self.rope.chars_at(pos).peekable();
        while chars.next_if(|&c| class(c) == Class::Space).is_some() {
            pos += 1;
        }
        if let Some(kind) = chars.peek().map(|&c| class(c)) {
            while chars.next_if(|&c| class(c) == kind).is_some() {
                pos += 1;
            }
        }
        pos
    }

    pub(super) fn word_left(&self, mut pos: usize) -> usize {
        while pos > 0 && class(self.rope.char(pos - 1)) == Class::Space {
            pos -= 1;
        }
        if pos > 0 {
            let kind = class(self.rope.char(pos - 1));
            while pos > 0 && class(self.rope.char(pos - 1)) == kind {
                pos -= 1;
            }
        }
        pos
    }

    /// Start of the name ending or continuing at `pos`.
    pub fn identifier_start(&self, mut pos: usize) -> usize {
        while pos > 0 && is_identifier(self.rope.char(pos - 1)) {
            pos -= 1;
        }
        pos
    }

    pub fn identifier_end(&self, pos: usize) -> usize {
        pos + self.rope.chars_at(pos).take_while(|&c| is_identifier(c)).count()
    }

    /// The first character of a line that is not a blank, else its end.
    pub fn first_non_blank(&self, line: usize) -> usize {
        let (start, end) = (self.line_start(line), self.line_end(line));
        let blanks = self.rope.chars_at(start).take(end - start);
        start + blanks.take_while(|c| c.is_whitespace()).count()
    }

    pub fn select_all(&mut self) {
        self.set_cursor(0, false);
        self.set_cursor(self.rope.len_chars(), true);
    }

    /// Selects the run of similar characters around `pos`, within its line.
    pub fn select_word(&mut self, pos: usize) {
        let line = self.line_of(pos);
        let (start, end) = (self.line_start(line), self.line_end(line));
        if start == end {
            return self.set_cursor(start, false);
        }
        let pos = pos.min(end - 1);
        let kind = class(self.rope.char(pos));
        let (mut from, mut to) = (pos, pos + 1);
        while from > start && class(self.rope.char(from - 1)) == kind {
            from -= 1;
        }
        while to < end && class(self.rope.char(to)) == kind {
            to += 1;
        }
        self.set_cursor(from, false);
        self.set_cursor(to, true);
    }

    /// The name containing the char at `pos`.
    pub fn word_at(&self, pos: usize) -> Option<Range<usize>> {
        let word = |at: usize| class(self.rope.char(at)) == Class::Word;
        if pos >= self.rope.len_chars() || !word(pos) {
            return None;
        }
        let (mut from, mut to) = (pos, pos + 1);
        while from > 0 && word(from - 1) {
            from -= 1;
        }
        while to < self.rope.len_chars() && word(to) {
            to += 1;
        }
        Some(from..to)
    }

    /// Selects the whole line containing `pos`, line ending included.
    pub fn select_line(&mut self, pos: usize) {
        let line = self.line_of(pos);
        self.set_cursor(self.line_start(line), false);
        self.set_cursor(self.line_start(line + 1), true);
    }
}
