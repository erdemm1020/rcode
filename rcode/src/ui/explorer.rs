//! The folder tree.
use super::{clean, row};
use crate::app::App;
use crate::git::FileState;
use crate::icons;
use crate::workspace::explorer::Explorer;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};

pub fn draw(buf: &mut Buffer, app: &App, tree: &Explorer, area: Rect) {
    let theme = app.theme();
    for (offset, y) in (area.top()..area.bottom()).enumerate() {
        let line = Rect { y, height: 1, ..area };
        let index = tree.top + offset;
        let Some(entry) = tree.rows().get(index) else {
            row(buf, line, Line::default(), theme.panel);
            continue;
        };
        let selected = index == tree.selected_index();
        let style = match selected {
            true if app.explorer_focused() => theme.panel_focused,
            true => theme.panel_selected,
            false if index == 0 => theme.panel_root,
            false => theme.panel,
        };
        let (icon, color) =
            icons::entry(&entry.name, entry.is_dir, entry.expanded, app.config().ui.icons);
        // What git says: a letter and a colour for files, a colour for folders.
        let state = app.file_state(&entry.path);
        let dirty =
            entry.is_dir && app.git_status().is_some_and(|s| s.contains_changes(&entry.path));
        let (letter, tint) = match state {
            Some(FileState::Modified) => (" M", theme.git_modified),
            Some(FileState::Added) => (" A", theme.git_added),
            Some(FileState::Untracked) => (" U", theme.git_added),
            Some(FileState::Deleted) => (" D", theme.git_deleted),
            Some(FileState::Conflict) => (" !", theme.git_deleted),
            None if dirty && !selected => ("", theme.git_modified),
            None => ("", Style::new()),
        };
        let name = style.patch(Style { fg: tint.fg, ..Style::new() });
        let spans = vec![
            Span::raw(" ".repeat(1 + entry.depth * 2)),
            Span::styled(format!("{icon} "), style.fg(color)),
            Span::styled(clean(&entry.name), name),
            Span::styled(letter, name),
        ];
        row(buf, line, Line::from(spans), style);
    }
}
