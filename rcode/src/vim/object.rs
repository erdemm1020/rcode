//! Text objects: `iw`, `a(`, `i"`...
use super::motion::{class, matching};
use crate::text::Document;
use std::ops::Range;

fn word(doc: &Document, around: bool, big: bool) -> Option<Range<usize>> {
    let cursor = doc.cursor();
    let line = doc.line_of(cursor);
    let (start, end) = (doc.line_start(line), doc.line_end(line));
    if cursor >= end {
        return None;
    }
    let rope = doc.rope();
    let kind = class(rope.char(cursor), big);
    let same = |p: usize, kind| class(rope.char(p), big) == kind;
    let (mut from, mut to) = (cursor, cursor + 1);
    while from > start && same(from - 1, kind) {
        from -= 1;
    }
    while to < end && same(to, kind) {
        to += 1;
    }
    if around {
        // The blanks after the word, else those before it.
        let after = to;
        while to < end && same(to, 0) {
            to += 1;
        }
        while to == after && from > start && same(from - 1, 0) {
            from -= 1;
        }
    }
    Some(from..to)
}

/// The innermost pair of brackets around the cursor.
fn brackets(doc: &Document, open: char, close: char, around: bool) -> Option<Range<usize>> {
    let (rope, cursor) = (doc.rope(), doc.cursor());
    if cursor >= rope.len_chars() {
        return None;
    }
    let first = if rope.char(cursor) == open {
        cursor
    } else {
        let mut depth = 0;
        let mut chars = rope.chars_at(cursor);
        let mut at = cursor;
        loop {
            let c = chars.prev()?;
            at -= 1;
            if c == close {
                depth += 1;
            } else if c == open {
                if depth == 0 {
                    break at;
                }
                depth -= 1;
            }
        }
    };
    let last = matching(doc, first)?;
    Some(if around { first..last + 1 } else { first + 1..last })
}

/// A string on the cursor's line, or the next one.
fn quotes(doc: &Document, quote: char, around: bool) -> Option<Range<usize>> {
    let cursor = doc.cursor();
    let line = doc.line_of(cursor);
    let found: Vec<usize> = (doc.line_start(line)..doc.line_end(line))
        .filter(|&p| doc.rope().char(p) == quote)
        .collect();
    let pair = found.as_chunks::<2>().0.iter().find(|p| cursor <= p[1])?;
    let (first, last) = (pair[0], pair[1]);
    Some(if around { first..last + 1 } else { first + 1..last })
}

pub(super) fn object(doc: &Document, name: char, around: bool) -> Option<Range<usize>> {
    match name {
        'w' | 'W' => word(doc, around, name == 'W'),
        '(' | ')' | 'b' => brackets(doc, '(', ')', around),
        '{' | '}' | 'B' => brackets(doc, '{', '}', around),
        '[' | ']' => brackets(doc, '[', ']', around),
        '<' | '>' => brackets(doc, '<', '>', around),
        '"' | '\'' | '`' => quotes(doc, name, around),
        _ => None,
    }
}
