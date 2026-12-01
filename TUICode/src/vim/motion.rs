//! Where each motion leads.
use crate::text::Document;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Kind {
    /// An operator stops before the target.
    Exclusive,
    Inclusive,
    /// An operator takes whole lines.
    Linewise,
}

pub(super) struct Target {
    pub pos: usize,
    pub kind: Kind,
}

/// 0: blank, 1: word, 2: punctuation. `big` words only know blanks.
pub(super) fn class(c: char, big: bool) -> u8 {
    match c {
        c if c.is_whitespace() => 0,
        c if big || c.is_alphanumeric() || c == '_' => 1,
        _ => 2,
    }
}

fn empty_line(doc: &Document, line: usize) -> bool {
    doc.line_start(line) == doc.line_end(line)
}

/// Start of the next word; an empty line counts as one.
fn next_word(doc: &Document, mut pos: usize, big: bool) -> usize {
    let (rope, length) = (doc.rope(), doc.rope().len_chars());
    if pos >= length {
        return length;
    }
    let first = class(rope.char(pos), big);
    while first != 0 && pos < length && class(rope.char(pos), big) == first {
        pos += 1;
    }
    while pos < length && class(rope.char(pos), big) == 0 {
        if rope.char(pos) == '\n' {
            let next = doc.line_of(pos) + 1;
            if next < rope.len_lines() && empty_line(doc, next) {
                return doc.line_start(next);
            }
        }
        pos += 1;
    }
    pos
}

fn previous_word(doc: &Document, mut pos: usize, big: bool) -> usize {
    let rope = doc.rope();
    if pos == 0 {
        return 0;
    }
    pos -= 1;
    while pos > 0 && class(rope.char(pos), big) == 0 {
        let line = doc.line_of(pos);
        if doc.line_start(line) == pos && empty_line(doc, line) {
            return pos;
        }
        pos -= 1;
    }
    let kind = class(rope.char(pos), big);
    while pos > 0 && kind != 0 && class(rope.char(pos - 1), big) == kind {
        pos -= 1;
    }
    pos
}

fn word_end(doc: &Document, pos: usize, big: bool) -> usize {
    let (rope, length) = (doc.rope(), doc.rope().len_chars());
    let mut pos = pos + 1;
    while pos < length && class(rope.char(pos), big) == 0 {
        pos += 1;
    }
    if pos >= length {
        return length.saturating_sub(1);
    }
    let kind = class(rope.char(pos), big);
    while pos + 1 < length && class(rope.char(pos + 1), big) == kind {
        pos += 1;
    }
    pos
}

/// `dw` and `cw`: they do not swallow the line break after the last word, and
/// `cw` keeps the blanks.
pub(super) fn operated_word(
    doc: &Document,
    big: bool,
    count: usize,
    change: bool,
) -> Option<Target> {
    let (rope, cursor) = (doc.rope(), doc.cursor());
    let length = rope.len_chars();
    if change && cursor < length && class(rope.char(cursor), big) != 0 {
        let kind = class(rope.char(cursor), big);
        let mut end = cursor;
        while end + 1 < length && class(rope.char(end + 1), big) == kind {
            end += 1;
        }
        end = (1..count).fold(end, |p, _| word_end(doc, p, big));
        return Some(Target { pos: end, kind: Kind::Inclusive });
    }
    let mut pos = cursor;
    for step in 1..=count {
        let before = pos;
        pos = next_word(doc, pos, big);
        let line = doc.line_of(before);
        // The last word moved over ends its line: stop there.
        if step == count && doc.line_of(pos) > line && before < doc.line_end(line) {
            pos = doc.line_end(line);
        }
    }
    Some(Target { pos, kind: Kind::Exclusive })
}

/// The `count`th `c` on the line, for `f`, `F`, `t` and `T`.
pub(super) fn find(doc: &Document, kind: char, c: char, count: usize) -> Option<Target> {
    let cursor = doc.cursor();
    let line = doc.line_of(cursor);
    let (start, end) = (doc.line_start(line), doc.line_end(line));
    let matches = |p: &usize| doc.rope().char(*p) == c;
    let forward = kind.is_lowercase();
    // `t` repeated must get past the character it stopped before.
    let skip = usize::from(matches!(kind, 't' | 'T'));
    let nth = count.max(1) - 1;
    let found = if forward {
        (cursor + 1 + skip..end).filter(matches).nth(nth)?
    } else {
        (start..cursor.saturating_sub(skip)).rev().filter(matches).nth(nth)?
    };
    let pos = match kind {
        't' => found - 1,
        'T' => found + 1,
        _ => found,
    };
    let kind = if forward { Kind::Inclusive } else { Kind::Exclusive };
    Some(Target { pos, kind })
}

