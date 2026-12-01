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
/// Cells per key press.
const COLUMNS: i16 = 4;
const ROWS: i16 = 2;

/// What the mouse is dragging.
#[derive(Clone)]
pub(super) enum Handle {
    Explorer,
    Terminal,
    Border(Border),
}

impl App {
    /// Width asked for the explorer; the screen may allow less.
    pub fn explorer_width(&self) -> u16 {
        self.explorer_width
    }

    pub fn terminal_height(&self) -> u16 {
        self.terminal_height
    }

    fn set_explorer_width(&mut self, width: u16) {
        let most = self.screen().body.width.saturating_sub(MIN_EDITORS);
        self.explorer_width = width.min(most).max(MIN_EXPLORER);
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
                self.set_explorer_width(column.saturating_sub(left));
            }
            Handle::Terminal => {
                let bottom = self.screen().dock.bottom();
                self.set_terminal_height(bottom.saturating_sub(row));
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
                let shown = self.screen().explorer.width;
                self.set_explorer_width(shown.saturating_add_signed(delta));
            }
            (Focus::Terminal, Axis::Column) => {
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
