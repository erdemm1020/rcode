//! The tab bar of a pane: ` icon name × `.
use super::{clean, row};
use crate::app::{App, PaneArea, TabHit};
use crate::icons;
use crate::text::Document;
use crate::workspace::{Pane, View};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

const MAX_NAME: usize = 30;

pub fn name(doc: &Document) -> String {
    let file = doc.path().and_then(|p| p.file_name()).map(|n| n.to_string_lossy());
    let name = file.or(doc.title().map(Into::into)).unwrap_or("[sans nom]".into());
    clean(&name)
}

/// The name of a tab, cut when too long.
pub fn title(app: &App, view: &View) -> String {
    let mut title = name(app.workspace().document(view.doc));
    if title.chars().count() > MAX_NAME {
        title = title.chars().take(MAX_NAME - 1).chain(['…']).collect();
    }
    title
}

fn width(app: &App, view: &View) -> u16 {
    let icon = if app.config().ui.icons { 2 } else { 0 };
    // space, icon, name, space, mark, space
    (title(app, view).width() + icon + 4) as u16
}

/// Places the tabs, skipping the first ones if needed to show the active one.
pub fn layout(app: &App, pane: &Pane, area: Rect) -> Vec<TabHit> {
    let widths: Vec<u16> = pane.views.iter().map(|v| width(app, v)).collect();
    let mut first = pane.active;
    let mut used = widths.get(first).copied().unwrap_or(0);
    while first > 0 && used.saturating_add(widths[first - 1]) <= area.width {
        first -= 1;
        used += widths[first];
    }
    let mut x = area.x;
    let mut hits = Vec::new();
    for (index, &w) in widths.iter().enumerate().skip(first) {
        if x >= area.right() {
            break;
        }
        let end = x.saturating_add(w);
        hits.push(TabHit { index, start: x, end: end.min(area.right()), close: end - 2 });
        x = end;
    }
    hits
}

pub fn draw(buf: &mut Buffer, app: &App, area: &PaneArea, focused: bool) {
    let theme = app.theme();
    row(buf, area.tabs, Line::default(), theme.tab_bar);
    let Some(pane) = app.workspace().pane_by_id(area.pane) else { return };
    for hit in &area.hits {
        let Some(view) = pane.views.get(hit.index) else { continue };
        let doc = app.workspace().document(view.doc);
        let style = match (hit.index == pane.active, focused) {
            (true, true) => theme.tab_focused,
            (true, false) => theme.tab_shown,
            _ => theme.tab_bar,
        };
        let title = title(app, view);
        let mut spans = vec![Span::raw(" ")];
        if app.config().ui.icons {
            let (icon, color) = icons::entry(&title, false, false, true);
            spans.push(Span::styled(format!("{icon} "), style.fg(color)));
        }
        let mark = if doc.is_modified() { "●" } else { "×" };
        let slant = match app.workspace().is_preview(view) {
            true => Modifier::ITALIC,
            false => Modifier::empty(),
        };
        spans.push(Span::styled(title, Style::new().add_modifier(slant)));
        spans.push(Span::raw(format!(" {mark} ")));
        let slot = Rect { x: hit.start, width: hit.end - hit.start, ..area.tabs };
        row(buf, slot, Line::from(spans), style);
    }
}
