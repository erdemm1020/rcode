//! Mouse events: find what is under the pointer.
use super::resize::Handle;
use super::{App, PaneArea, PromptKind};
use crate::action::Action;
use crate::text::Motion;
use crate::workspace::PaneId;
use ratatui::crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use std::time::{Duration, Instant};

const DOUBLE_CLICK: Duration = Duration::from_millis(400);
const WHEEL_LINES: isize = 3;
const WHEEL_COLS: isize = 6;

#[derive(Default)]
pub(super) struct State {
    /// The pane where the button went down.
    dragging: Option<PaneId>,
    /// The button went down in the terminal.
    pub(super) in_terminal: bool,
    resizing: Option<Handle>,
    /// The button went down on a tab, which a drag moves.
    tab: bool,
    /// Pane, position, time and count of the last click.
    click: Option<(PaneId, usize, Instant, u8)>,
    /// The tab or explorer row last clicked, and when.
    entry: Option<(Entry, Instant)>,
}

#[derive(Clone, Copy, PartialEq)]
enum Entry {
    Tab(PaneId, usize),
    Row(usize),
}

/// `(lines, columns)` of a wheel event. A window sends one event for each line
/// the pointer travelled, a terminal one for each notch.
fn wheel(event: &MouseEvent, window: bool) -> Option<(isize, isize)> {
    use MouseEventKind as K;
    let shift = event.modifiers.contains(KeyModifiers::SHIFT);
    Some(match event.kind {
        K::ScrollUp if shift => (0, -WHEEL_COLS),
        K::ScrollDown if shift => (0, WHEEL_COLS),
        K::ScrollUp => (-WHEEL_LINES, 0),
        K::ScrollDown => (WHEEL_LINES, 0),
        K::ScrollLeft => (0, -WHEEL_COLS),
        K::ScrollRight => (0, WHEEL_COLS),
        _ => return None,
    })
    .map(|(lines, cols)| match window {
        true => (lines.signum(), cols.signum()),
        false => (lines, cols),
    })
}

