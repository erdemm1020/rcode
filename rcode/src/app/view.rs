//! Screen geometry and scrolling.
use super::App;
use crate::workspace::{Axis, Border, PaneId};
use ratatui::layout::Rect;

/// Smallest pane worth creating.
const MIN_WIDTH: u16 = 16;
const MIN_HEIGHT: u16 = 4;

/// A tab on screen: columns `start..end`, closed by clicking column `close`.
#[derive(Clone)]
pub struct TabHit {
    pub index: usize,
    pub start: u16,
    pub end: u16,
    pub close: u16,
}

#[derive(Clone)]
pub struct PaneArea {
    pub pane: PaneId,
    pub tabs: Rect,
    /// Editor area, gutter included.
    pub text: Rect,
    pub gutter: u16,
    pub hits: Vec<TabHit>,
}

/// Where everything was last drawn.
#[derive(Default)]
pub struct Screen {
    /// Empty when the explorer is hidden.
    pub explorer: Rect,
    pub panes: Vec<PaneArea>,
    /// The palette box and the list inside it; empty when closed.
    pub palette: Rect,
    pub palette_list: Rect,
    /// The completion popup; empty when closed.
    pub completion: Rect,
    /// The context menu; empty when closed.
    pub menu: Rect,
    /// The settings window; empty when closed.
    pub settings: super::SettingsAreas,
    /// The popup saying what is under the pointer; empty when closed.
    pub info: Rect,
    /// The Git window; empty when closed.
    pub git: super::GitAreas,
    /// The theme market; empty when closed.
    pub market: super::MarketAreas,
    /// The terminal panel: tab bar, its tabs and button, and the screen.
    /// All empty when hidden.
    pub terminal_bar: Rect,
    pub terminal_tabs: Vec<TabHit>,
    pub terminal_new: Rect,
    pub terminal: Rect,
    /// The line left of a panel on the right; empty otherwise.
    pub terminal_edge: Rect,
    /// Everything above the status and input bars.
    pub body: Rect,
    /// The editors and the terminal, right of the explorer.
    pub dock: Rect,
    /// The editor panes, and the borders between them.
    pub editors: Rect,
    pub borders: Vec<Border>,
    /// The line right of the explorer.
    pub explorer_edge: Rect,
}

#[derive(Default)]
pub(super) struct State {
    pub screen: Screen,
    /// Scroll to the cursor after the current event.
    pub follow: bool,
    /// Same for the selection of the explorer and the palette.
    pub follow_list: bool,
    /// Long lines are folded to the width of their pane.
    pub wrap: bool,
    /// A window of our own rather than a terminal.
    pub window: bool,
}

/// New first visible index so that `target` is shown in a window of `size`.
fn scrolled(first: usize, target: usize, size: usize) -> usize {
    let end = first + size;
    if target >= first && target < end {
        first
    } else if target + size < first || target >= end + size {
        target.saturating_sub(size / 2) // far jump: centre it
    } else if target < first {
        target
    } else {
        target + 1 - size
    }
}

impl App {
    pub(super) fn pane_area(&self, pane: PaneId) -> Option<&PaneArea> {
        self.view.screen.panes.iter().find(|p| p.pane == pane)
    }

    /// Where everything was last drawn.
    pub fn screen(&self) -> &Screen {
        &self.view.screen
    }

    pub(super) fn tree_page(&self) -> usize {
        usize::from(self.view.screen.explorer.height.saturating_sub(1)).max(1)
    }

    /// Called by the UI before drawing.
    pub fn set_screen(&mut self, screen: Screen) {
        let active = self.workspace.active_pane();
        let shape =
            |s: &Screen| s.panes.iter().find(|p| p.pane == active).map(|p| (p.text, p.gutter));
        let resized = shape(&screen) != shape(&self.view.screen);
        let lists = screen.explorer != self.view.screen.explorer
            || screen.palette_list != self.view.screen.palette_list;
        self.arrange_pictures(&screen);
        self.view.screen = screen;
        let room = self.pane_area(active).and_then(|a| self.room(a));
        self.workspace.doc_mut().wrap = room;
        let area = self.view.screen.terminal;
        if area.width > 0 && area.height > 0 {
            self.terminals.resize(area.height, area.width);
        }
        if resized || self.view.follow {
            self.reveal();
        }
        if lists || self.view.follow_list {
            self.reveal_lists();
        }
    }

    /// Called by the UI once it has placed the completion popup.
    pub fn set_completion_area(&mut self, area: Rect) {
        self.view.screen.completion = area;
        let height = usize::from(area.height);
        if let Some(popup) = self.popup.as_mut()
            && height > 0
        {
            popup.top = scrolled(popup.top, popup.selected, height);
        }
    }

    /// Scrolls so that the cursor is visible.
    pub(super) fn reveal(&mut self) {
        let Some(area) = self.pane_area(self.workspace.active_pane()) else {
            return; // nothing drawn yet: keep the request
        };
        let width = usize::from(area.text.width.saturating_sub(area.gutter));
        let height = usize::from(area.text.height);
        if width == 0 || height == 0 {
            return;
        }
        let room = self.room(area);
        self.view.follow = false;
        let (doc, view) = self.workspace.active_parts();
        doc.page = height.saturating_sub(1).max(1);
        if let Some(room) = room {
            return self.reveal_rows(height, room);
        }
        let line = doc.line_of(doc.cursor());
        let col = doc.visual_col(doc.cursor());
        view.top = scrolled(view.top, line, height);
        // Horizontally, move as little as possible.
        view.left = view.left.clamp((col + 1).saturating_sub(width), col);
    }

    pub(super) fn reveal_lists(&mut self) {
        let screen = &self.view.screen;
        let (tree_height, list_height) =
            (usize::from(screen.explorer.height), usize::from(screen.palette_list.height));
        // A list that is not on screen yet keeps the request.
        let mut pending = false;
        if let Some(tree) = self.tree.as_mut().filter(|_| self.tree_visible) {
            match tree_height {
                0 => pending = true,
                h => tree.top = scrolled(tree.top, tree.selected_index(), h),
            }
        }
        if let Some(palette) = self.palette.as_mut() {
            match list_height {
                0 => pending = true,
                h => palette.top = scrolled(palette.top, palette.selected, h),
            }
        }
        self.view.follow_list = pending;
    }

    pub(super) fn has_room_to_split(&self, axis: Axis) -> bool {
        let Some(area) = self.pane_area(self.workspace.active_pane()) else { return true };
        match axis {
            Axis::Row => area.tabs.width > 2 * MIN_WIDTH,
            Axis::Column => area.tabs.height + area.text.height >= 2 * MIN_HEIGHT,
        }
    }
}
