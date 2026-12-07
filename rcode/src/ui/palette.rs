//! The command palette, floating at the top.
use super::{clean, row};
use crate::app::{App, Palette, PaletteMode, Target};
use crate::icons;
use crate::text::search::Matcher;
use crate::theme::Theme;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Widget};
use unicode_width::UnicodeWidthStr;

const WIDTH: u16 = 100;
const HEIGHT: u16 = 18;
const PROMPT: &str = " › ";
const REPLACE: &str = " Remplacer par › ";

/// The whole box, and the list of commands inside it.
pub fn areas(screen: Rect, palette: &Palette) -> (Rect, Rect) {
    let width = WIDTH.min(screen.width.saturating_sub(4));
    // Borders and the query take three rows, a replacement one more.
    let fields = 3 + u16::from(palette.replace.is_some());
    let wanted = (palette.matches.len() as u16).saturating_add(fields).min(HEIGHT);
    let frame = Rect {
        x: screen.x + (screen.width - width) / 2,
        y: screen.y + 1,
        width,
        height: wanted.min(screen.height.saturating_sub(2)),
    }
    .intersection(screen);
    let list = Rect {
        x: frame.x + 1,
        y: frame.y + fields - 1,
        width: frame.width.saturating_sub(2),
        height: frame.height.saturating_sub(fields),
    }
    .intersection(frame);
    (frame, list)
}

/// A line as it will be: each match struck out, followed by what replaces it.
fn replaced(
    theme: &Theme,
    style: Style,
    line: &str,
    query: &str,
    with: &str,
    case_sensitive: bool,
) -> Vec<Span<'static>> {
    let chars: Vec<char> = line.chars().collect();
    let text = |from: usize, to: usize| chars[from..to].iter().collect::<String>();
    let length = clean(query).chars().count();
    let matcher = Matcher::new(&clean(query), case_sensitive);
    let (mut spans, mut done) = (Vec::new(), 0);
    let removed = style.patch(theme.git_deleted).add_modifier(Modifier::CROSSED_OUT);
    for at in matcher.matches(chars.iter().copied()) {
        spans.push(Span::styled(text(done, at), style.patch(theme.hint)));
        spans.push(Span::styled(text(at, at + length), removed));
        spans.push(Span::styled(with.to_string(), style.patch(theme.git_added)));
        done = at + length;
    }
    spans.push(Span::styled(text(done, chars.len()), style.patch(theme.hint)));
    spans
}

/// Shown on the right of the query: what the search is doing, and its options.
pub fn note(palette: &Palette) -> String {
    let case = match palette.mode {
        PaletteMode::Text { case_sensitive: true } => "[Aa] ",
        PaletteMode::Text { .. } if palette.replace.is_some() => "Ctrl+T casse  ",
        PaletteMode::Text { .. } => "Ctrl+R remplacer  Ctrl+T casse  ",
        _ => "",
    };
    format!("{case}{} ", palette.note)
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
    let note = note(palette);
    let used = (PROMPT.width() + text.width() + 2) as u16;
    let room = query.width.saturating_sub(used).min(note.width() as u16);
    if room > 0 {
        let corner = Rect { x: query.right() - room, width: room, ..query };
        row(buf, corner, Line::from(note), theme.popup.patch(theme.hint));
    }

    let replacement = palette.replace.as_ref().map(|f| clean(&f.text));
    if let Some(text) = &replacement {
        let line = Rect { y: query.y + 1, ..query }.intersection(frame);
        row(buf, line, Line::from(format!("{REPLACE}{text}")), theme.popup);
        let keys = "Alt+Entrée tout remplacer  Suppr écarter ";
        let used = (REPLACE.width() + text.width() + 2) as u16;
        let room = line.width.saturating_sub(used).min(keys.width() as u16);
        if room == keys.width() as u16 {
            let corner = Rect { x: line.right() - room, width: room, ..line };
            row(buf, corner, Line::from(keys), theme.popup.patch(theme.hint));
        }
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
            Target::Command(_) => {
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
        spans.extend([Span::raw(label), Span::raw(" ".repeat(gap))]);
        match (&replacement, palette.mode) {
            (Some(with), PaletteMode::Text { case_sensitive }) => {
                spans.extend(replaced(
                    theme,
                    style,
                    &detail,
                    &palette.query.text,
                    with,
                    case_sensitive,
                ));
            }
            _ => spans.push(Span::styled(detail, style.patch(theme.hint))),
        }
        row(buf, line, Line::from(spans), style);
    }
    if palette.matches.is_empty() && list.height == 0 {
        return None;
    }
    let (field, lead, y) = match &palette.replace {
        Some(field) if palette.in_replace => (field, REPLACE, query.y + 1),
        _ => (&palette.query, PROMPT, query.y),
    };
    let before = &field.text[..field.byte_at(field.cursor)];
    let x = query.x + (lead.width() + clean(before).width()) as u16;
    (x < query.right() && y < frame.bottom()).then(|| Position::new(x, y))
}
