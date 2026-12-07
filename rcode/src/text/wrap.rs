//! Long lines folded into rows. A row shows a run of the columns of its line:
//! widths, tabs included, are those of the unfolded line.
use super::Document;
use super::layout::{grapheme_width, graphemes};

/// Where a row starts in its line.
#[derive(Clone, Copy, Default, Debug)]
pub struct Row {
    pub byte: usize,
    pub ch: usize,
    pub col: usize,
}

/// Starts of the rows of a line on rows of `room` cells. A cut falls after the
/// last blank of the row when there is one.
pub fn rows(line: &str, room: usize, tab_width: usize) -> Vec<Row> {
    let room = room.max(1);
    let mut rows = vec![Row::default()];
    let mut here = Row::default();
    let (mut start, mut blank) = (0, None::<Row>);
    for g in graphemes(line) {
        let width = grapheme_width(g, here.col, tab_width);
        // The word being read moves down; one longer than a row is cut anywhere.
        while here.col + width > start + room && here.col > start {
            let cut = blank.take().filter(|b| b.col > start).unwrap_or(here);
            rows.push(cut);
            start = cut.col;
        }
        here.byte += g.len();
        here.ch += g.chars().count();
        here.col += width;
        if g == " " || g == "\t" {
            blank = Some(here);
        }
    }
    rows
}

impl Document {
    /// The rows of the whole of `line`.
    pub fn wrapped(&self, line: usize, room: usize) -> Vec<Row> {
        rows(&self.line_prefix(line, usize::MAX), room, self.tab_width)
    }

    /// At least the first `count` rows of `line`, reading no more than needed.
    pub fn wrapped_start(&self, line: usize, room: usize, count: usize) -> (Vec<Row>, String) {
        let chars = count.saturating_add(1).saturating_mul(room.max(1) * 2).saturating_add(64);
        let prefix = self.line_prefix(line, chars);
        (rows(&prefix, room, self.tab_width), prefix)
    }

    /// `(line, row, column within the row)` of `pos`.
    pub fn visual_row(&self, pos: usize, room: usize) -> (usize, usize, usize) {
        let (line, ch) = self.line_col(pos);
        // What follows decides where the row of `pos` is cut.
        let prefix = self.line_prefix(line, ch.saturating_add(room.max(1) * 4 + 64));
        let all = rows(&prefix, room, self.tab_width);
        let row = all.iter().rposition(|r| r.ch <= ch).unwrap_or(0);
        (line, row, self.visual_col(pos).saturating_sub(all[row].col))
    }

    /// The row `delta` rows away, stopping at both ends of the text.
    pub fn step_rows(&self, from: (usize, usize), delta: isize, room: usize) -> (usize, usize) {
        let last = self.rope.len_lines() - 1;
        let mut line = from.0.min(last);
        let mut count = self.wrapped(line, room).len();
        let mut row = from.1.min(count - 1);
        let mut left = delta.unsigned_abs();
        while left > 0 {
            if delta > 0 {
                if row + 1 < count {
                    let step = left.min(count - 1 - row);
                    (row, left) = (row + step, left - step);
                    continue;
                }
                if line == last {
                    break;
                }
                line += 1;
                count = self.wrapped(line, room).len();
                (row, left) = (0, left - 1);
            } else {
                if row > 0 {
                    let step = left.min(row);
                    (row, left) = (row - step, left - step);
                    continue;
                }
                if line == 0 {
                    break;
                }
                line -= 1;
                count = self.wrapped(line, room).len();
                (row, left) = (count - 1, left - 1);
            }
        }
        (line, row)
    }

    /// The position at column `x` of a row.
    pub fn pos_in_row(&self, line: usize, row: usize, x: usize, room: usize) -> usize {
        let line = line.min(self.rope.len_lines() - 1);
        let (all, _) = self.wrapped_start(line, room, row + 1);
        let row = row.min(all.len() - 1);
        let mut col = all[row].col + x;
        // The end of a row is the start of the next one: stay before it.
        if let Some(next) = all.get(row + 1) {
            col = col.min(next.col - 1);
        }
        self.pos_at_visual(line, col)
    }
}
