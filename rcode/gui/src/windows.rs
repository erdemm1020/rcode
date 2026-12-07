//! The three large windows: settings, Git and themes. Their rows are placed on
//! the cells the editor gave them, so that clicks fall where they should.
use crate::colors::{self, Ink};
use crate::paint::{Area, Painter};
use ratatui::layout::Rect;
use rcode::app::{App, Control, ThemeState, first_category};
use rcode::settings::CATEGORIES;
use rcode::ui::shared;

/// Darkens the editor behind, then draws the box with its title and cross.
fn frame(p: &mut Painter, cells: Rect, close: Rect, title: &str, whole: Area) -> Area {
    p.fill(whole, gpui::black().opacity(0.28));
    let area = p.area(cells);
    p.float(area, 12.0, p.ink.popup);
    let head = Area { x: area.x + 18.0, h: p.grid.line * 1.4, ..area };
    let font = p.fonts.ui.clone().bold();
    p.write(title, &font, p.ink.strong, head);
    let close = p.area(close);
    p.ui("×", p.ink.hint, Area { x: close.x + p.grid.cell, ..close });
    area
}

fn chosen(p: &mut Painter, row: Area, selected: bool) {
    if selected {
        p.round(row.inset(3.0, 0.5), 5.0, p.ink.chosen);
    }
}

/// An on/off control.
fn toggle(p: &mut Painter, on: bool, row: Area) {
    let track = Area { x: row.right() - 40.0, y: row.y + row.h / 2.0 - 7.0, w: 26.0, h: 14.0 };
    let off = colors::mix(p.ink.popup, p.ink.popup_text, 0.25);
    p.round(track, 7.0, if on { p.ink.accent } else { off });
    let x = track.x + if on { 14.0 } else { 2.0 };
    p.round(Area { x, y: track.y + 2.0, w: 10.0, h: 10.0 }, 5.0, gpui::white());
}

pub fn settings(p: &mut Painter, app: &App, whole: Area) {
    let Some(window) = app.settings() else { return };
    let areas = &app.screen().settings;
    if areas.frame.height < 8 {
        return;
    }
    let area = frame(p, areas.frame, areas.close, "Réglages", whole);
    let categories = p.area(areas.categories);
    let first = first_category(window.category, areas.categories.height);
    for offset in 0..areas.categories.height {
        let index = first + usize::from(offset);
        let Some(name) = CATEGORIES.get(index) else { break };
        let row = categories.row(offset, p.grid.line);
        let here = index == window.category && !window.searching;
        chosen(p, row, here);
        let color = if here { p.ink.strong } else { p.ink.popup_text };
        p.ui(name, color, row.inset(12.0, 0.0));
    }
    let list = p.area(areas.list);
    p.down(list.x - p.grid.cell, list.y, list.h, p.ink.border);
    let title = Area { y: list.y - p.grid.line, h: p.grid.line, ..list }.inset(12.0, 0.0);
    match window.searching {
        true => {
            let label = p.ui("Recherche : ", p.ink.hint, title);
            let at = window.query.byte_at(window.query.cursor);
            p.field(&window.query.text, Some(at), Area { x: title.x + label, ..title });
        }
        false => {
            p.ui(CATEGORIES[window.category], p.ink.accent, title);
        }
    }

    let rows = app.settings_rows();
    for offset in 0..areas.list.height {
        let index = window.top + usize::from(offset);
        let Some(entry) = rows.get(index) else { break };
        let row = list.row(offset, p.grid.line);
        let selected = index == window.row;
        chosen(p, row, selected);
        if entry.changed {
            let dot = Area { x: row.x + 9.0, y: row.y + row.h / 2.0 - 2.5, w: 5.0, h: 5.0 };
            p.round(dot, 2.5, p.ink.modified);
        }
        p.ui(&entry.label, p.ink.popup_text, row.inset(22.0, 0.0));
        let value = row.inset(14.0, 0.0);
        if selected && window.capture.is_some() {
            p.ui_end("appuyez sur une touche…", p.ink.strong, value);
            continue;
        }
        match entry.control {
            Control::Switch(on) => toggle(p, on, row),
            Control::Stepper => {
                p.ui_end(&entry.display(), p.ink.accent, value);
            }
            Control::Key => {
                p.ui_end(&entry.display(), p.ink.hint, value);
            }
        }
    }
    if rows.is_empty() {
        p.ui("Aucun réglage", p.ink.hint, list.row(0, p.grid.line).inset(22.0, 0.0));
    }

    let keys = Area { y: area.bottom() - 2.0 * p.grid.line, h: p.grid.line, ..area };
    let top = list.bottom() + p.grid.line / 2.0;
    if keys.y - top >= 2.0 * p.grid.line {
        p.across(area.x + 1.0, top, area.w - 2.0, p.ink.border);
        // A message about the last change takes the place of the explanation.
        let text = match app.status() {
            "" => rows.get(window.row).map_or("", |r| r.help.as_str()),
            status => status,
        };
        let columns = (f32::from(areas.frame.width) - 6.0).max(10.0) as usize;
        for (index, part) in crate::popups::wrap(text, columns).into_iter().take(2).enumerate() {
            let line = Area { y: top + 4.0, h: p.grid.line, ..area };
            let line = line.row(index as u16, p.grid.line).inset(18.0, 0.0);
            p.ui(part, p.ink.popup_text, line);
        }
    }
    let text = match window.searching {
        true => "Tapez pour filtrer  ↑↓ choisir  ←→ changer  Échap quitter la recherche",
        false => "↑↓ choisir   ←→ changer   Tab catégorie   / chercher   r défaut   o fichier",
    };
    p.clip(keys.inset(18.0, 0.0), |p| p.ui(text, p.ink.hint, keys.inset(18.0, 0.0)));
}

