//! What surrounds the text and stays put: explorer, tabs, status and input bars.
use crate::colors;
use crate::paint::{Area, Painter};
use gpui::{ImgResourceLoader, Resource};
use ratatui::layout::Rect;
use rcode::app::{App, PaneArea};
use rcode::git::FileState;
use rcode::icons;
use rcode::ui::shared::{self, PromptText};
use std::sync::Arc;

/// Room the title bar takes when the window draws its own, on macOS.
pub fn title(p: &mut Painter, text: &str, width: f32) {
    let area = Area { x: 0.0, y: 0.0, w: width, h: p.grid.top };
    p.fill(area, p.ink.tab_bar);
    p.across(0.0, area.h - 1.0, width, p.ink.line);
    let font = p.fonts.ui.clone();
    let x = ((width - p.width(text, &font)) / 2.0).max(80.0);
    p.ui(text, p.ink.hint, Area { x, ..area });
}

pub fn explorer(p: &mut Painter, app: &App, cells: Rect) {
    let Some(tree) = app.explorer() else { return };
    let area = p.area(cells);
    p.fill(Area { w: area.w + p.grid.cell / 2.0, ..area }, p.ink.panel);
    p.clip(area, |p| {
        for offset in 0..cells.height {
            let index = tree.top + usize::from(offset);
            let Some(entry) = tree.rows().get(index) else { break };
            let row = area.row(offset, p.grid.line);
            let selected = index == tree.selected_index();
            if selected {
                let back = if app.explorer_focused() { p.ink.chosen } else { p.ink.kept };
                p.round(row.inset(5.0, 0.5), 5.0, back);
            }
            let root = index == 0;
            let mut x = row.x + 8.0 + entry.depth as f32 * 13.0;
            if entry.is_dir && !root {
                chevron(p, entry.expanded, Area { x, ..row });
            }
            x += if root { 2.0 } else { 18.0 };
            let (icon, color) = icons::entry(&entry.name, entry.is_dir, entry.expanded, true);
            if app.config().ui.icons {
                let color = colors::color(color).unwrap_or(p.ink.hint);
                x += p.icon(icon, color, Area { x, ..row });
            }
            let dirty =
                entry.is_dir && app.git_status().is_some_and(|s| s.contains_changes(&entry.path));
            let (letter, tint) = match app.file_state(&entry.path) {
                Some(FileState::Modified) => ("M", Some(p.ink.modified)),
                Some(FileState::Added) => ("A", Some(p.ink.added)),
                Some(FileState::Untracked) => ("U", Some(p.ink.added)),
                Some(FileState::Deleted) => ("D", Some(p.ink.deleted)),
                Some(FileState::Conflict) => ("!", Some(p.ink.deleted)),
                None => ("", dirty.then_some(p.ink.modified)),
            };
            let plain = if root { p.ink.strong } else { p.ink.panel_text };
            let color = tint.unwrap_or(plain);
            let name = Area { x, w: row.right() - x - 22.0, ..row };
            p.clip(name, |p| p.ui(&entry.name, color, name));
            if !letter.is_empty() {
                p.ui(letter, color, Area { x: row.right() - 18.0, ..row });
            }
        }
    });
}

/// Whether a folder is open.
fn chevron(p: &mut Painter, expanded: bool, area: Area) {
    if p.fonts.icons.is_some() {
        let sign = if expanded { "\u{eab4}" } else { "\u{eab6}" };
        p.icon(sign, p.ink.hint, area);
    } else {
        let sign = if expanded { "▾" } else { "▸" };
        p.ui(sign, p.ink.hint, area);
    }
}

/// The tab bar of a pane.
pub fn tabs(p: &mut Painter, app: &App, pane: &PaneArea, focused: bool) {
    let Some(shown) = app.workspace().pane_by_id(pane.pane) else { return };
    let bar = p.area(pane.tabs);
    p.fill(bar, p.ink.tab_bar);
    p.across(bar.x, bar.bottom() - 1.0, bar.w, p.ink.line);
    for hit in &pane.hits {
        let Some(view) = shown.views.get(hit.index) else { continue };
        let doc = app.workspace().document(view.doc);
        let active = hit.index == shown.active;
        let (left, right) = (p.grid.x(hit.start), p.grid.x(hit.end));
        let tab = Area { x: left, w: right - left, ..bar };
        if active {
            p.fill(tab, p.ink.back);
            if focused {
                p.fill(Area { h: 2.0, ..tab }, p.ink.accent);
            }
        }
        p.down(right - 1.0, bar.y, bar.h, p.ink.line);
        let color = if active { p.ink.strong } else { p.ink.tab_text };
        let name = shared::title(app, view);
        let cross = p.grid.x(hit.close);
        let inside = Area { x: left + 7.0, w: cross - left - 9.0, ..tab };
        p.clip(inside, |p| {
            let mut x = inside.x;
            if app.config().ui.icons {
                let (icon, color) = icons::entry(&name, false, false, true);
                let color = colors::color(color).unwrap_or(p.ink.hint);
                x += p.small_icon(icon, color, Area { x, ..inside });
            }
            // A temporary tab is written in italics.
            let mut font = p.fonts.ui.clone();
            if app.workspace().is_preview(view) {
                font = font.italic();
            }
            p.write(&name, &font, color, Area { x, ..inside });
        });
        let cell = Area { x: cross, w: p.grid.cell, ..tab };
        if doc.is_modified() {
            let dot = Area { x: cross, y: tab.y + tab.h / 2.0 - 3.5, w: 7.0, h: 7.0 };
            p.round(dot, 3.5, p.ink.modified);
        } else {
            p.ui("×", p.ink.hint, cell);
        }
    }
}

