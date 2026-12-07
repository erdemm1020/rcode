//! The settings window: boxes in the manner of system monitors.
use super::{clean, row};
use crate::app::{App, Control, SettingsAreas, SettingsWindow, first_category};
use crate::settings::CATEGORIES;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Paragraph, Widget, Wrap};
use unicode_width::UnicodeWidthStr;

const WIDTH: u16 = 104;
const HEIGHT: u16 = 32;
const CATEGORY_WIDTH: u16 = 20;
const HELP_HEIGHT: u16 = 4;
const KEYS: &str =
    " ↑↓ choisir  ←→ changer  Tab catégorie  / chercher  r défaut  o fichier  q fermer";
const SHORT_KEYS: &str = " ↑↓ ←→ changer  Tab suite  / chercher  q fermer";
const SEARCH_KEYS: &str = " Tapez pour filtrer  ↑↓ choisir  ←→ changer  Échap quitter la recherche";

struct Layout {
    areas: SettingsAreas,
    categories: Rect,
    list: Rect,
    help: Rect,
    keys: Rect,
}

pub(super) fn inside(area: Rect) -> Rect {
    Rect {
        x: area.x + area.width.min(1),
        y: area.y + area.height.min(1),
        width: area.width.saturating_sub(2),
        height: area.height.saturating_sub(2),
    }
}

/// Large screens keep some of the editor visible around the window.
fn layout(screen: Rect) -> Layout {
    let fitted = |all: u16, room: u16, most: u16| match all >= room {
        true => (all - 4).min(most),
        false => all,
    };
    let width = fitted(screen.width, 80, WIDTH);
    let height = fitted(screen.height, 20, HEIGHT);
    let frame = Rect {
        x: screen.x + (screen.width - width) / 2,
        y: screen.y + (screen.height - height) / 2,
        width,
        height,
    };
    let content = inside(frame);
    let keys = Rect { y: content.bottom().saturating_sub(1), height: 1, ..content };
    let help_height = if content.height >= 12 { HELP_HEIGHT } else { 0 };
    let body = Rect { height: content.height.saturating_sub(help_height + 1), ..content };
    let help = Rect { y: body.bottom(), height: help_height, ..content };
    let side = CATEGORY_WIDTH.min(content.width / 3);
    let categories = Rect { width: side, ..body };
    let list = Rect { x: body.x + side, width: body.width - side, ..body };
    let close = Rect { x: frame.right().saturating_sub(5), y: frame.y, width: 3, height: 1 };
    let areas = SettingsAreas { frame, close, categories: inside(categories), list: inside(list) };
    Layout { areas, categories, list, help, keys }
}

pub fn areas(screen: Rect) -> SettingsAreas {
    layout(screen).areas
}

pub(super) fn panel(buf: &mut Buffer, area: Rect, title: &str, border: Style, label: Style) {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(border)
        .title(Line::from(Span::styled(format!(" {title} "), label)))
        .render(area, buf);
}

/// At most `room` columns, an ellipsis showing that something is missing.
pub(super) fn cut(text: &str, room: usize) -> String {
    if text.width() <= room {
        return text.to_string();
    }
    let mut kept: String = text.chars().take(room.saturating_sub(1)).collect();
    while kept.width() >= room && kept.pop().is_some() {}
    kept + "…"
}

/// Returns where the text cursor goes while searching.
pub fn draw(
    buf: &mut Buffer,
    app: &App,
    window: &SettingsWindow,
    screen: Rect,
) -> Option<Position> {
    let Layout { areas, categories, list, help, keys } = layout(screen);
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
    panel(buf, areas.frame, "Réglages", border, accent);
    buf.set_stringn(areas.close.x, areas.close.y, "[×]", 3, label);
    panel(buf, categories, "Catégories", border, label);
    let query = clean(&window.query.text);
    let title = match window.searching {
        true => format!("Recherche : {query}"),
        false => CATEGORIES[window.category].to_string(),
    };
    panel(buf, list, &title, border, accent);

    let first = first_category(window.category, areas.categories.height);
    for (offset, y) in (areas.categories.top()..areas.categories.bottom()).enumerate() {
        let Some(name) = CATEGORIES.get(first + offset) else { break };
        let here = first + offset == window.category && !window.searching;
        let style = if here { theme.panel_focused } else { base };
        let mark = if here { "▸" } else { " " };
        let line = Rect { y, height: 1, ..areas.categories };
        row(buf, line, Line::from(format!(" {mark} {name}")), style);
    }

    let rows = app.settings_rows();
    for (offset, y) in (areas.list.top()..areas.list.bottom()).enumerate() {
        let index = window.top + offset;
        let Some(entry) = rows.get(index) else { break };
        let selected = index == window.row;
        let style = if selected { theme.panel_focused } else { base };
        let line = Rect { y, height: 1, ..areas.list };
        let waiting = selected && window.capture.is_some();
        let value = if waiting { "appuyez sur une touche…".into() } else { entry.display() };
        let width = usize::from(line.width);
        // The value keeps its place; a long name is cut.
        let room = width.saturating_sub(value.width() + 5);
        let name = cut(&clean(&entry.label), room);
        let gap = width.saturating_sub(name.width() + value.width() + 4);
        let colour = match entry.control {
            _ if selected => style,
            Control::Switch(true) => style.patch(theme.git_added),
            Control::Switch(false) => style.patch(theme.hint),
            Control::Stepper => style.patch(theme.syntax("string")),
            Control::Key => style.patch(theme.syntax("number")),
        };
        let mark = if entry.changed { "•" } else { " " };
        let spans = vec![
            Span::styled(format!(" {mark} "), style.patch(theme.git_modified)),
            Span::raw(name),
            Span::raw(" ".repeat(gap)),
            Span::styled(value, colour),
        ];
        row(buf, line, Line::from(spans), style);
    }
    if rows.is_empty() {
        row(buf, Rect { height: 1, ..areas.list }, Line::from("   Aucun réglage"), hint);
    }

    if help.height > 0 {
        panel(buf, help, "Aide", border, label);
        // A message about the last change takes the place of the explanation.
        let text = match app.status() {
            "" => rows.get(window.row).map_or("", |r| r.help.as_str()).to_string(),
            status => clean(status),
        };
        Paragraph::new(text).style(base).wrap(Wrap { trim: true }).render(inside(help), buf);
    }
    let text = match window.searching {
        true => SEARCH_KEYS,
        false if usize::from(keys.width) < KEYS.width() => SHORT_KEYS,
        false => KEYS,
    };
    row(buf, keys, Line::from(text), hint);
    let before = &window.query.text[..window.query.byte_at(window.query.cursor)];
    let x = list.x + (" Recherche : ".width() + clean(before).width()) as u16 + 1;
    (window.searching && x < list.right()).then(|| Position::new(x, list.y))
}