pub fn git(p: &mut Painter, app: &App, grid: Rect, whole: Area) {
    let Some(panel) = app.git_panel() else { return };
    let areas = &app.screen().git;
    if areas.frame.height < 8 {
        return;
    }
    let title = format!("Git : {}", app.branch().unwrap_or(""));
    let area = frame(p, areas.frame, areas.close, &title, whole);
    let (_, scroll) = shared::git_areas(grid, panel);
    let lines = shared::git_lines(panel);
    let list = p.area(areas.list);
    for offset in 0..areas.list.height {
        let Some((entry, text)) = lines.get(scroll + usize::from(offset)) else { break };
        let row = list.row(offset, p.grid.line);
        let Some(index) = entry else {
            let font = p.fonts.ui.clone().bold();
            p.write(text.trim(), &font, p.ink.strong, row.inset(10.0, 0.0));
            continue;
        };
        chosen(p, row, *index == panel.selected);
        let color = match panel.rows.get(*index).map(|r| (r.staged, r.code)) {
            // Pale colours would vanish on the selection.
            _ if *index == panel.selected => p.ink.strong,
            Some((true, _)) => p.ink.added,
            Some((_, 'D' | 'U')) => p.ink.deleted,
            Some((_, '?')) => p.ink.hint,
            _ => p.ink.modified,
        };
        p.clip(row, |p| p.code(text, color, row.inset(8.0, 0.0)));
    }
    if lines.is_empty() {
        let text = if panel.busy { "Git travaille…" } else { "Rien à commiter" };
        p.ui(text, p.ink.hint, list.row(0, p.grid.line).inset(18.0, 0.0));
    }
    let note = Area { y: area.bottom() - 3.0 * p.grid.line, h: p.grid.line, ..area };
    let note = note.inset(18.0, 0.0);
    let keys = Area { y: note.y + note.h, ..note };
    p.across(area.x + 1.0, note.y - 2.0, area.w - 2.0, p.ink.border);
    match &panel.message {
        Some(message) => {
            let label = p.ui("Message › ", p.ink.accent, note);
            let at = message.byte_at(message.cursor);
            p.field(&message.text, Some(at), Area { x: note.x + label, ..note });
            let status = app.status();
            let text =
                if status.is_empty() { "Entrée faire le commit  Échap annuler" } else { status };
            p.ui(text, p.ink.hint, keys);
        }
        None => {
            p.ui(app.status(), p.ink.strong, note);
            let text = "Espace indexer   a tout   u tout retirer   Entrée diff   c commit";
            p.clip(keys, |p| p.ui(text, p.ink.hint, keys));
        }
    }
}