/// The tabs of the terminals and the button opening one more.
pub fn terminal_bar(p: &mut Painter, app: &App) {
    let screen = app.screen();
    if screen.terminal_bar.height == 0 {
        return;
    }
    let panel = app.terminals();
    let bar = p.area(screen.terminal_bar);
    p.fill(bar, p.ink.tab_bar);
    p.across(bar.x, bar.y, bar.w, p.ink.line);
    for hit in &screen.terminal_tabs {
        let Some(session) = panel.sessions.get(hit.index) else { continue };
        let (left, right) = (p.grid.x(hit.start), p.grid.x(hit.end));
        let tab = Area { x: left, w: right - left, ..bar };
        let active = hit.index == panel.active;
        if active {
            p.round(tab.inset(3.0, 2.0), 5.0, p.ink.kept);
        }
        let color = if active { p.ink.strong } else { p.ink.tab_text };
        let name = Area { x: left + 10.0, w: tab.w - 28.0, ..tab };
        p.clip(name, |p| p.ui(&format!("{} {}", session.name, session.id), color, name));
        p.ui("×", p.ink.hint, Area { x: p.grid.x(hit.close), w: p.grid.cell, ..tab });
    }
    let new = p.area(screen.terminal_new);
    p.ui("+", p.ink.tab_text, Area { x: new.x + p.grid.cell, ..new });
    let back = panel.current().map_or(0, |s| s.screen.vt().scrollback());
    if back > 0 {
        p.ui_end(&format!("↑ {back}  "), p.ink.hint, bar);
    }
}

/// The last row, down to the bottom of the window.
pub fn status(p: &mut Painter, app: &App, rows: u16, width: f32, height: f32) {
    let y = p.grid.y(rows.saturating_sub(1));
    let bar = Area { x: 0.0, y, w: width, h: height - y };
    p.fill(bar, p.ink.status);
    p.across(0.0, y, width, p.ink.line);
    let icons = app.config().ui.icons && p.fonts.icons.is_some();
    let (left, right) = shared::status_text(app, icons);
    let end = p.ui_end(&right, p.ink.status_text, bar.inset(10.0, 0.0));
    let room = Area { x: 10.0, w: (end - 20.0).max(0.0), ..bar };
    p.clip(room, |p| p.ui(left.trim_start(), p.ink.status_text, room));
}

/// The input bar, above the status.
pub fn prompt(p: &mut Painter, app: &App, rows: u16, width: f32) {
    let Some(prompt) = app.prompt() else { return };
    let count = prompt.fields.len().max(1) as u16;
    let top = rows.saturating_sub(1 + count);
    let bar = p.area(Rect { x: 0, y: top, width: 0, height: count });
    let bar = Area { w: width, ..bar };
    p.fill(bar, p.ink.popup);
    p.across(0.0, bar.y, width, p.ink.border);
    let line = bar.inset(12.0, 0.0);
    match shared::prompt_text(app, prompt) {
        PromptText::Question(question) => {
            p.ui(&question, p.ink.strong, Area { h: p.grid.line, ..line });
        }
        PromptText::Fields(labels, hint) => {
            let font = p.fonts.ui.clone();
            // Fields are aligned after the widest label.
            let after = labels.iter().map(|l| p.width(l, &font)).fold(0.0, f32::max);
            for (index, (field, label)) in prompt.fields.iter().zip(&labels).enumerate() {
                let row = line.row(index as u16, p.grid.line);
                p.ui(label, p.ink.hint, row);
                let caret = (index == prompt.active).then(|| field.byte_at(field.cursor));
                let input = Area { x: row.x + after + 4.0, ..row };
                p.field(&field.text, caret, input);
                if index == 0 {
                    let case = prompt.is_search() && prompt.case_sensitive;
                    let case = if case { "[Aa]   " } else { "" };
                    p.ui_end(&format!("{case}{hint}"), p.ink.hint, row);
                }
            }
        }
    }
}

/// A pane showing an image: scaled down to fit, never enlarged.
pub fn picture(p: &mut Painter, app: &App, pane: &PaneArea) {
    let Some(shown) = app.workspace().pane_by_id(pane.pane) else { return };
    let doc = app.workspace().document(shown.views[shown.active].doc);
    let Some(path) = doc.path().filter(|_| doc.is_image()) else { return };
    let area = p.area(pane.text).inset(12.0, 12.0);
    let source = Resource::Path(Arc::from(path));
    let note = Area { y: area.y + area.h / 2.0, h: p.grid.line, ..area };
    let image = match p.window.use_asset::<ImgResourceLoader>(&source, p.cx) {
        Some(Ok(image)) => image,
        Some(Err(_)) => {
            p.ui("Image illisible", p.ink.hint, note);
            return;
        }
        None => {
            p.ui("Chargement de l'image…", p.ink.hint, note);
            return;
        }
    };
    let pixels = image.size(0);
    let (width, height) = (i32::from(pixels.width) as f32, i32::from(pixels.height) as f32);
    let scale = (area.w / width).min(area.h / height).min(1.0 / p.window.scale_factor());
    let (w, h) = (width * scale, height * scale);
    let place = Area { x: area.x + (area.w - w) / 2.0, y: area.y + (area.h - h) / 2.0, w, h };
    // A picture that cannot be uploaded leaves its place empty.
    let bounds = place.bounds();
    let _ = p.window.paint_image(bounds, bounds, Default::default(), image, 0, false);
}
