//! What floats over the editor for a moment: palette, completion, menu and the
//! note about what is under the pointer.
use crate::colors;
use crate::paint::{Area, Painter};
use rcode::app::{App, InfoKind, Palette, PaletteMode, Target};
use rcode::icons;
use rcode::text::search::Matcher;
use rcode::ui::shared;

/// A line as it will be: each match struck out, followed by what replaces it.
fn replaced(p: &mut Painter, line: &str, palette: &Palette, case_sensitive: bool, mut area: Area) {
    let Some(with) = &palette.replace else { return };
    let chars: Vec<char> = line.chars().collect();
    let text = |from: usize, to: usize| chars[from..to].iter().collect::<String>();
    let length = palette.query.text.chars().count();
    let matcher = Matcher::new(&palette.query.text, case_sensitive);
    let font = p.fonts.ui.clone();
    let mut done = 0;
    for at in matcher.matches(chars.iter().copied()) {
        area.x += p.write(&text(done, at), &font, p.ink.hint, area);
        let removed = p.write(&text(at, at + length), &font, p.ink.deleted, area);
        p.across(area.x, area.y + area.h / 2.0, removed, p.ink.deleted);
        area.x += removed;
        area.x += p.write(&with.text, &font, p.ink.added, area);
        done = at + length;
    }
    p.write(&text(done, chars.len()), &font, p.ink.hint, area);
}

pub fn palette(p: &mut Painter, app: &App) {
    let Some(palette) = app.palette() else { return };
    let screen = app.screen();
    let frame = p.area(screen.palette);
    let shown = Area { h: frame.h - p.grid.line / 2.0, ..frame };
    p.float(shown, 10.0, p.ink.popup);
    let query = Area { x: frame.x + 14.0, w: frame.w - 28.0, ..frame }.row(1, p.grid.line);
    // The first row of the box is margin: the query sits in it too.
    let query = Area { y: frame.y + p.grid.line / 2.0, h: p.grid.line * 1.5, ..query };
    p.ui("›", p.ink.accent, query);
    let input = Area { x: query.x + 16.0, w: query.w - 16.0, ..query };
    let caret = (!palette.in_replace).then(|| palette.query.byte_at(palette.query.cursor));
    p.field(&palette.query.text, caret, input);
    p.ui_end(&shared::note(palette), p.ink.hint, query);
    if let Some(field) = &palette.replace {
        let row = Area { y: frame.y + 2.0 * p.grid.line, h: p.grid.line, ..query };
        let label = p.ui("Remplacer par ›  ", p.ink.hint, row);
        let caret = palette.in_replace.then(|| field.byte_at(field.cursor));
        p.field(&field.text, caret, Area { x: row.x + label, w: row.w - label, ..row });
        p.ui_end("Alt+Entrée tout remplacer  Suppr écarter", p.ink.hint, row);
    }

    let list = p.area(screen.palette_list);
    if list.h > 0.0 {
        p.across(frame.x + 1.0, list.y - 1.0, frame.w - 2.0, p.ink.border);
    }
    p.clip(list, |p| {
        for offset in 0..screen.palette_list.height {
            let index = palette.top + usize::from(offset);
            let item = palette.matches.get(index).and_then(|&i| palette.items.get(i));
            let Some(item) = item else { break };
            let row = list.row(offset, p.grid.line);
            if index == palette.selected {
                p.round(row.inset(5.0, 0.5), 5.0, p.ink.chosen);
            }
            let mut inside = row.inset(13.0, 0.0);
            if let Target::File(path) = &item.target
                && app.config().ui.icons
            {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let (icon, color) = icons::entry(&name, false, false, true);
                let color = colors::color(color).unwrap_or(p.ink.hint);
                inside.x += p.small_icon(icon, color, inside);
            }
            let width = p.ui(&item.label, p.ink.popup_text, inside);
            // Shortcuts are aligned on the right; previews follow their place.
            if matches!(item.target, Target::Command(_)) {
                let faint = match index == palette.selected {
                    true => p.ink.popup_text,
                    false => p.ink.hint,
                };
                p.ui_end(&item.detail, faint, row.inset(14.0, 0.0));
                continue;
            }
            let after = Area { x: inside.x + width + 14.0, ..inside };
            match palette.mode {
                PaletteMode::Text { case_sensitive } if palette.replace.is_some() => {
                    replaced(p, &item.detail, palette, case_sensitive, after)
                }
                _ => {
                    p.ui(&item.detail, p.ink.hint, after);
                }
            }
        }
    });
}

