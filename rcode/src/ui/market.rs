//! The theme market window: the list, and the selected theme on a sample.
use super::settings::{cut, inside, panel};
use super::{clean, row};
use crate::app::{App, MarketAreas, MarketWindow, ThemeState};
use crate::theme::Theme;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Widget};
use unicode_width::UnicodeWidthStr;

const WIDTH: u16 = 104;
const HEIGHT: u16 = 32;
const LIST_WIDTH: u16 = 40;
const KEYS: &str =
    " Entrée installer et utiliser  i installer  Suppr retirer  u actualiser  / chercher  q fermer";
const SHORT_KEYS: &str = " Entrée utiliser  i installer  u actualiser  q fermer";
const SEARCH_KEYS: &str = " Tapez pour filtrer  ↑↓ choisir  Entrée installer  Échap quitter";

/// `(capture, text)` pieces of the sample; an empty capture is plain text.
pub const SAMPLE: &[&[(&str, &str)]] = &[
    &[("comment", "// Un aperçu du thème")],
    &[("keyword", "use"), ("", " "), ("module", "std"), ("delimiter", "::"), ("type", "fmt;")],
    &[],
    &[
        ("keyword", "fn"),
        ("", " "),
        ("function", "saluer"),
        ("punctuation", "("),
        ("variable.parameter", "nom"),
        ("delimiter", ": "),
        ("type", "&str"),
        ("punctuation", ") {"),
    ],
    &[
        ("", "    "),
        ("keyword", "let"),
        ("", " n "),
        ("operator", "= "),
        ("number", "42"),
        ("delimiter", ";"),
    ],
    &[
        ("", "    "),
        ("function.macro", "println!"),
        ("punctuation", "("),
        ("string", "\"salut {nom} {n}\""),
        ("punctuation", ");"),
    ],
    &[
        ("", "    "),
        ("variable.builtin", "self"),
        ("delimiter", "."),
        ("property", "total"),
        ("operator", " += "),
        ("constant", "MAX"),
        ("delimiter", ";"),
    ],
    &[("punctuation", "}")],
];
/// Line of the sample shown as the one with the cursor.
pub const CURRENT: usize = 4;

struct Layout {
    areas: MarketAreas,
    list: Rect,
    preview: Rect,
    detail: Rect,
    keys: Rect,
}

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
    let detail = Rect { y: keys.y.saturating_sub(1), height: content.height.min(1), ..content };
    let body = Rect { height: content.height.saturating_sub(2), ..content };
    // A narrow screen keeps the list only.
    let side = match content.width >= 64 {
        true => LIST_WIDTH.min(content.width / 2),
        false => content.width,
    };
    let list = Rect { width: side, ..body };
    let preview = Rect { x: body.x + side, width: body.width - side, ..body };
    let close = Rect { x: frame.right().saturating_sub(5), y: frame.y, width: 3, height: 1 };
    Layout { areas: MarketAreas { frame, close, list: inside(list) }, list, preview, detail, keys }
}

pub fn areas(screen: Rect) -> MarketAreas {
    layout(screen).areas
}

