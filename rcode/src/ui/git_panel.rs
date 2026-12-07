//! The Git window: indexed files, the others, and the commit message.
use super::settings::{cut, inside, panel};
use super::{clean, row};
use crate::app::{App, GitAreas, GitPanel};
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Widget};
use unicode_width::UnicodeWidthStr;

const WIDTH: u16 = 90;
const HEIGHT: u16 = 28;
const KEYS: &str =
    " Espace indexer ou retirer  a tout indexer  u tout retirer  Entrée diff  c commit  q fermer";
const SHORT_KEYS: &str = " Espace indexer  a tout  c commit  Entrée diff  q fermer";
const MESSAGE_KEYS: &str = " Entrée faire le commit  Échap annuler";
const LABEL: &str = " Message › ";

/// What each line of the list shows: a title, or a row of the panel.
pub fn lines(panel: &GitPanel) -> Vec<(Option<usize>, String)> {
    let staged = panel.rows.iter().filter(|r| r.staged).count();
    let mut lines = Vec::new();
    for (index, entry) in panel.rows.iter().enumerate() {
        if index == 0 && entry.staged {
            lines.push((None, format!(" Indexés ({staged})")));
        }
        if index == staged {
            lines.push((None, format!(" Non indexés ({})", panel.rows.len() - staged)));
        }
        let mark = if entry.staged { "[x]" } else { "[ ]" };
        let name = match &entry.from {
            Some(from) => format!("{from} → {}", entry.path),
            None => entry.path.clone(),
        };
        lines.push((Some(index), format!("  {mark} {} {name}", entry.code)));
    }
    lines
}

fn frame_of(screen: Rect) -> Rect {
    let fitted = |all: u16, room: u16, most: u16| match all >= room {
        true => (all - 4).min(most),
        false => all,
    };
    let width = fitted(screen.width, 70, WIDTH);
    let height = fitted(screen.height, 16, HEIGHT);
    Rect {
        x: screen.x + (screen.width - width) / 2,
        y: screen.y + (screen.height - height) / 2,
        width,
        height,
    }
}

/// Where everything goes, and the first line of the list to show.
pub fn areas(screen: Rect, shown: &GitPanel) -> (GitAreas, usize) {
    let frame = frame_of(screen);
    let content = inside(frame);
    // Under the list: the message or a note, and the keys.
    let list = inside(Rect { height: content.height.saturating_sub(2), ..content });
    let all = lines(shown);
    let height = usize::from(list.height);
    let at = all.iter().position(|l| l.0 == Some(shown.selected)).unwrap_or(0);
    // A title stays visible above the first row of its section.
    let scroll = shown.scroll.min(at.saturating_sub(1)).max((at + 1).saturating_sub(height));
    let visible = all.iter().skip(scroll).take(height).map(|l| l.0).collect();
    let close = Rect { x: frame.right().saturating_sub(5), y: frame.y, width: 3, height: 1 };
    (GitAreas { frame, close, list, lines: visible }, scroll)
}

/// Returns where the text cursor goes while the message is typed.
pub fn draw(buf: &mut Buffer, app: &App, shown: &GitPanel, screen: Rect) -> Option<Position> {
    let (areas, scroll) = areas(screen, shown);
    if areas.frame.width < 24 || areas.frame.height < 8 {
        return None;
    }
    let theme = app.theme();
    let base = theme.popup;
    let border = base.patch(theme.popup_border);
    let label = base.patch(theme.label);
    let hint = base.patch(theme.hint);
    let accent = base.patch(theme.syntax("function")).add_modifier(Modifier::BOLD);
    Clear.render(areas.frame, buf);
    buf.set_style(areas.frame, base);
    let branch = app.branch().unwrap_or("");
    panel(buf, areas.frame, &format!("Git : {}", clean(branch)), border, accent);
    buf.set_stringn(areas.close.x, areas.close.y, "[×]", 3, label);
    let content = inside(areas.frame);
    let list = Rect { height: content.height.saturating_sub(2), ..content };
    panel(buf, list, "Changements", border, label);

    let all = lines(shown);
    for (offset, y) in (areas.list.top()..areas.list.bottom()).enumerate() {
        let Some((entry, text)) = all.get(scroll + offset) else { break };
        let line = Rect { y, height: 1, ..areas.list };
        let text = cut(&clean(text), usize::from(line.width));
        let style: Style = match entry {
            None => label.add_modifier(Modifier::BOLD),
            Some(index) if *index == shown.selected => theme.panel_focused,
            Some(index) => base.patch(match shown.rows.get(*index).map(|r| (r.staged, r.code)) {
                Some((true, _)) => theme.git_added,
                Some((_, 'D' | 'U')) => theme.git_deleted,
                Some((_, '?')) => theme.hint,
                _ => theme.git_modified,
            }),
        };
        row(buf, line, Line::from(text), style);
    }
    if all.is_empty() {
        let text = if shown.busy { "  Git travaille…" } else { "  Rien à commiter" };
        row(buf, Rect { height: 1, ..areas.list }, Line::from(text), hint);
    }

    let note = Rect { y: content.bottom().saturating_sub(2), height: 1, ..content };
    let keys = Rect { y: note.y + 1, ..note };
    let mut cursor = None;
    match &shown.message {
        // A refusal takes the keys' place; the message stays.
        Some(message) => {
            let text = clean(&message.text);
            let spans = vec![Span::styled(LABEL, accent), Span::raw(text.clone())];
            row(buf, note, Line::from(spans), base);
            let before = &message.text[..message.byte_at(message.cursor)];
            let x = note.x + (LABEL.width() + clean(before).width()) as u16;
            cursor = (x < note.right()).then(|| Position::new(x, note.y));
            let status = clean(app.status());
            let text =
                if status.is_empty() { MESSAGE_KEYS.to_string() } else { format!(" {status}") };
            row(buf, keys, Line::from(text), hint);
        }
        None => {
            row(buf, note, Line::from(format!(" {}", clean(app.status()))), label);
            let narrow = usize::from(keys.width) < KEYS.width();
            row(buf, keys, Line::from(if narrow { SHORT_KEYS } else { KEYS }), hint);
        }
    }
    cursor
}
