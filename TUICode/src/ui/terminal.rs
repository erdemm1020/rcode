//! The terminal panel: its tab bar and the screen of the current session.
use super::{clean, row};
use crate::app::{App, TabHit};
use crate::terminal::Panel;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

/// The button opening another terminal.
const NEW: &str = " + ";
const ICON: &str = "\u{f489}";

fn label(app: &App, panel: &Panel, index: usize) -> String {
    let session = &panel.sessions[index];
    let icon = if app.config().ui.icons { format!("{ICON} ") } else { String::new() };
    format!(" {icon}{} {} × ", clean(&session.name), session.id)
}

/// Places the tabs, and the new terminal button after them.
pub fn layout(app: &App, area: Rect) -> (Vec<TabHit>, Rect) {
    let panel = app.terminals();
    let mut x = area.x;
    let mut hits = Vec::new();
    for index in 0..panel.len() {
        let width = label(app, panel, index).width() as u16;
        if x >= area.right() {
            break;
        }
        let end = x.saturating_add(width);
        hits.push(TabHit { index, start: x, end: end.min(area.right()), close: end - 2 });
        x = end;
    }
    let new = Rect { x, width: NEW.width() as u16, ..area }.intersection(area);
    (hits, new)
}

fn color(color: vt100::Color, default: Option<Color>) -> Color {
    match color {
        vt100::Color::Default => default.unwrap_or(Color::Reset),
        vt100::Color::Idx(index) => Color::Indexed(index),
        vt100::Color::Rgb(r, g, b) => Color::Rgb(r, g, b),
    }
}

fn tabs(buf: &mut Buffer, app: &App, area: Rect, hits: &[TabHit], new: Rect, focused: bool) {
    let (theme, panel) = (app.theme(), app.terminals());
    row(buf, area, Line::default(), theme.tab_bar);
    for hit in hits {
        let style = match (hit.index == panel.active, focused) {
            (true, true) => theme.tab_focused,
            (true, false) => theme.tab_shown,
            _ => theme.tab_bar,
        };
        let slot = Rect { x: hit.start, width: hit.end - hit.start, ..area };
        row(buf, slot, Line::from(label(app, panel, hit.index)), style);
    }
    row(buf, new, Line::from(NEW), theme.tab_bar);
    let back = panel.current().map_or(0, |s| s.screen.vt().scrollback());
    if back > 0 {
        let text = format!("↑ {back} ");
        let width = (text.width() as u16).min(area.width);
        let corner = Rect { x: area.right() - width, width, ..area };
        row(buf, corner, Line::from(Span::raw(text)), theme.tab_bar);
    }
}

/// Draws the panel and returns where its cursor goes, if shown.
pub fn draw(
    buf: &mut Buffer,
    app: &App,
    (bar, hits, new): (Rect, &[TabHit], Rect),
    area: Rect,
) -> Option<Position> {
    let focused = app.terminal_focused();
    tabs(buf, app, bar, hits, new, focused);
    let theme = app.theme();
    let session = app.terminals().current()?;
    let screen = &session.screen;
    let vt = screen.vt();
    let (rows, cols) = vt.size();
    for y in 0..area.height.min(rows.get()) {
        for x in 0..area.width.min(cols.get()) {
            let Some(cell) = vt.cell(y, x) else { continue };
            if cell.is_wide_continuation() {
                continue;
            }
            let mut style = Style::new()
                .fg(color(cell.fgcolor(), theme.text.fg))
                .bg(color(cell.bgcolor(), theme.text.bg));
            for (wanted, modifier) in [
                (cell.bold(), Modifier::BOLD),
                (cell.dim(), Modifier::DIM),
                (cell.italic(), Modifier::ITALIC),
                (cell.underline(), Modifier::UNDERLINED),
                (cell.inverse(), Modifier::REVERSED),
            ] {
                if wanted {
                    style = style.add_modifier(modifier);
                }
            }
            if screen.is_selected(y, x) {
                style = style.patch(theme.selection);
            }
            let contents = cell.contents();
            let symbol = if contents.is_empty() { " " } else { contents };
            let room = usize::from(area.width - x);
            buf.set_stringn(area.x + x, area.y + y, symbol, room, style);
        }
    }
    let (y, x) = vt.cursor_position();
    let shown = focused && !vt.hide_cursor() && vt.scrollback() == 0;
    (shown && y < area.height && x < area.width).then(|| Position::new(area.x + x, area.y + y))
}