/// A small editor window drawn with the colours of `theme`.
fn sample(buf: &mut Buffer, theme: &Theme, area: Rect) {
    if area.width < 10 || area.height < 3 {
        return;
    }
    let base = Style::reset().patch(theme.text);
    Clear.render(area, buf);
    buf.set_style(area, base);
    let at = |y: u16| Rect { y, height: 1, ..area };
    let tabs = Line::from(vec![
        Span::styled(" main.rs × ", base.patch(theme.tab_focused)),
        Span::styled(" lib.rs × ", base.patch(theme.tab_bar)),
    ]);
    row(buf, at(area.y), tabs, base.patch(theme.tab_bar));
    let rows = usize::from(area.height - 2);
    for (index, pieces) in SAMPLE.iter().take(rows).enumerate() {
        let current = index == CURRENT;
        let style = if current { base.patch(theme.current_line) } else { base };
        let number = if current { theme.gutter_current } else { theme.gutter };
        let mut spans = vec![Span::styled(format!(" {:>2}  ", index + 1), style.patch(number))];
        spans.extend(
            pieces
                .iter()
                .map(|(capture, text)| Span::styled(*text, style.patch(theme.syntax(capture)))),
        );
        row(buf, at(area.y + 1 + index as u16), Line::from(spans), style);
    }
    let below = area.y + 1 + rows.min(SAMPLE.len()) as u16;
    if below + 3 < area.bottom() {
        let selected = Line::from(vec![
            Span::raw("     "),
            Span::styled("texte sélectionné", base.patch(theme.selection)),
            Span::raw("  "),
            Span::styled("erreur", base.patch(theme.error)),
        ]);
        row(buf, at(below + 1), selected, base);
        let git = Line::from(vec![
            Span::styled("     + ajouté ", base.patch(theme.git_added)),
            Span::styled(" ~ modifié ", base.patch(theme.git_modified)),
            Span::styled(" - retiré", base.patch(theme.git_deleted)),
        ]);
        row(buf, at(below + 2), git, base);
    }
    let status = Line::from(" main   Lg 5, Col 9   Rust");
    row(buf, at(area.bottom() - 1), status, base.patch(theme.status));
}

/// Returns where the text cursor goes while searching.
pub fn draw(buf: &mut Buffer, app: &App, window: &MarketWindow, screen: Rect) -> Option<Position> {
    let Layout { areas, list, preview, detail, keys } = layout(screen);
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
    panel(buf, areas.frame, "Marché des thèmes", border, accent);
    buf.set_stringn(areas.close.x, areas.close.y, "[×]", 3, label);
    let query = clean(&window.query.text);
    let title = match window.searching {
        true => format!("Recherche : {query}"),
        false => "Thèmes".to_string(),
    };
    panel(buf, list, &title, border, accent);

    let rows = app.market_rows();
    for (offset, y) in (areas.list.top()..areas.list.bottom()).enumerate() {
        let index = window.top + offset;
        let Some(entry) = rows.get(index) else { break };
        let selected = index == window.row;
        let style = if selected { theme.panel_focused } else { base };
        let line = Rect { y, height: 1, ..areas.list };
        let (mark, word, colour) = match entry.state {
            ThemeState::Used => ("●", "utilisé", theme.git_added),
            ThemeState::Installed => ("✓", "installé", theme.syntax("function")),
            ThemeState::Included => ("◆", "fourni", theme.hint),
            ThemeState::Available => (" ", "", theme.hint),
        };
        let colour = if selected { style } else { style.patch(colour) };
        let width = usize::from(line.width);
        let name = cut(&clean(&entry.title), width.saturating_sub(word.width() + 5));
        let gap = width.saturating_sub(name.width() + word.width() + 4);
        let spans = vec![
            Span::styled(format!(" {mark} "), colour),
            Span::raw(name),
            Span::raw(" ".repeat(gap)),
            Span::styled(word, colour),
        ];
        row(buf, line, Line::from(spans), style);
    }
    if rows.is_empty() {
        row(buf, Rect { height: 1, ..areas.list }, Line::from("   Aucun thème"), hint);
    }

    if preview.width > 0 {
        panel(buf, preview, "Aperçu", border, label);
        match app.market_preview() {
            Some(shown) => sample(buf, &shown, inside(preview)),
            None if !rows.is_empty() => {
                let area = Rect { height: 1, ..inside(preview) };
                row(buf, area, Line::from("  Aperçu après installation"), hint);
            }
            None => {}
        }
    }
    // A message about the last operation takes the place of the description.
    let text = match app.status() {
        "" => rows.get(window.row).map_or_else(String::new, |r| clean(&r.origin)),
        status => clean(status),
    };
    row(buf, detail, Line::from(format!(" {text}")), label);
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
