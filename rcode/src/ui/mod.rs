//! Drawing. Reads the application state, only reporting the geometry back.
mod bars;
mod completion;
mod editor;
mod explorer;
mod git_panel;
mod image;
mod info;
mod market;
mod menu;
mod palette;
mod settings;
mod tabs;
mod terminal;

/// Texts and places the window shares with the terminal drawing.
pub mod shared {
    pub use super::bars::{PromptText, prompt_text, status_text};
    pub use super::git_panel::{areas as git_areas, lines as git_lines};
    pub use super::market::{CURRENT, SAMPLE};
    pub use super::palette::note;
    pub use super::tabs::{name, title};
}

use crate::app::{App, PaneArea, Screen};
use crate::workspace::{Axis, Border};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Position, Rect};

fn gutter(app: &App, lines: usize, width: u16) -> u16 {
    match app.config().editor.line_numbers {
        true => (lines.to_string().len() as u16).max(3).saturating_add(2).min(width),
        false => 0,
    }
}

/// Splits `area` into panes, each with a tab bar above its text.
fn panes(app: &App, area: Rect) -> (Vec<PaneArea>, Vec<Border>) {
    let (areas, borders) = app.workspace().areas(area);
    let panes = areas
        .into_iter()
        .filter_map(|(id, area)| {
            let pane = app.workspace().pane_by_id(id)?;
            let doc = app.workspace().document(pane.views[pane.active].doc);
            let rows = if app.windowed() { 2 } else { 1 };
            let tabs = Rect { height: area.height.min(rows), ..area };
            let text = Rect { y: area.y + tabs.height, height: area.height - tabs.height, ..area };
            let gutter = match doc.is_image() {
                true => 0,
                false => gutter(app, doc.rope().len_lines(), text.width),
            };
            let hits = tabs::layout(app, pane, tabs);
            Some(PaneArea { pane: id, tabs, text, gutter, hits })
        })
        .collect();
    (panes, borders)
}

pub fn draw(frame: &mut Frame, app: &mut App) {
    if let Some(position) = compose(frame, app, true) {
        frame.set_cursor_position(position);
    }
}

/// Only the text of the editors and of the terminal, for a window painting the
/// rest by itself. Returns where their caret goes.
pub fn draw_text(frame: &mut Frame, app: &mut App) -> Option<Position> {
    compose(frame, app, false)
}

