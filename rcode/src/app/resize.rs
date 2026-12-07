//! Resizing the explorer, the terminal panel and the editor panes.
use super::{App, Focus};
use crate::action::Action;
use crate::workspace::{Axis, Border};

/// Smallest explorer, and the room the editors keep beside it.
const MIN_EXPLORER: u16 = 10;
const MIN_EDITORS: u16 = 20;
/// Smallest terminal panel, and the rows the editors keep above it.
const MIN_PANEL: u16 = 3;
const MIN_ABOVE: u16 = 3;
/// Smallest panel on the right, and the widest it opens.
const MIN_SIDE: u16 = 24;
const USUAL_SIDE: u16 = 80;
/// Cells per key press.
const COLUMNS: i16 = 4;
const ROWS: i16 = 2;

/// What the mouse is dragging.
#[derive(Clone)]
pub(super) enum Handle {
    Explorer,
    Terminal,
    /// The left edge of a panel on the right.
    Side,
    Border(Border),
}

impl App {
    /// Width asked for the explorer; the screen may allow less.
    pub fn explorer_width(&self) -> u16 {
        self.explorer_width
    }

    /// Columns of the screen the explorer asks for. A window's cells follow its
    /// code font, narrower than the names and icons listed: a fifth more.
    pub fn explorer_columns(&self) -> u16 {
        let width = self.explorer_width;
        if self.view.window { width.saturating_add(width / 5) } else { width }
    }

    /// The width to keep for `columns` of the screen.
    fn explorer_width_of(&self, columns: u16) -> u16 {
        if self.view.window { columns - columns / 6 } else { columns }
    }

    pub fn terminal_height(&self) -> u16 {
        self.terminal_height
    }

    /// Width of a panel on the right of `room` columns.
    pub fn side_width(&self, room: u16) -> u16 {
        let usual = (u32::from(room) * 2 / 5) as u16;
        let wanted = self.side_width.unwrap_or(usual.min(USUAL_SIDE));
        wanted.max(MIN_SIDE).min(room.saturating_sub(MIN_EDITORS))
    }

    fn set_side_width(&mut self, width: u16) {
        let room = self.screen().dock.width;
        self.side_width = Some(width);
        self.side_width = Some(self.side_width(room));
        self.view.follow = true;
    }

    /// Where the screen of the terminal panel was last drawn.
    pub fn terminal_area(&self) -> ratatui::layout::Rect {
        self.screen().terminal
    }

    fn set_explorer_width(&mut self, width: u16) {
        let most = self.screen().body.width.saturating_sub(MIN_EDITORS);
        self.explorer_width = width.min(self.explorer_width_of(most)).max(MIN_EXPLORER);
        self.view.follow = true;
    }

    fn set_terminal_height(&mut self, height: u16) {
        let most = self.screen().dock.height.saturating_sub(MIN_ABOVE);
        self.terminal_height = height.min(most).max(MIN_PANEL);
        self.view.follow = true;
    }

    /// The mouse moved while holding `handle`.
    pub(super) fn drag_handle(&mut self, handle: Handle, column: u16, row: u16) {
        match handle {
            Handle::Explorer => {
                let left = self.screen().body.x;
                let width = self.explorer_width_of(column.saturating_sub(left));
                self.set_explorer_width(width);
            }
            Handle::Terminal => {
                let bottom = self.screen().dock.bottom();
                self.set_terminal_height(bottom.saturating_sub(row));
            }
            Handle::Side => {
                let right = self.screen().dock.right();
                self.set_side_width(right.saturating_sub(column + 1));
            }
            Handle::Border(border) => {
                let position = if border.axis == Axis::Row { column } else { row };
                let area = self.screen().editors;
                self.workspace.resize_border(area, &border, position);
                self.view.follow = true;
            }
        }
    }

    /// Resizes whatever has the focus.
    pub(super) fn resize_focused(&mut self, action: Action) {
        let (axis, delta) = match action {
            Action::Wider => (Axis::Row, COLUMNS),
            Action::Narrower => (Axis::Row, -COLUMNS),
            Action::Taller => (Axis::Column, ROWS),
            Action::Shorter => (Axis::Column, -ROWS),
            _ => return,
        };
        match (self.focus, axis) {
            (Focus::Explorer, Axis::Row) => {
                let shown = self.explorer_width_of(self.screen().explorer.width);
                self.set_explorer_width(shown.saturating_add_signed(delta));
            }
            (Focus::Terminal, Axis::Row) if self.terminals.on_side() => {
                // The panel grows towards the left.
                let shown = self.screen().terminal.width;
                self.set_side_width(shown.saturating_add_signed(delta));
            }
            (Focus::Terminal, Axis::Column) if !self.terminals.on_side() => {
                let shown = self.screen().terminal.height + self.screen().terminal_bar.height;
                self.set_terminal_height(shown.saturating_add_signed(delta));
            }
            (Focus::Editor, _) => {
                let area = self.screen().editors;
                self.workspace.resize_pane(area, axis, delta);
                self.view.follow = true;
            }
            _ => {}
        }
    }
}
