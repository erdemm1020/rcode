//! The mouse on tabs, and the right button.
use super::{App, PaneArea};
use crate::action::Action;
use ratatui::crossterm::event::{KeyModifiers, MouseEvent};

impl App {
    /// Where the held tab goes. Passing the middle of another tab swaps them,
    /// which stays put when their widths differ.
    pub(super) fn drag_tab(&self, column: u16, row: u16) -> Option<Action> {
        let area = self.screen().panes.iter().find(|p| p.tabs.contains((column, row).into()))?;
        let own = area.pane == self.workspace.active_pane();
        let here = self.workspace.pane().active;
        let index = match area.hits.iter().find(|h| (h.start..h.end).contains(&column)) {
            Some(hit) if own => {
                let middle = hit.start + (hit.end - hit.start) / 2;
                let passed = match hit.index.cmp(&here) {
                    std::cmp::Ordering::Greater => column >= middle,
                    std::cmp::Ordering::Less => column < middle,
                    std::cmp::Ordering::Equal => false,
                };
                passed.then_some(hit.index)?
            }
            Some(hit) => hit.index,
            // The empty end of a bar.
            None => {
                let count = self.workspace.pane_by_id(area.pane)?.views.len();
                let after = area.hits.last().is_some_and(|h| column >= h.end);
                (after && !(own && here + 1 == count)).then_some(count)?
            }
        };
        Some(Action::MoveTab { pane: area.pane, index })
    }

    /// Opens the menu of what is under the pointer.
    pub(super) fn right_click(
        &mut self,
        event: MouseEvent,
        pane: Option<PaneArea>,
        on_tree: bool,
    ) -> Option<Action> {
        let at = (event.column, event.row);
        if on_tree {
            let row = usize::from(event.row - self.screen().explorer.y);
            let tree = self.tree.as_mut()?;
            // Below the last entry, the menu is about the folder itself.
            let index = Some(tree.top + row).filter(|&i| i < tree.rows().len()).unwrap_or(0);
            tree.select(index);
            self.tree_menu(at);
            return None;
        }
        let area = pane?;
        if area.tabs.contains(at.into()) {
            let hit = area.hits.iter().find(|h| (h.start..h.end).contains(&event.column))?;
            let index = hit.index;
            self.dispatch(Action::FocusPane(area.pane));
            self.dispatch(Action::ActivateTab(index));
            self.tab_menu(at);
            return None;
        }
        // Some macOS terminals report Ctrl+click as the right button.
        if event.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) {
            return self.press(&area, event);
        }
        self.dispatch(Action::FocusPane(area.pane));
        let row = usize::from(event.row.saturating_sub(area.text.y));
        let pos = self.position_at(&area, event.column, row as isize);
        if !self.selection().is_some_and(|s| s.contains(&pos)) {
            self.dispatch(Action::PlaceCursor { pos, extend: false });
        }
        self.editor_menu(at);
        None
    }
}
