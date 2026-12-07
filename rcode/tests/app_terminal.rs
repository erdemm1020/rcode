//! The terminal panel, with a real shell.
#![cfg(unix)]
use ratatui::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers as M, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::{Terminal, backend::TestBackend};
use rcode::app::{App, Message, PromptKind};
use rcode::clipboard::Clipboard;
use rcode::config::Config;
use rcode::ui;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

struct Setup {
    app: App,
    messages: Receiver<Message>,
}

const WIDTH: u16 = 80;
const HEIGHT: u16 = 24;

fn start() -> Setup {
    let mut config = Config::default();
    config.terminal.shell = "/bin/sh".into();
    config.terminal.height = 10;
    let mut app = App::new(config, Clipboard::internal());
    let (sender, messages) = channel();
    app.attach(sender);
    let mut s = Setup { app, messages };
    s.screen();
    s
}

impl Setup {
    fn key(&mut self, code: KeyCode, mods: M) {
        self.app.handle(Event::Key(KeyEvent::new(code, mods)));
    }

    fn ctrl(&mut self, c: char) {
        self.key(KeyCode::Char(c), M::CONTROL);
    }

    fn typed(&mut self, s: &str) {
        s.chars().for_each(|c| self.key(KeyCode::Char(c), M::NONE));
    }

    fn line(&mut self, command: &str) {
        self.typed(command);
        self.key(KeyCode::Enter, M::NONE);
    }

    fn screen(&mut self) -> Vec<String> {
        let mut terminal = Terminal::new(TestBackend::new(WIDTH, HEIGHT)).unwrap();
        terminal.draw(|f| ui::draw(f, &mut self.app)).unwrap();
        let buffer = terminal.backend().buffer();
        (0..HEIGHT).map(|y| (0..WIDTH).map(|x| buffer[(x, y)].symbol()).collect()).collect()
    }

    #[track_caller]
    fn wait(&mut self, what: &str, done: impl Fn(&mut Setup) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !done(self) {
            assert!(Instant::now() < deadline, "timeout: {what}\n{:#?}", self.screen());
            if let Ok(message) = self.messages.recv_timeout(Duration::from_millis(20)) {
                self.app.receive(message);
            }
        }
    }

    #[track_caller]
    fn sees(&mut self, text: &'static str) {
        self.wait(text, |s| s.screen().iter().any(|l| l.contains(text)));
    }

    fn mouse(&mut self, kind: MouseEventKind, column: u16, row: u16) {
        let event = MouseEvent { kind, column, row, modifiers: M::NONE };
        self.app.handle(Event::Mouse(event));
    }

    fn locate(&mut self, text: &str) -> (u16, u16) {
        let screen = self.screen();
        let found = screen.iter().enumerate().find_map(|(y, l)| {
            let at = l.find(text)?;
            Some((l[..at].chars().count() as u16, y as u16))
        });
        found.unwrap_or_else(|| panic!("{text:?} not on screen: {screen:#?}"))
    }

    fn command(&mut self, name: &str) {
        self.key(KeyCode::F(1), M::NONE);
        self.typed(name);
        self.key(KeyCode::Enter, M::NONE);
    }
}

#[test]
fn ctrl_j_opens_a_shell_at_the_bottom() {
    let mut s = start();
    s.ctrl('j');
    assert!(s.app.terminal_focused());
    s.screen();
    s.line("echo sum=$((40+2))");
    s.sees("sum=42");
    let (_, y) = s.locate("sum=42");
    assert!(y > HEIGHT - 12, "the panel is at the bottom");
    s.line("stty size");
    s.sees("9 80");
}

#[test]
fn shortcuts_of_the_editor_go_to_the_shell() {
    let mut s = start();
    s.typed("text");
    s.ctrl('j');
    // The program says when it is running: before that, the shell may swallow Ctrl+C.
    s.line("sh -c \"echo rea''dy; exec sleep 30\"");
    s.sees("ready");
    s.wait("sleeping", |s| s.app.terminals().busy() == 1);
    s.ctrl('c');
    s.wait("interrupted", |s| s.app.terminals().busy() == 0);
    s.line("echo alive");
    s.sees("alive");
    s.ctrl('q');
    s.ctrl('w');
    assert!(!s.app.should_quit() && s.app.prompt().is_none());
    assert_eq!(s.app.doc().text(), "text");
}

#[test]
fn hiding_keeps_the_session_and_f4_returns_to_the_editor() {
    let mut s = start();
    s.ctrl('j');
    s.line("echo kept");
    s.sees("kept");
    s.ctrl('j');
    assert!(!s.app.terminal_focused());
    assert!(!s.screen().iter().any(|l| l.contains("kept")));
    s.ctrl('j');
    s.sees("kept");
    s.key(KeyCode::F(4), M::NONE);
    assert!(!s.app.terminal_focused() && s.app.terminals().visible);
    s.typed("in the editor");
    assert_eq!(s.app.doc().text(), "in the editor");
    s.ctrl('j');
    assert!(s.app.terminal_focused(), "Ctrl+J goes back to a visible panel");
    assert_eq!(s.app.terminals().len(), 1);
}