impl App {
    /// May move the focus before returning the action to run there.
    pub(super) fn mouse_action(&mut self, event: MouseEvent) -> Option<Action> {
        use MouseEventKind as K;
        let at = (event.column, event.row).into();
        match event.kind {
            K::Moved => self.point_at(event),
            _ => {
                self.link = None;
                self.close_info();
            }
        }
        if self.mouse.resizing.is_some() {
            return match event.kind {
                K::Drag(MouseButton::Left) => {
                    Some(Action::ResizeTo { column: event.column, row: event.row })
                }
                K::Up(_) => {
                    self.mouse.resizing = None;
                    None
                }
                _ => None,
            };
        }
        if self.mouse.tab {
            match event.kind {
                K::Drag(MouseButton::Left) => return self.drag_tab(event.column, event.row),
                K::Up(_) | K::Down(_) => self.mouse.tab = false,
                _ => {}
            }
        }
        if self.mouse.in_terminal && matches!(event.kind, K::Up(_) | K::Drag(_)) {
            self.mouse.in_terminal = !matches!(event.kind, K::Up(_));
            return Some(self.in_terminal(event));
        }
        if event.kind == K::Up(MouseButton::Left) {
            let selecting = self.mouse.dragging.take().is_some();
            return (selecting && self.vim.is_some()).then_some(Action::VimMouseDone);
        }
        if self.menu.is_some()
            && let Ok(action) = self.menu_mouse(event)
        {
            return action;
        }
        if self.git_panel.is_some() {
            return self.git_mouse(event);
        }
        if self.market().is_some() {
            return self.market_mouse(event);
        }
        if self.settings.is_some() {
            return self.settings_mouse(event);
        }
        if self.palette.is_some() {
            return self.palette_mouse(event);
        }
        let list = self.screen().completion;
        if let Some(popup) = self.popup.as_ref()
            && list.contains(at)
        {
            if let Some((lines, _)) = wheel(&event, self.view.window) {
                let motion = if lines < 0 { Motion::Up } else { Motion::Down };
                return (lines != 0).then_some(Action::Move(motion));
            }
            let row = usize::from(event.row - list.y);
            let pressed = event.kind == K::Down(MouseButton::Left);
            return pressed.then_some(Action::CompletionClick(popup.top + row));
        }
        if let K::Drag(MouseButton::Left) = event.kind {
            return self.drag(event);
        }
        let screen = self.screen();
        let on_tree = screen.explorer.contains(at);
        let pane =
            screen.panes.iter().find(|p| p.tabs.contains(at) || p.text.contains(at)).cloned();
        if let Some((lines, cols)) = wheel(&event, self.view.window) {
            if screen.terminal.contains(at) {
                return Some(self.in_terminal(event));
            }
            return match pane {
                Some(p) => Some(Action::Scroll { pane: p.pane, lines, cols }),
                None => on_tree.then_some(Action::ExplorerScroll(lines)),
            };
        }
        // A question must be answered before anything else is clicked.
        if matches!(self.prompt.as_ref().map(|p| &p.kind), Some(PromptKind::Confirm(_))) {
            return None;
        }
        if event.kind == K::Down(MouseButton::Left)
            && let Some(handle) = self.handle_at(event.column, event.row)
        {
            self.mouse.resizing = Some(handle);
            return None;
        }
        let screen = self.screen();
        if screen.terminal_bar.contains(at) {
            return self.terminal_bar(event);
        }
        if screen.terminal.contains(at) {
            return self.terminal_screen(event);
        }
        match event.kind {
            K::Down(MouseButton::Right) => self.right_click(event, pane, on_tree),
            K::Down(MouseButton::Left) if on_tree => {
                let tree = self.explorer()?;
                let row = usize::from(event.row - self.screen().explorer.y);
                let index = tree.top + row;
                Some(match self.clicked_twice(Entry::Row(index)) {
                    true => Action::ExplorerKeep(index),
                    false => Action::ExplorerClick(index),
                })
            }
            K::Down(button @ (MouseButton::Left | MouseButton::Middle)) => {
                let area = pane?;
                if area.tabs.contains(at) {
                    let hit =
                        area.hits.iter().find(|h| (h.start..h.end).contains(&event.column))?;
                    let (index, cross) = (hit.index, hit.close == event.column);
                    self.dispatch(Action::FocusPane(area.pane));
                    self.mouse.tab = button == MouseButton::Left && !cross;
                    Some(if cross || button == MouseButton::Middle {
                        Action::CloseTab(index)
                    } else if self.clicked_twice(Entry::Tab(area.pane, index)) {
                        Action::KeepTab
                    } else {
                        Action::ActivateTab(index)
                    })
                } else if button == MouseButton::Left {
                    self.press(&area, event)
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    /// True for the second click of a double click on a tab or explorer row.
    fn clicked_twice(&mut self, entry: Entry) -> bool {
        let last = self.mouse.entry.take();
        let twice = last.is_some_and(|(e, at)| e == entry && at.elapsed() < DOUBLE_CLICK);
        if !twice {
            self.mouse.entry = Some((entry, Instant::now()));
        }
        twice
    }

    /// What dragging from this cell would resize: a line, or the empty part of
    /// a tab bar.
    fn handle_at(&self, column: u16, row: u16) -> Option<Handle> {
        let screen = self.screen();
        let at = (column, row).into();
        let on_tab =
            |hits: &[super::TabHit]| hits.iter().any(|h| (h.start..h.end).contains(&column));
        if screen.explorer_edge.contains(at) {
            return Some(Handle::Explorer);
        }
        if screen.terminal_edge.contains(at) {
            return Some(Handle::Side);
        }
        if screen.terminal_bar.contains(at) {
            let busy = on_tab(&screen.terminal_tabs) || screen.terminal_new.contains(at);
            return (!busy && !self.terminals.on_side()).then_some(Handle::Terminal);
        }
        if screen.panes.iter().any(|p| p.tabs.contains(at) && on_tab(&p.hits)) {
            return None;
        }
        let border = screen.borders.iter().find(|b| b.rect.contains(at))?;
        Some(Handle::Border(border.clone()))
    }

    pub(super) fn resize_drag(&mut self, column: u16, row: u16) {
        if let Some(handle) = self.mouse.resizing.clone() {
            self.drag_handle(handle, column, row);
        }
    }

    fn palette_mouse(&mut self, event: MouseEvent) -> Option<Action> {
        let at = (event.column, event.row).into();
        if let Some((lines, _)) = wheel(&event, self.view.window) {
            let motion = if lines < 0 { Motion::Up } else { Motion::Down };
            return (lines != 0).then_some(Action::Move(motion));
        }
        if event.kind != MouseEventKind::Down(MouseButton::Left) {
            return None;
        }
        let (list, frame) = (self.screen().palette_list, self.screen().palette);
        if list.contains(at) {
            let top = self.palette.as_ref()?.top;
            Some(Action::PaletteClick(top + usize::from(event.row - list.y)))
        } else {
            (!frame.contains(at)).then_some(Action::Cancel)
        }
    }

    /// Left button down in the text of a pane.
    pub(super) fn press(&mut self, area: &PaneArea, event: MouseEvent) -> Option<Action> {
        self.dispatch(Action::FocusPane(area.pane));
        let row = event.row as isize - area.text.y as isize;
        let pos = self.position_at(area, event.column, row.max(0));
        // Ctrl or Alt click: go to the definition of what was clicked.
        if event.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) {
            self.dispatch(Action::PlaceCursor { pos, extend: false });
            return Some(Action::GotoDefinition);
        }
        self.mouse.dragging = Some(area.pane);
        if event.modifiers.contains(KeyModifiers::SHIFT) {
            return Some(Action::PlaceCursor { pos, extend: true });
        }
        let count = match self.mouse.click {
            Some((pane, p, at, n))
                if pane == area.pane && p == pos && at.elapsed() < DOUBLE_CLICK =>
            {
                n % 3 + 1
            }
            _ => 1,
        };
        self.mouse.click = Some((area.pane, pos, Instant::now(), count));
        Some(match count {
            2 => Action::SelectWord(pos),
            3 => Action::SelectLine(pos),
            _ => Action::PlaceCursor { pos, extend: false },
        })
    }

    fn drag(&mut self, event: MouseEvent) -> Option<Action> {
        let pane = self.mouse.dragging.filter(|&p| p == self.workspace.active_pane())?;
        let area = self.pane_area(pane)?;
        let text = area.text;
        // Dragging past an edge scrolls one row at a time.
        let row = match event.row {
            y if y < text.y => -1,
            y if y >= text.bottom() => text.height as isize,
            y => (y - text.y) as isize,
        };
        let pos = self.position_at(area, event.column, row);
        Some(Action::PlaceCursor { pos, extend: true })
    }
}
