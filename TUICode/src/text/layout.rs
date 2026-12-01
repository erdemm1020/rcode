//! Terminal cell arithmetic for one line of text (without its line ending).
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// Same split as Unicode segmentation, much faster on long ASCII lines.
pub fn graphemes(line: &str) -> impl Iterator<Item = &str> {
    let mut rest = line;
    std::iter::from_fn(move || {
        let len = match rest.as_bytes() {
            [] => return None,
            [a] if a.is_ascii() => 1,
            [a, b, ..] if a.is_ascii() && b.is_ascii() && (*a, *b) != (b'\r', b'\n') => 1,
            _ => rest.graphemes(true).next()?.len(),
        };
        let (grapheme, tail) = rest.split_at(len);
        rest = tail;
        Some(grapheme)
    })
}

fn is_hidden(g: &str) -> bool {
    g.chars().next().is_some_and(char::is_control) || g.width() == 0
}

/// Cells taken by grapheme `g` when it starts at visual column `col`.
pub fn grapheme_width(g: &str, col: usize, tab_width: usize) -> usize {
    if g == "\t" {
        tab_width - col % tab_width
    } else if g.len() == 1 || is_hidden(g) {
        1
    } else {
        g.width()
    }
}

/// What to draw: control and invisible characters never reach the terminal.
pub fn symbol(g: &str) -> &str {
    if g == "\t" {
        " "
    } else if is_hidden(g) {
        "·"
    } else {
        g
    }
}

/// Visual column of the char at `char_idx`.
pub fn col_of(line: &str, char_idx: usize, tab_width: usize) -> usize {
    let (mut chars, mut col) = (0, 0);
    for g in graphemes(line) {
        if chars >= char_idx {
            break;
        }
        chars += g.chars().count();
        col += grapheme_width(g, col, tab_width);
    }
    col
}

/// `(byte, char, column)` where the grapheme covering visual column `target` starts,
/// or the end of the line.
pub fn skip_to(line: &str, target: usize, tab_width: usize) -> (usize, usize, usize) {
    let (mut byte, mut chars, mut col) = (0, 0, 0);
    for g in graphemes(line) {
        let width = grapheme_width(g, col, tab_width);
        if col + width > target {
            break;
        }
        byte += g.len();
        chars += g.chars().count();
        col += width;
    }
    (byte, chars, col)
}

/// Char index of the grapheme covering visual column `target` (or the line end).
pub fn char_at_col(line: &str, target: usize, tab_width: usize) -> usize {
    skip_to(line, target, tab_width).1
}