#[test]
fn leaving_the_shell_closes_the_panel() {
    let mut s = start();
    s.ctrl('j');
    s.line("exit");
    s.wait("closed", |s| s.app.terminals().is_empty());
    assert!(!s.app.terminals().visible && !s.app.terminal_focused());
    s.ctrl('j');
    s.line("exit 7");
    s.wait("closed", |s| s.app.terminals().is_empty());
    assert!(s.app.status().contains('7'), "{}", s.app.status());
}

#[test]
fn several_terminals_have_tabs() {
    let mut s = start();
    s.ctrl('j');
    s.line("echo first");
    s.sees("first");
    s.command("terminal : nouveau");
    assert_eq!((s.app.terminals().len(), s.app.terminals().active), (2, 1));
    s.line("echo second");
    s.sees("second");
    s.key(KeyCode::PageUp, M::CONTROL);
    s.sees("first");
    let tab = s.locate("sh 2");
    s.mouse(MouseEventKind::Down(MouseButton::Left), tab.0, tab.1);
    s.sees("second");
    let plus = s.locate(" + ");
    s.mouse(MouseEventKind::Down(MouseButton::Left), plus.0 + 1, plus.1);
    assert_eq!(s.app.terminals().len(), 3);
    s.command("terminal : fermer");
    assert_eq!(s.app.terminals().len(), 2);
}

#[test]
fn running_commands_are_not_killed_silently() {
    let mut s = start();
    s.ctrl('j');
    s.line("sleep 30");
    s.wait("sleeping", |s| s.app.terminals().busy() == 1);
    s.command("terminal : fermer");
    assert!(s.app.prompt().is_some());
    s.typed("n");
    assert_eq!(s.app.terminals().len(), 1);
    s.command("quitter");
    assert!(!s.app.should_quit());
    assert!(matches!(s.app.prompt().map(|p| &p.kind), Some(PromptKind::Confirm(_))));
    s.typed("o");
    assert!(s.app.should_quit());
}

#[test]
fn pasting_and_copying_with_the_mouse() {
    let mut s = start();
    s.ctrl('j');
    s.screen();
    s.app.handle(Event::Paste("echo cop''ied-text".into()));
    s.key(KeyCode::Enter, M::NONE);
    s.sees("copied-text");
    let (x, y) = s.locate("copied-text");
    s.mouse(MouseEventKind::Down(MouseButton::Left), x, y);
    s.mouse(MouseEventKind::Drag(MouseButton::Left), x + 5, y);
    s.mouse(MouseEventKind::Up(MouseButton::Left), x + 5, y);
    s.mouse(MouseEventKind::Down(MouseButton::Left), 3, 1); // back to the editor
    assert!(!s.app.terminal_focused());
    s.ctrl('v');
    assert_eq!(s.app.doc().text(), "copied");
}

#[test]
fn the_wheel_reads_the_history() {
    let mut s = start();
    s.ctrl('j');
    s.screen();
    s.line("i=0; while [ $i -lt 60 ]; do echo row-$i.; i=$((i+1)); done");
    s.sees("row-59.");
    for _ in 0..30 {
        s.mouse(MouseEventKind::ScrollUp, 5, HEIGHT - 4);
    }
    s.sees("row-0.");
    s.typed(" ");
    s.wait("back to the end", |s| s.screen().iter().any(|l| l.contains("row-59.")));
}

#[test]
fn a_flood_does_not_block_the_editor() {
    let mut s = start();
    s.ctrl('j');
    s.screen();
    s.line("yes flood");
    s.sees("flood");
    let started = Instant::now();
    for _ in 0..50 {
        if let Ok(message) = s.messages.recv_timeout(Duration::from_secs(1)) {
            s.app.receive(message);
        }
    }
    s.ctrl('c');
    s.line("echo stopped");
    s.sees("stopped");
    assert!(started.elapsed() < Duration::from_secs(8));
}

#[test]
fn tiny_screens_and_missing_threads_are_harmless() {
    let mut s = start();
    s.ctrl('j');
    for (w, h) in [(1, 1), (5, 3), (30, 4), (0, 0)] {
        let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
        terminal.draw(|f| ui::draw(f, &mut s.app)).unwrap();
    }
    let mut app = App::new(Config::default(), Clipboard::internal());
    app.handle(Event::Key(KeyEvent::new(KeyCode::Char('j'), M::CONTROL)));
    assert!(!app.terminal_focused() && !app.status().is_empty());
}

#[test]
fn the_panel_is_resized_with_the_mouse_and_keys() {
    let mut s = start();
    s.ctrl('j');
    s.screen();
    let (_, bar) = s.locate("sh 1");
    // The empty end of the tab bar is the handle.
    s.mouse(MouseEventKind::Down(MouseButton::Left), 60, bar);
    s.mouse(MouseEventKind::Drag(MouseButton::Left), 60, 5);
    s.mouse(MouseEventKind::Up(MouseButton::Left), 60, 5);
    assert_eq!(s.locate("sh 1").1, 5);
    s.line("stty size");
    s.sees("17 80");
    s.key(KeyCode::Down, M::CONTROL | M::ALT);
    assert_eq!(s.locate("sh 1").1, 7);
    s.key(KeyCode::Up, M::CONTROL | M::ALT);
    assert_eq!(s.locate("sh 1").1, 5);
}
