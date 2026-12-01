//! The command palette, floating at the top.
use super::{clean, row};
use crate::app::{App, Palette, PaletteMode, Target};
use crate::icons;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Widget};
use unicode_width::UnicodeWidthStr;

const WIDTH: u16 = 100;
const HEIGHT: u16 = 18;
const PROMPT: &str = " › ";

/// The whole box, and the list of commands inside it.
pub fn areas(screen: Rect, palette: &Palette) -> (Rect, Rect) {
    let width = WIDTH.min(screen.width.saturating_sub(4));
    // Borders and the query take three rows.
    let wanted = (palette.matches.len() as u16).saturating_add(3).min(HEIGHT);
    let frame = Rect {
        x: screen.x + (screen.width - width) / 2,
        y: screen.y + 1,
        width,
        height: wanted.min(screen.height.saturating_sub(2)),
    }
    .intersection(screen);
    let list = Rect {
        x: frame.x + 1,
        y: frame.y + 2,
        width: frame.width.saturating_sub(2),
        height: frame.height.saturating_sub(3),
    }
    .intersection(frame);
    (frame, list)
}

/// Returns the position of the text cursor.
pub fn draw(
    buf: &mut Buffer,
    app: &App,
    palette: &Palette,
    frame: Rect,
    list: Rect,
) -> Option<Position> {
    if frame.width < 3 || frame.height < 3 {
        return None;
    }
    let theme = app.theme();
    Clear.render(frame, buf);
    Block::bordered().border_type(BorderType::Rounded).style(theme.popup_border).render(frame, buf);
    let query = Rect { x: frame.x + 1, y: frame.y + 1, width: frame.width - 2, height: 1 };
    let text = clean(&palette.query.text);
    row(buf, query, Line::from(format!("{PROMPT}{text}")), theme.popup);
    // On the right: what the search is doing, and its options.
    let case = match palette.mode {
        PaletteMode::Text { case_sensitive: true } => "[Aa] ",
        PaletteMode::Text { .. } => "Ctrl+T casse  ",
        _ => "",
    };
    let note = format!("{case}{} ", palette.note);
    let used = (PROMPT.width() + text.width() + 2) as u16;
    let room = query.width.saturating_sub(used).min(note.width() as u16);
    if room > 0 {
        let corner = Rect { x: query.right() - room, width: room, ..query };
        row(buf, corner, Line::from(note), theme.popup.patch(theme.hint));
    }

    for (offset, y) in (list.top()..list.bottom()).enumerate() {
        let line = Rect { y, height: 1, ..list };
        let index = palette.top + offset;
        let Some(item) = palette.matches.get(index).and_then(|&i| palette.items.get(i)) else {
            row(buf, line, Line::default(), theme.popup);
            continue;
        };
        let style = match index == palette.selected {
            true => theme.panel_focused,
            false => theme.popup,
        };
        let (label, detail) = (clean(&item.label), clean(&item.detail));
        // Shortcuts are aligned on the right; previews follow their place.
        let gap = match item.target {
            Target::Command(_) | Target::Setting(_) | Target::Binding(_) => {
                usize::from(line.width).saturating_sub(label.width() + detail.width() + 2)
            }
            Target::File(_) | Target::Place { .. } => 2,
        };
        let mut spans = vec![Span::raw(" ")];
        if let Target::File(path) = &item.target
            && app.config().ui.icons
        {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let (icon, color) = icons::entry(&name, false, false, true);
            spans.push(Span::styled(format!("{icon} "), style.fg(color)));
        }
        spans.extend([
            Span::raw(label),
            Span::raw(" ".repeat(gap)),
            Span::styled(detail, style.patch(theme.hint)),
        ]);
        row(buf, line, Line::from(spans), style);
    }
    if palette.matches.is_empty() && list.height == 0 {
        return None;
    }
    let before = &palette.query.text[..palette.query.byte_at(palette.query.cursor)];
    let x = query.x + (PROMPT.width() + clean(before).width()) as u16;
    (x < query.right()).then(|| Position::new(x, query.y))
}
