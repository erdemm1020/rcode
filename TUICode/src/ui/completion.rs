//! The completion popup.
use super::{clean, row};
use crate::app::{App, Completion};
use crate::icons;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Widget};
use unicode_width::UnicodeWidthStr;

const MIN_WIDTH: usize = 24;
const MAX_WIDTH: usize = 64;
const HEIGHT: u16 = 10;
/// Cells before the label: space, icon, space.
const MARGIN: u16 = 3;

/// Below the cursor, or above when there is no room; labels line up with the word.
pub fn area(app: &App, popup: &Completion, cursor: Position, bounds: Rect) -> Rect {
    let doc = app.doc();
    let typed = doc.visual_col(doc.cursor()).saturating_sub(doc.visual_col(popup.start)) as u16;
    // Measuring the first items is enough, even for huge lists.
    let longest = popup
        .shown
        .iter()
        .take(100)
        .map(|&i| popup.items[i].label.width() + popup.items[i].detail.width())
        .max()
        .unwrap_or(0);
    let width = (longest + 6).clamp(MIN_WIDTH, MAX_WIDTH) as u16;
    let width = width.min(bounds.width);
    let height = (popup.shown.len().min(usize::from(HEIGHT)) as u16).min(bounds.height);
    let x = cursor
        .x
        .saturating_sub(typed.saturating_add(MARGIN))
        .min(bounds.right().saturating_sub(width))
        .max(bounds.x);
    let below = cursor.y.saturating_add(1);
    let y = match below.saturating_add(height) <= bounds.bottom() {
        true => below,
        false => cursor.y.saturating_sub(height),
    };
    Rect { x, y, width, height }.intersection(bounds)
}

pub fn draw(buf: &mut Buffer, app: &App, popup: &Completion, area: Rect) {
    let theme = app.theme();
    Clear.render(area.intersection(buf.area), buf);
    for (offset, y) in (area.top()..area.bottom()).enumerate() {
        let line = Rect { y, height: 1, ..area };
        let index = popup.top + offset;
        let Some(item) = popup.shown.get(index).map(|&i| &popup.items[i]) else { continue };
        let style = match index == popup.selected {
            true => theme.panel_focused,
            false => theme.popup,
        };
        let (icon, color) = icons::symbol(item.kind, app.config().ui.icons);
        let spans = vec![
            Span::styled(format!(" {icon} "), style.fg(color)),
            Span::raw(clean(&item.label)),
            Span::styled(format!("  {}", clean(&item.detail)), style.patch(theme.hint)),
        ];
        row(buf, line, Line::from(spans), style);
    }
}
