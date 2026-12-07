//! Mouse events on the terminal panel.
use super::App;
use crate::action::Action;
use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use vt100::MouseProtocolMode;

impl App {
    /// The event with a position relative to the terminal's screen, clamped to it.
    pub(super) fn in_terminal(&self, mut event: MouseEvent) -> Action {
        let area = self.screen().terminal;
        let inside = |value: u16, start: u16, length: u16| {
            value.saturating_sub(start).min(length.saturating_sub(1))
        };
        event.column = inside(event.column, area.x, area.width);
        event.row = inside(event.row, area.y, area.height);
        Action::TerminalMouse(event)
    }

    pub(super) fn terminal_bar(&mut self, event: MouseEvent) -> Option<Action> {
        use MouseEventKind as K;
        if event.kind == K::Down(MouseButton::Right) {
            self.terminal_menu((event.column, event.row));
            return None;
        }
        let K::Down(button @ (MouseButton::Left | MouseButton::Middle)) = event.kind else {
            return None;
        };
        let screen = self.screen();
        if screen.terminal_new.contains((event.column, event.row).into()) {
            return Some(Action::NewTerminal);
        }
        let hit = screen.terminal_tabs.iter().find(|h| (h.start..h.end).contains(&event.column))?;
        Some(match hit.close == event.column || button == MouseButton::Middle {
            true => Action::CloseTerminalTab(hit.index),
            false => Action::ActivateTerminal(hit.index),
        })
    }

    pub(super) fn terminal_screen(&mut self, event: MouseEvent) -> Option<Action> {
        match event.kind {
            // A program that asked for the mouse keeps the right button.
            MouseEventKind::Down(MouseButton::Right)
                if self.terminals.current().is_some_and(|s| {
                    s.screen.vt().mouse_protocol_mode() == MouseProtocolMode::None
                }) =>
            {
                self.dispatch(Action::ActivateTerminal(self.terminals.active));
                self.terminal_menu((event.column, event.row));
                None
            }
            MouseEventKind::Down(_) => {
                self.dispatch(Action::ActivateTerminal(self.terminals.active));
                self.mouse.in_terminal = true;
                Some(self.in_terminal(event))
            }
            // Only some programs want to know where the pointer is.
            MouseEventKind::Moved => {
                let session = self.terminals.current()?;
                let all = session.screen.vt().mouse_protocol_mode() == MouseProtocolMode::AnyMotion;
                all.then(|| self.in_terminal(event))
            }
            _ => None,
        }
    }
}
