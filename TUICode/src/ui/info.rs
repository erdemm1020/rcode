//! The popup saying what is under the pointer.
use super::clean;
use crate::app::{App, Info, InfoKind};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Paragraph, Widget, Wrap};
use unicode_width::UnicodeWidthStr;

const WIDTH: u16 = 72;
const HEIGHT: u16 = 14;
/// Borders and one column of margin on each side.
const AROUND: u16 = 4;

fn wrapped_rows(info: &Info, width: usize) -> usize {
    info.lines.iter().map(|l| l.text.width().div_ceil(width.max(1)).max(1)).sum()
}

/// Above the name when there is room, else under it.
pub fn area(info: &Info, anchor: (u16, u16), screen: Rect) -> Rect {
    let widest = info.lines.iter().map(|l| l.text.width()).max().unwrap_or(0) as u16;
    let width = widest.saturating_add(AROUND).clamp(24, WIDTH).min(screen.width);
    let rows = wrapped_rows(info, usize::from(width.saturating_sub(AROUND))) as u16;
    let (x, y) = anchor;
    let above = y.saturating_sub(screen.y);
    let below = screen.bottom().saturating_sub(y + 1);
    let wanted = rows.saturating_add(2).min(HEIGHT);
    let (top, height) = match above >= wanted || above > below {
        true => (y - wanted.min(above), wanted.min(above)),
        false => (y + 1, wanted.min(below)),
    };
    Rect { x: x.min(screen.right().saturating_sub(width)), y: top, width, height }
}

pub fn draw(buf: &mut Buffer, app: &App, info: &Info, frame: Rect) {
    if frame.width < 8 || frame.height < 3 {
        return;
    }
    let theme = app.theme();
    let base = theme.popup;
    Clear.render(frame, buf);
    buf.set_style(frame, base);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(base.patch(theme.popup_border));
    let inside = block.inner(frame);
    block.render(frame, buf);
    let text: Vec<Line> = info
        .lines
        .iter()
        .map(|line| {
            let style: Style = match line.kind {
                InfoKind::Text => base,
                InfoKind::Code => base.patch(theme.syntax("function")),
                InfoKind::Error => base.patch(theme.error_gutter),
                InfoKind::Warning => base.patch(theme.warning_gutter),
            };
            Line::from(Span::styled(clean(&line.text), style))
        })
        .collect();
    let margin = Rect { x: inside.x + 1, width: inside.width.saturating_sub(2), ..inside };
    Paragraph::new(text).style(base).wrap(Wrap { trim: false }).render(margin, buf);
}