/// Places everything, then draws it; `chrome` is what surrounds the text.
fn compose(frame: &mut Frame, app: &mut App, chrome: bool) -> Option<Position> {
    let prompt_rows = app.prompt().map_or(0, |p| p.fields.len().max(1) as u16);
    let [main, prompt, status] = Layout::vertical([
        Constraint::Min(0),
        Constraint::Length(prompt_rows),
        Constraint::Length(1),
    ])
    .areas(frame.area());

    // The explorer leaves the editors some room, half of a narrow screen.
    let widest = main.width.saturating_sub(20).max(main.width / 2);
    let tree_width = match app.explorer() {
        Some(_) => app.explorer_columns().min(widest),
        None => 0,
    };
    let [tree, edge, rest] = Layout::horizontal([
        Constraint::Length(tree_width),
        Constraint::Length(tree_width.min(1)),
        Constraint::Min(0),
    ])
    .areas(main);
    // A shell sits under the editors, leaving them a few rows; Claude Code on
    // their right.
    let dock = rest;
    let side = app.terminals().on_side();
    let (rest, terminal_edge, panel) = if side {
        let width = app.side_width(dock.width);
        let [rest, edge, panel] = Layout::horizontal([
            Constraint::Min(0),
            Constraint::Length(width.min(1)),
            Constraint::Length(width),
        ])
        .areas(dock);
        (rest, edge, panel)
    } else {
        let height = match app.terminals().visible {
            true => app.terminal_height().min(dock.height.saturating_sub(3)),
            false => 0,
        };
        let [rest, panel] =
            Layout::vertical([Constraint::Min(0), Constraint::Length(height)]).areas(dock);
        (rest, Rect::default(), panel)
    };
    let terminal_bar = Rect { height: panel.height.min(1), ..panel };
    let terminal_area = Rect {
        y: panel.y + terminal_bar.height,
        height: panel.height - terminal_bar.height,
        ..panel
    };
    let (terminal_tabs, terminal_new) = terminal::layout(app, terminal_bar);
    let (pane_areas, borders) = panes(app, rest);
    let mut separators: Vec<Rect> =
        borders.iter().filter(|b| b.axis == Axis::Row).map(|b| b.rect).collect();
    separators.push(edge);
    separators.push(terminal_edge);
    let (popup, list) = match app.palette() {
        Some(p) => palette::areas(frame.area(), p),
        None => Default::default(),
    };
    app.set_screen(Screen {
        explorer: tree,
        panes: pane_areas.clone(),
        palette: popup,
        palette_list: list,
        completion: Rect::default(),
        menu: Rect::default(),
        settings: Default::default(),
        market: Default::default(),
        git: Default::default(),
        info: Rect::default(),
        terminal_bar,
        terminal_tabs: terminal_tabs.clone(),
        terminal_new,
        terminal: terminal_area,
        terminal_edge,
        body: main,
        dock,
        editors: rest,
        borders,
        explorer_edge: edge,
    });

    // Everything not drawn below keeps the theme's background.
    let theme = app.theme();
    let whole = frame.area();
    frame.buffer_mut().set_style(whole, theme.text);
    if let Some(explorer) = app.explorer().filter(|_| chrome) {
        explorer::draw(frame.buffer_mut(), app, explorer, tree);
    }
    for line in separators.into_iter().filter(|_| chrome) {
        for y in line.top()..line.bottom() {
            for x in line.left()..line.right() {
                frame.buffer_mut()[(x, y)].set_symbol("│").set_style(theme.separator);
            }
        }
    }
    let mut cursor = None;
    for area in &pane_areas {
        let focused = area.pane == app.workspace().active_pane();
        if chrome {
            tabs::draw(frame.buffer_mut(), app, area, focused);
        }
        let shown = app.workspace().pane_by_id(area.pane).map(|p| p.views[p.active].doc);
        let position = match shown.filter(|&d| app.workspace().document(d).is_image()) {
            Some(doc) => {
                if chrome {
                    image::draw(frame.buffer_mut(), app, area, doc);
                }
                None
            }
            None => editor::draw(frame.buffer_mut(), app, area, focused),
        };
        if focused && !app.explorer_focused() && !app.terminal_focused() {
            cursor = position;
        }
    }
    if panel.height > 0 {
        let bar = (terminal_bar, &terminal_tabs[..], terminal_new);
        let position = terminal::draw(frame.buffer_mut(), app, bar, terminal_area);
        if app.terminal_focused() {
            cursor = position;
        }
    }
    // The completion popup hangs from the cursor.
    let popup_area = match (app.completion(), cursor) {
        (Some(c), Some(at)) => completion::area(app, c, at, main),
        _ => Rect::default(),
    };
    app.set_completion_area(popup_area);
    if let Some(c) = app.completion().filter(|_| chrome) {
        completion::draw(frame.buffer_mut(), app, c, popup_area);
    }
    let anchored = app.info().zip(app.info_anchor());
    let info_area = anchored.map_or_else(Rect::default, |(i, at)| info::area(i, at, main));
    app.set_info_area(info_area);
    if let Some(i) = app.info().filter(|_| chrome) {
        info::draw(frame.buffer_mut(), app, i, info_area);
    }
    if chrome {
        bars::status(frame, app, status);
    }
    if let Some(p) = app.prompt().filter(|_| chrome) {
        cursor = bars::prompt(frame, app, p, prompt);
    }
    if let Some(p) = app.palette().filter(|_| chrome) {
        cursor = palette::draw(frame.buffer_mut(), app, p, popup, list);
    }
    let window = app.settings().map_or_else(Default::default, |_| settings::areas(frame.area()));
    app.set_settings_areas(window);
    if let Some(w) = app.settings().filter(|_| chrome) {
        let whole = frame.area();
        cursor = settings::draw(frame.buffer_mut(), app, w, whole);
    }
    let themes = app.market().map_or_else(Default::default, |_| market::areas(frame.area()));
    app.set_market_areas(themes);
    if let Some(w) = app.market().filter(|_| chrome) {
        let whole = frame.area();
        cursor = market::draw(frame.buffer_mut(), app, w, whole);
    }
    let (git, scroll) =
        app.git_panel().map_or_else(Default::default, |p| git_panel::areas(frame.area(), p));
    app.set_git_areas(git, scroll);
    if let Some(p) = app.git_panel().filter(|_| chrome) {
        let whole = frame.area();
        cursor = git_panel::draw(frame.buffer_mut(), app, p, whole);
    }
    let menu_area = app.menu().map_or_else(Rect::default, |m| menu::area(m, frame.area()));
    app.set_menu_area(menu_area);
    if let Some(m) = app.menu().filter(|_| chrome) {
        menu::draw(frame.buffer_mut(), app, m, menu_area);
        cursor = None;
    }
    cursor
}

/// File names and messages may contain control characters.
fn clean(text: &str) -> String {
    text.chars().map(|c| if c.is_control() { '·' } else { c }).collect()
}

/// One row of styled text, clipped to its area.
fn row(
    buf: &mut ratatui::buffer::Buffer,
    area: Rect,
    line: ratatui::text::Line,
    style: ratatui::style::Style,
) {
    use ratatui::widgets::{Paragraph, Widget};
    Paragraph::new(line).style(style).render(area.intersection(buf.area), buf);
}
