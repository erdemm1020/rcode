//! The text of the editors and of the terminal: the cells drawn by the terminal
//! version, painted here. Colours, selection, errors and the rest come with them.
use crate::colors::pair;
use crate::paint::{Area, Painter};
use gpui::{Hsla, StrikethroughStyle, TextRun, UnderlineStyle, px};
use ratatui::buffer::{Buffer, Cell};
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

fn colours(p: &Painter, cell: &Cell) -> (Hsla, Hsla) {
    let style =
        Style { fg: Some(cell.fg), bg: Some(cell.bg), add_modifier: cell.modifier, ..Style::new() };
    pair(style, (p.ink.text, p.ink.back))
}

fn run(p: &Painter, cell: &Cell, len: usize) -> TextRun {
    let (color, _) = colours(p, cell);
    let has = |wanted| cell.modifier.contains(wanted);
    let mut font = p.fonts.code.clone();
    if has(Modifier::BOLD) {
        font = font.bold();
    }
    if has(Modifier::ITALIC) {
        font = font.italic();
    }
    // Errors and warnings wave, links do not.
    let wavy = color == p.ink.error || color == p.ink.warning;
    let underline = has(Modifier::UNDERLINED).then(|| UnderlineStyle {
        thickness: px(1.0),
        color: Some(color),
        wavy,
    });
    let strikethrough = has(Modifier::CROSSED_OUT)
        .then(|| StrikethroughStyle { thickness: px(1.0), color: Some(color) });
    TextRun { len, font, color, background_color: None, underline, strikethrough }
}

/// Characters of one code gathered to be shaped together.
#[derive(Default)]
struct Segment {
    text: String,
    runs: Vec<TextRun>,
    column: u16,
}

impl Segment {
    fn flush(&mut self, p: &mut Painter, y: f32) {
        if !self.text.is_empty() {
            let text = std::mem::take(&mut self.text);
            let line = p.shape(text, &self.runs, p.fonts.size, Some(p.grid.cell));
            p.show(&line, p.grid.x(self.column), y, p.grid.line);
        }
        self.runs.clear();
    }
}

fn backgrounds(p: &mut Painter, buffer: &Buffer, area: Rect, row: u16) {
    let mut start = area.left();
    let mut current = p.ink.back;
    for x in area.left()..=area.right() {
        let colour = match x < area.right() {
            true => colours(p, &buffer[(x, row)]).1,
            false => p.ink.back,
        };
        if colour != current {
            if current != p.ink.back {
                let cells = Rect { x: start, y: row, width: x - start, height: 1 };
                let shape = p.area(cells);
                p.fill(shape, current);
            }
            (start, current) = (x, colour);
        }
    }
}

/// A change since the last commit, marked in the first column of the gutter.
fn mark(p: &mut Painter, symbol: &str, color: Hsla, x: f32, y: f32) -> bool {
    let line = p.grid.line;
    match symbol {
        "▎" => p.fill(Area { x: x + 1.0, y, w: 2.5, h: line }, color),
        "▁" => p.fill(Area { x: x + 1.0, y: y + line - 3.0, w: p.grid.cell, h: 3.0 }, color),
        _ => return false,
    }
    true
}

/// Paints the cells of `area`.
pub fn cells(p: &mut Painter, buffer: &Buffer, area: Rect) {
    let area = area.intersection(buffer.area);
    for row in area.top()..area.bottom() {
        backgrounds(p, buffer, area, row);
        let y = p.grid.y(row);
        let mut segment = Segment::default();
        for x in area.left()..area.right() {
            let cell = &buffer[(x, row)];
            let symbol = cell.symbol();
            if mark(p, symbol, colours(p, cell).0, p.grid.x(x), y) {
                segment.flush(p, y);
                continue;
            }
            let plain = symbol.len() == 1;
            let blank = symbol == " "
                && !cell.modifier.intersects(Modifier::UNDERLINED | Modifier::CROSSED_OUT);
            if blank && segment.text.is_empty() {
                continue;
            }
            if !plain {
                // Wide or composed characters keep their own shape.
                segment.flush(p, y);
                let run = run(p, cell, symbol.len());
                let line = p.shape(symbol.to_string(), &[run], p.fonts.size, None);
                p.show(&line, p.grid.x(x), y, p.grid.line);
                continue;
            }
            if segment.text.is_empty() {
                segment.column = x;
            }
            segment.text.push_str(symbol);
            segment.runs.push(run(p, cell, symbol.len()));
        }
        segment.flush(p, y);
    }
}