const BRACKETS: [(char, char); 3] = [('(', ')'), ('[', ']'), ('{', '}')];

/// The bracket matching the one at `pos`.
pub(super) fn matching(doc: &Document, pos: usize) -> Option<usize> {
    let rope = doc.rope();
    let c = rope.char(pos);
    let (open, close) = BRACKETS.iter().find(|b| b.0 == c || b.1 == c).copied()?;
    let mut depth = 0;
    let step = |c: char, same: char, other: char, depth: &mut i32| {
        *depth += i32::from(c == same) - i32::from(c == other);
        *depth == 0
    };
    if c == open {
        for (offset, c) in rope.chars_at(pos).enumerate() {
            if step(c, open, close, &mut depth) {
                return Some(pos + offset);
            }
        }
    } else {
        let mut chars = rope.chars_at(pos + 1);
        let mut at = pos + 1;
        while let Some(c) = chars.prev() {
            at -= 1;
            if step(c, close, open, &mut depth) {
                return Some(at);
            }
        }
    }
    None
}

/// The next empty line in a direction, for `{` and `}`.
fn paragraph(doc: &Document, forward: bool, count: usize) -> usize {
    let last = doc.rope().len_lines() - 1;
    let mut line = doc.line_of(doc.cursor());
    for _ in 0..count {
        let end = if forward { last } else { 0 };
        // Leave the empty lines the cursor stands in, then find the next.
        while line != end && empty_line(doc, line) {
            line = if forward { line + 1 } else { line - 1 };
        }
        while line != end && !empty_line(doc, line) {
            line = if forward { line + 1 } else { line - 1 };
        }
    }
    match forward && !empty_line(doc, line) {
        true => doc.line_end(line),
        false => doc.line_start(line),
    }
}

/// Motions needing nothing but their name. `g` stands for `gg`.
pub(super) fn motion(doc: &Document, name: char, count: Option<usize>) -> Option<Target> {
    let cursor = doc.cursor();
    let line = doc.line_of(cursor);
    let (start, end) = (doc.line_start(line), doc.line_end(line));
    let last = doc.rope().len_lines() - 1;
    let times = count.unwrap_or(1);
    let repeat = |step: &dyn Fn(usize) -> usize| (0..times).fold(cursor, |p, _| step(p));
    let (pos, kind) = match name {
        'h' => (cursor.saturating_sub(times).max(start), Kind::Exclusive),
        'l' => (cursor.saturating_add(times).min(end), Kind::Exclusive),
        'w' | 'W' => (repeat(&|p| next_word(doc, p, name == 'W')), Kind::Exclusive),
        'b' | 'B' => (repeat(&|p| previous_word(doc, p, name == 'B')), Kind::Exclusive),
        'e' | 'E' => (repeat(&|p| word_end(doc, p, name == 'E')), Kind::Inclusive),
        '0' => (start, Kind::Exclusive),
        '^' => (doc.first_non_blank(line), Kind::Exclusive),
        '$' => {
            let line = line.saturating_add(times - 1).min(last);
            let kind = match doc.line_start(line) == doc.line_end(line) {
                true => Kind::Exclusive,
                false => Kind::Inclusive,
            };
            (super::last_of(doc, line), kind)
        }
        'g' | 'G' => {
            let fallback = if name == 'g' { 0 } else { last };
            let line = count.map_or(fallback, |n| n.saturating_sub(1)).min(last);
            (doc.first_non_blank(line), Kind::Linewise)
        }
        '%' => {
            let from = (cursor..end).find(|&p| "()[]{}".contains(doc.rope().char(p)))?;
            (matching(doc, from)?, Kind::Inclusive)
        }
        '{' | '}' => (paragraph(doc, name == '}', times), Kind::Exclusive),
        _ => return None,
    };
    Some(Target { pos, kind })
}
