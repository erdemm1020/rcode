//! What each row of a pane shows, whether long lines are folded or not, and
//! the way between cells of the screen and positions in the text.
use super::{App, PaneArea};
use crate::workspace::View;

/// A row of text on screen: columns `from..to` of a line.
pub struct TextRow {
    pub line: usize,
    pub from: usize,
    pub to: usize,
    /// Byte and char of the line where the row starts, for a folded line.
    pub start: Option<(usize, usize)>,
    /// The first and the last row of its line.
    pub first: bool,
    pub last: bool,
}

fn width(area: &PaneArea) -> usize {
    usize::from(area.text.width.saturating_sub(area.gutter))
}

impl App {
    /// Width of the rows of a pane when long lines are folded. The last cell
    /// stays free for a cursor at the end of a full row.
    pub(super) fn room(&self, area: &PaneArea) -> Option<usize> {
        self.view.wrap.then(|| width(area).saturating_sub(1).max(1))
    }

    fn view_in(&self, area: &PaneArea) -> Option<&View> {
        let pane = self.workspace.pane_by_id(area.pane)?;
        pane.views.get(pane.active)
    }

    /// The rows of text shown by a pane, from its top.
    pub fn text_rows(&self, area: &PaneArea) -> Vec<TextRow> {
        let Some(view) = self.view_in(area) else { return Vec::new() };
        let doc = self.workspace.document(view.doc);
        let (height, width) = (usize::from(area.text.height), width(area));
        let lines = doc.rope().len_lines();
        // Another view may have deleted the lines this one was showing.
        let top = view.top.min(lines - 1);
        let Some(room) = self.room(area) else {
            let whole = |line| TextRow {
                line,
                from: view.left,
                to: view.left + width,
                start: None,
                first: true,
                last: true,
            };
            return (top..lines.min(top + height)).map(whole).collect();
        };
        let mut shown = Vec::with_capacity(height);
        let (mut line, mut skip) = (top, view.skip);
        while shown.len() < height && line < lines {
            let (rows, _) = doc.wrapped_start(line, room, skip + height - shown.len());
            for index in skip.min(rows.len() - 1)..rows.len() {
                if shown.len() == height {
                    break;
                }
                let (row, next) = (rows[index], rows.get(index + 1));
                shown.push(TextRow {
                    line,
                    from: row.col,
                    to: next.map_or(row.col + width, |n| n.col),
                    start: Some((row.byte, row.ch)),
                    first: index == 0,
                    last: next.is_none(),
                });
            }
            (line, skip) = (line + 1, 0);
        }
        shown
    }

    /// The position under column `column` of the screen, on the row `offset`
    /// rows below the first one of a pane; it may be above or under the pane.
    pub(super) fn position_at(&self, area: &PaneArea, column: u16, offset: isize) -> usize {
        let Some(view) = self.view_in(area) else { return 0 };
        let doc = self.workspace.document(view.doc);
        let x = usize::from(column.saturating_sub(area.text.x + area.gutter));
        let end = doc.rope().len_chars();
        let inside = (0..isize::from(area.text.height as i16)).contains(&offset);
        let Some(room) = self.room(area) else {
            let top = view.top.min(doc.rope().len_lines() - 1);
            let line = top.saturating_add_signed(offset);
            if line >= doc.rope().len_lines() {
                return end;
            }
            return doc.pos_at_visual(line, x + view.left);
        };
        if inside {
            let rows = self.text_rows(area);
            let Some(row) = rows.get(offset as usize) else { return end };
            let col = row.from + x;
            return doc.pos_at_visual(row.line, if row.last { col } else { col.min(row.to - 1) });
        }
        let (line, row) = doc.step_rows((view.top, view.skip), offset, room);
        doc.pos_in_row(line, row, x, room)
    }

    /// The cell of the screen showing `pos` in a pane, if it is visible.
    pub(super) fn cell_of(&self, area: &PaneArea, pos: usize) -> Option<(u16, u16)> {
        let doc = self.workspace.document(self.view_in(area)?.doc);
        let pos = pos.min(doc.rope().len_chars());
        let (line, col) = (doc.line_of(pos), doc.visual_col(pos));
        let rows = self.text_rows(area);
        let (y, row) = rows
            .iter()
            .enumerate()
            .find(|(_, r)| r.line == line && (r.from..r.to).contains(&col))?;
        let x = area.text.x + area.gutter + (col - row.from) as u16;
        Some((x, area.text.y + y as u16))
    }

    pub(super) fn toggle_wrap(&mut self) {
        self.set_wrap(!self.view.wrap);
        self.notify(if self.view.wrap {
            "Retour à la ligne activé"
        } else {
            "Retour à la ligne désactivé"
        });
    }

    pub(super) fn set_wrap(&mut self, wrap: bool) {
        (self.view.wrap, self.view.follow) = (wrap, true);
        if !wrap {
            self.workspace.documents_mut().for_each(|(_, d)| d.wrap = None);
        }
    }

    /// Scrolls the folded rows of the focused pane so that the cursor is shown.
    pub(super) fn reveal_rows(&mut self, height: usize, room: usize) {
        let (doc, view) = self.workspace.active_parts();
        doc.wrap = Some(room);
        let (line, row, _) = doc.visual_row(doc.cursor(), room);
        let (cursor, first) = ((line, row), (view.top, view.skip));
        let back = |rows: usize| doc.step_rows(cursor, -(rows as isize), room);
        let start = if cursor < first {
            // A far jump is centred.
            if first.0 - cursor.0 > height { back(height / 2) } else { cursor }
        } else if cursor.0.saturating_sub(first.0) > 2 * height {
            back(height / 2)
        } else {
            first.max(back(height - 1))
        };
        (view.top, view.skip, view.left) = (start.0, start.1, 0);
    }
}
