//! The terminal panel.
use super::{App, Focus, Message, Pending, PromptKind};
use crate::action::Action;
use crate::terminal::{
    Pty, Screen, Session, Shell, Signal, encode_key, encode_mouse, encode_paste,
};
use ratatui::crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use std::path::{Path, PathBuf};
use vt100::MouseProtocolMode;

const WHEEL_LINES: isize = 3;

impl App {
    /// Shows and focuses the panel, or hides it when it already has the focus.
    pub(super) fn toggle_terminal(&mut self) {
        if self.focus == Focus::Terminal {
            self.terminals.visible = false;
            self.focus_editor();
        } else if self.terminals.is_empty() {
            self.new_terminal();
        } else {
            self.focus_terminal();
        }
    }

    pub(super) fn focus_terminal(&mut self) {
        if !self.terminals.is_empty() {
            self.terminals.visible = true;
            self.focus = Focus::Terminal;
        }
    }

    pub(super) fn new_terminal(&mut self) {
        let Some(messages) = self.messages.clone() else {
            return self.notify("Terminal indisponible");
        };
        let program = self.config.terminal.shell.clone();
        let default = std::env::var("SHELL").unwrap_or_else(|_| "shell".into());
        let name = if program.is_empty() { &default } else { &program };
        let name = Path::new(name)
            .file_stem()
            .map_or_else(|| "shell".into(), |n| n.to_string_lossy().into_owned());
        let folder = self
            .tree
            .as_ref()
            .map(|t| t.root().to_path_buf())
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        let (id, (rows, cols)) = self.terminals.prepare();
        let shell = Shell { program, args: Vec::new() };
        let spawned = Pty::spawn(&shell, &folder, rows, cols, move |signal| {
            // Fails only while quitting.
            let _ = messages.send(Message::Terminal(id, signal));
        });
        match spawned {
            Ok(pty) => {
                let screen = Screen::new(rows, cols);
                self.terminals.add(Session { id, name, screen, pty });
                self.focus_terminal();
            }
            Err(e) => self.notify(&format!("Impossible d'ouvrir un terminal : {e}")),
        }
    }

    /// Closes the current terminal, asking first if a command is running.
    pub(super) fn close_terminal(&mut self) {
        let Some(session) = self.terminals.current() else { return };
        let id = session.id;
        if session.pty.busy() {
            self.ask(PromptKind::Confirm(Pending::CloseTerminal(id)));
        } else {
            self.remove_terminal(id);
        }
    }

    pub(super) fn remove_terminal(&mut self, id: usize) {
        if let Some(index) = self.terminals.position(id) {
            self.terminals.remove(index);
        }
        if self.terminals.is_empty() {
            self.terminals.visible = false;
            if self.focus == Focus::Terminal {
                self.focus_editor();
            }
        }
    }

    pub(super) fn terminal_signal(&mut self, id: usize, signal: Signal) {
        let Some(index) = self.terminals.position(id) else { return };
        let session = &mut self.terminals.sessions[index];
        let replies = session.screen.feed(&session.pty.take_output());
        if !replies.is_empty() {
            session.pty.write(&replies);
        }
        if let Signal::Exited(code) = signal {
            self.remove_terminal(id);
            if code != 0 {
                self.notify(&format!("Terminal terminé (code {code})"));
            }
        }
    }

    /// Actions while the terminal has the focus: they concern the program.
    pub(super) fn terminal_action(&mut self, action: Action) {
        use Action::*;
        let text = match action {
            Paste => Some(self.clipboard.get()),
            InsertText(ref text) => Some(text.clone()),
            _ => None,
        };
        let Some(session) = self.terminals.current_mut() else { return };
        // A page keeps one line of context.
        let page = session.screen.vt().size().0.get() as isize - 1;
        let bytes = match action {
            TerminalKey(key) => encode_key(key, session.screen.vt().application_cursor()),
            _ if text.is_some() => {
                let bracketed = session.screen.vt().bracketed_paste();
                encode_paste(&text.unwrap_or_default(), bracketed)
            }
            TerminalPageUp => return session.screen.scroll(page),
            TerminalPageDown => return session.screen.scroll(-page),
            Copy => {
                if let Some(text) = session.screen.selected_text() {
                    self.clipboard.set(&text);
                }
                return;
            }
            _ => return,
        };
        if !bytes.is_empty() {
            // Typing shows the end of the output again.
            session.screen.scroll_to_bottom();
            session.screen.clear_selection();
            session.pty.write(&bytes);
        }
    }

    /// A mouse event, relative to the terminal's screen. Programs that follow
    /// the mouse receive it (Shift bypasses them); else it scrolls and selects.
    pub(super) fn terminal_mouse(&mut self, event: MouseEvent) {
        use MouseEventKind as K;
        let Some(session) = self.terminals.current_mut() else { return };
        let vt = session.screen.vt();
        let (mode, encoding) = (vt.mouse_protocol_mode(), vt.mouse_protocol_encoding());
        let shift = event.modifiers.contains(KeyModifiers::SHIFT);
        if mode != MouseProtocolMode::None && !shift && vt.scrollback() == 0 {
            if let Some(report) = encode_mouse(event, mode, encoding) {
                session.pty.write(&report);
            }
            return;
        }
        let (full_screen, app_cursor) = (vt.alternate_screen(), vt.application_cursor());
        match event.kind {
            K::ScrollUp | K::ScrollDown => {
                let up = event.kind == K::ScrollUp;
                if full_screen {
                    // Full screen programs have no history: move their cursor.
                    let arrow = match (up, app_cursor) {
                        (true, false) => "\x1b[A",
                        (false, false) => "\x1b[B",
                        (true, true) => "\x1bOA",
                        (false, true) => "\x1bOB",
                    };
                    session.pty.write(arrow.repeat(WHEEL_LINES as usize).as_bytes());
                } else {
                    session.screen.scroll(if up { WHEEL_LINES } else { -WHEEL_LINES });
                }
            }
            K::Down(MouseButton::Left) => session.screen.select_start(event.row, event.column),
            K::Drag(MouseButton::Left) => session.screen.select_to(event.row, event.column),
            K::Up(MouseButton::Left) => {
                if let Some(text) = session.screen.selected_text() {
                    self.clipboard.set(&text);
                    self.notify("Sélection copiée");
                }
            }
            _ => {}
        }
    }
}