/// A small editor in the colours of the theme under the cursor.
fn sample(p: &mut Painter, theme: &rcode::theme::Theme, area: Area) {
    let ink = Ink::of(theme);
    p.round(area, 8.0, ink.back);
    let bar = Area { h: p.grid.line * 1.3, ..area };
    p.round(bar, 8.0, ink.tab_bar);
    p.ui("main.rs", ink.strong, bar.inset(14.0, 0.0));
    let top = bar.bottom() + 8.0;
    for (index, pieces) in shared::SAMPLE.iter().enumerate() {
        let mut row = Area { y: top, h: p.grid.line, ..area }.row(index as u16, p.grid.line);
        if row.bottom() > area.bottom() - p.grid.line {
            break;
        }
        if index == shared::CURRENT {
            let current = theme.current_line.bg.and_then(colors::color);
            p.fill(row, current.unwrap_or(ink.back));
        }
        p.code(&format!("{:>2}", index + 1), ink.hint, row.inset(10.0, 0.0));
        row.x += 14.0 + 3.0 * p.grid.cell;
        for (capture, text) in pieces.iter() {
            let color = theme.syntax(capture).fg.and_then(colors::color).unwrap_or(ink.text);
            row.x += p.code(text, color, row);
        }
    }
    let status = Area { y: area.bottom() - p.grid.line, h: p.grid.line, ..area };
    p.round(status, 8.0, ink.status);
    p.ui("main   Lg 5, Col 9   Rust", ink.status_text, status.inset(14.0, 0.0));
}

pub fn market(p: &mut Painter, app: &App, whole: Area) {
    let Some(window) = app.market() else { return };
    let areas = &app.screen().market;
    if areas.frame.height < 8 {
        return;
    }
    let area = frame(p, areas.frame, areas.close, "Marché des thèmes", whole);
    let rows = app.market_rows();
    let list = p.area(areas.list);
    if window.searching {
        let title = Area { y: list.y - p.grid.line, h: p.grid.line, ..list }.inset(12.0, 0.0);
        let label = p.ui("Recherche : ", p.ink.hint, title);
        let at = window.query.byte_at(window.query.cursor);
        p.field(&window.query.text, Some(at), Area { x: title.x + label, ..title });
    }
    for offset in 0..areas.list.height {
        let index = window.top + usize::from(offset);
        let Some(entry) = rows.get(index) else { break };
        let row = list.row(offset, p.grid.line);
        chosen(p, row, index == window.row);
        let (word, color) = match entry.state {
            ThemeState::Used => ("utilisé", p.ink.added),
            ThemeState::Installed => ("installé", p.ink.accent),
            ThemeState::Included => ("fourni", p.ink.hint),
            ThemeState::Available => ("", p.ink.hint),
        };
        p.ui(&entry.title, p.ink.popup_text, row.inset(12.0, 0.0));
        p.ui_end(word, color, row.inset(12.0, 0.0));
    }
    if rows.is_empty() {
        p.ui("Aucun thème", p.ink.hint, list.row(0, p.grid.line).inset(12.0, 0.0));
    }
    let left = list.right() + 2.0 * p.grid.cell;
    let preview = Area { x: left, w: area.right() - left - 14.0, ..list };
    if preview.w > 20.0 * p.grid.cell {
        match app.market_preview() {
            Some(theme) => sample(p, &theme, preview),
            None if !rows.is_empty() => {
                p.ui("Aperçu après installation", p.ink.hint, preview.row(0, p.grid.line));
            }
            None => {}
        }
    }
    let detail = Area { y: area.bottom() - 3.0 * p.grid.line, h: p.grid.line, ..area };
    let detail = detail.inset(18.0, 0.0);
    // A message about the last operation takes the place of the description.
    let text = match app.status() {
        "" => rows.get(window.row).map_or("", |r| r.origin.as_str()),
        status => status,
    };
    p.clip(detail, |p| p.ui(text, p.ink.strong, detail));
    let keys = Area { y: detail.y + detail.h, ..detail };
    let text = "Entrée installer et utiliser   i installer   Suppr retirer   u actualiser";
    p.clip(keys, |p| p.ui(text, p.ink.hint, keys));
}