pub fn completion(p: &mut Painter, app: &App) {
    let Some(popup) = app.completion() else { return };
    let cells = app.screen().completion;
    if cells.height == 0 {
        return;
    }
    let area = p.area(cells);
    p.float(area, 7.0, p.ink.popup);
    p.clip(area, |p| {
        for offset in 0..cells.height {
            let index = popup.top + usize::from(offset);
            let Some(item) = popup.shown.get(index).map(|&i| &popup.items[i]) else { break };
            let row = area.row(offset, p.grid.line);
            if index == popup.selected {
                p.round(row.inset(3.0, 0.5), 4.0, p.ink.chosen);
            }
            let nerd = app.config().ui.icons && p.fonts.icons.is_some();
            let (icon, color) = icons::symbol(item.kind, nerd);
            let color = colors::color(color).unwrap_or(p.ink.hint);
            let first = Area { x: row.x + p.grid.cell, ..row };
            p.code(icon, color, first);
            // The labels line up with the word being typed.
            let label = Area { x: row.x + 3.0 * p.grid.cell, ..row };
            let width = p.code(&item.label, p.ink.popup_text, label);
            let faint = if index == popup.selected { p.ink.popup_text } else { p.ink.hint };
            p.ui(&item.detail, faint, Area { x: label.x + width + 14.0, ..label });
        }
    });
}

pub fn menu(p: &mut Painter, app: &App) {
    let Some(menu) = app.menu() else { return };
    let cells = app.screen().menu;
    let area = p.area(cells);
    // The first and last rows are the border of the terminal version: half is enough.
    p.float(area.inset(0.0, p.grid.line / 2.0), 8.0, p.ink.popup);
    for offset in 0..cells.height.saturating_sub(2) {
        let index = menu.top + usize::from(offset);
        let Some(entry) = menu.rows.get(index) else { break };
        let row = area.row(offset + 1, p.grid.line);
        let Some(entry) = entry else {
            p.across(row.x + 10.0, row.y + row.h / 2.0, row.w - 20.0, p.ink.border);
            continue;
        };
        let selected = index == menu.selected && entry.enabled;
        if selected {
            p.round(row.inset(5.0, 0.0), 5.0, p.ink.chosen);
        }
        let color = if entry.enabled { p.ink.popup_text } else { p.ink.hint };
        let inside = row.inset(14.0, 0.0);
        p.ui(&entry.label, color, inside);
        p.ui_end(&entry.shortcut, if selected { color } else { p.ink.hint }, inside);
    }
}

/// Cuts a line into rows of at most `columns` characters, at spaces if possible.
pub fn wrap(line: &str, columns: usize) -> Vec<&str> {
    let columns = columns.max(1);
    let mut rows = Vec::new();
    let mut rest = line;
    while let Some((end, _)) = rest.char_indices().nth(columns) {
        let cut = rest[..end].rfind(' ').filter(|&i| i > 0).map_or(end, |i| i + 1);
        rows.push(&rest[..cut]);
        rest = &rest[cut..];
    }
    rows.push(rest);
    rows
}

pub fn info(p: &mut Painter, app: &App) {
    let Some(info) = app.info() else { return };
    let cells = app.screen().info;
    if cells.height < 3 || cells.width < 8 {
        return;
    }
    let area = p.area(cells);
    p.float(area, 8.0, p.ink.popup);
    let inside = area.inset(2.0 * p.grid.cell, p.grid.line / 2.0);
    let columns = usize::from(cells.width - 4);
    let function = app.theme().syntax("function").fg.and_then(colors::color);
    p.clip(area.inset(1.0, 6.0), |p| {
        let mut index = 0;
        for line in &info.lines {
            let color = match line.kind {
                InfoKind::Text => p.ink.popup_text,
                InfoKind::Code => function.unwrap_or(p.ink.accent),
                InfoKind::Error => p.ink.error,
                InfoKind::Warning => p.ink.warning,
            };
            for part in wrap(&line.text, columns) {
                p.code(part, color, inside.row(index, p.grid.line));
                index += 1;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::wrap;

    #[test]
    fn long_lines_are_cut_between_words() {
        assert_eq!(wrap("un deux trois", 8), ["un deux ", "trois"]);
        assert_eq!(wrap("abcdefghij", 4), ["abcd", "efgh", "ij"]);
        assert_eq!(wrap("", 4), [""]);
        assert_eq!(wrap("été là", 3), ["été", " là"]);
    }
}
