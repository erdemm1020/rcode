//! The context menu, floating beside the pointer.
use super::row;
use super::settings::cut;
use crate::app::{App, Menu};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Widget};
use unicode_width::UnicodeWidthStr;

const MIN_WIDTH: u16 = 30;
/// Borders, margins and the gap before the shortcut.
const AROUND: usize = 8;

/// At the pointer, pushed back inside the screen.
pub fn area(menu: &Menu, screen: Rect) -> Rect {
    let widest = menu.rows.iter().flatten().map(|e| e.label.width() + e.shortcut.width()).max();
    let width = ((widest.unwrap_or(0) + AROUND) as u16).max(MIN_WIDTH).min(screen.width);
    let height = (menu.rows.len() as u16 + 2).min(screen.height);
    let (x, y) = menu.at;
    let y = match y.saturating_add(height) <= screen.bottom() {
        true => y,
        // Above the pointer when there is no room below.
        false => y.saturating_sub(height).min(screen.bottom() - height),
    };
    Rect { x: x.min(screen.right() - width), y, width, height }
}

pub fn draw(buf: &mut Buffer, app: &App, menu: &Menu, frame: Rect) {
    if frame.width < 4 || frame.height < 3 {
        return;
    }
    let theme = app.theme();
    Clear.render(frame, buf);
    let border = theme.popup.patch(theme.popup_border);
    Block::bordered().border_type(BorderType::Rounded).style(border).render(frame, buf);
    let inner = usize::from(frame.width - 2);
    for (offset, y) in (frame.y + 1..frame.bottom() - 1).enumerate() {
        let index = menu.top + offset;
        let line = Rect { x: frame.x + 1, y, width: frame.width - 2, height: 1 };
        let Some(entry) = menu.rows.get(index) else { continue };
        let Some(entry) = entry else {
            let rule = format!("├{}┤", "─".repeat(inner));
            buf.set_stringn(frame.x, y, rule, usize::from(frame.width), border);
            continue;
        };
        let selected = index == menu.selected && entry.enabled;
        let style = match (selected, entry.enabled) {
            (true, _) => theme.panel_focused,
            (false, true) => theme.popup,
            (false, false) => theme.popup.patch(theme.hint),
        };
        let aside = if selected { style } else { style.patch(theme.hint) };
        let label = cut(&entry.label, inner.saturating_sub(entry.shortcut.width() + 4));
        let used = label.width() + entry.shortcut.width() + 4;
        let spans = vec![
            Span::raw(format!("  {label}")),
            Span::raw(" ".repeat(inner.saturating_sub(used))),
            Span::styled(format!("{}  ", entry.shortcut), aside),
        ];
        row(buf, line, Line::from(spans), style);
    }
}
