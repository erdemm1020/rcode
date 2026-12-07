//! Information under the pointer, formatting and quick fixes, against a fake
//! server.
#[path = "support/fake_lsp.rs"]
mod fake_lsp;

use fake_lsp::{Options, Shared};
use ratatui::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers as M, MouseEvent, MouseEventKind,
};
use ratatui::{Terminal, backend::TestBackend};
use rcode::action::Action;
use rcode::app::{App, Message};
use rcode::cli::FileArg;
use rcode::clipboard::Clipboard;
use rcode::config::Config;
use rcode::lsp::uri::path_to_uri;
use rcode::ui;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::{fs, path::PathBuf, time::Duration, time::Instant};

struct Setup {
    app: App,
    messages: Receiver<Message>,
    log: Shared,
    file: PathBuf,
}

fn start(content: &str, options: Options, config: &str) -> Setup {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("rcode-extras-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let file = rcode::workspace::identity(&dir).join("main.py");
    fs::write(&file, content).unwrap();
    let mut config = Config::parse(config).unwrap();
    config.git.enabled = false;
    let (connect, log) = fake_lsp::connector(options);
    let mut app = App::new(config, Clipboard::internal());
    let (sender, messages) = channel();
    app.set_connector(connect);
    app.attach(sender);
    app.open_args(&[FileArg { path: file.clone(), line: None, column: None }]);
    let mut s = Setup { app, messages, log, file };
    let uri = path_to_uri(&s.file);
    s.wait("opened", move |_, log| log.documents.contains_key(&uri));
    draw(&mut s.app);
    s
}

impl Setup {
    #[track_caller]
    fn wait(&mut self, what: &str, done: impl Fn(&App, &fake_lsp::Log) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !done(&self.app, &self.log.lock().unwrap()) {
            assert!(
                Instant::now() < deadline,
                "timeout: {what}; {}; {:?} {:?}",
                self.app.status(),
                self.app.doc().text(),
                self.log.lock().map(|l| l.methods.clone())
            );
            if let Ok(message) = self.messages.recv_timeout(Duration::from_millis(20)) {
                self.app.receive(message);
            }
        }
    }

    /// Handles what arrives during a short while.
    fn settle(&mut self) {
        let until = Instant::now() + Duration::from_millis(250);
        while Instant::now() < until {
            if let Ok(message) = self.messages.recv_timeout(Duration::from_millis(20)) {
                self.app.receive(message);
            }
        }
    }

    fn asked(&self, method: &str) -> bool {
        self.log.lock().unwrap().methods.iter().any(|m| m == method)
    }
}

fn draw(app: &mut App) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(80, 20)).unwrap();
    terminal.draw(|f| ui::draw(f, app)).unwrap();
    let buffer = terminal.backend().buffer().clone();
    (0..20).map(|y| (0..80).map(|x| buffer[(x, y)].symbol()).collect()).collect()
}

fn key(app: &mut App, code: KeyCode, mods: M) {
    app.handle(Event::Key(KeyEvent::new(code, mods)));
}

/// Moves the pointer, no button held, over the first occurrence of `text`.
fn point(app: &mut App, text: &str) {
    let screen = draw(app);
    let (row, line) = screen.iter().enumerate().skip(1).find(|(_, l)| l.contains(text)).unwrap();
    let column = line[..line.find(text).unwrap()].chars().count() as u16;
    app.handle(Event::Mouse(MouseEvent {
        kind: MouseEventKind::Moved,
        column,
        row: row as u16,
        modifiers: M::NONE,
    }));
}

#[test]
fn information_about_the_name_at_the_cursor() {
    let mut s = start("total = 1\n", Options::default(), "");
    s.app.dispatch(Action::ShowInfo);
    s.wait("information", |app, _| app.info().is_some());
    let screen = draw(&mut s.app).join("\n");
    assert!(screen.contains("def total() -> int"), "{screen}");
    assert!(screen.contains("Renvoie le nom."), "marks removed:\n{screen}");
    assert!(!screen.contains("```"));
    key(&mut s.app, KeyCode::Esc, M::NONE);
    assert!(s.app.info().is_none());
}

#[test]
fn resting_the_pointer_shows_it_and_leaving_hides_it() {
    let mut s = start("total = 1\n", Options::default(), "");
    point(&mut s.app, "total");
    assert!(s.app.info().is_none(), "not at once");
    s.wait("information", |app, _| app.info().is_some());
    // Far from the name and from the popup.
    draw(&mut s.app);
    s.app.handle(Event::Mouse(MouseEvent {
        kind: MouseEventKind::Moved,
        column: 70,
        row: 15,
        modifiers: M::NONE,
    }));
    assert!(s.app.info().is_none());
}

#[test]
fn problems_under_the_pointer_are_said_too() {
    let mut s = start("BAD = 1\n", Options::default(), "");
    s.wait("diagnostics", |app, _| !app.diagnostics().is_empty());
    point(&mut s.app, "BAD");
    s.wait("information", |app, _| app.info().is_some());
    assert!(draw(&mut s.app).join("\n").contains("mauvais code"));
}

#[test]
fn resting_can_be_turned_off() {
    let mut s = start("total = 1\n", Options::default(), "[lsp]\nhover = false\n");
    point(&mut s.app, "total");
    std::thread::sleep(Duration::from_millis(600));
    s.settle();
    assert!(s.app.info().is_none() && !s.asked("textDocument/hover"));
}

#[test]
fn formatting_changes_the_text_without_saving() {
    let mut s = start("a  = 1\nb  = 2\n", Options::default(), "");
    s.app.dispatch(Action::FormatDocument);
    s.wait("formatted", |app, _| app.doc().text() == "a = 1\nb = 2\n");
    assert_eq!(fs::read_to_string(&s.file).unwrap(), "a  = 1\nb  = 2\n");
}

#[test]
fn saving_can_format_first() {
    let mut s = start("a  = 1\n", Options::default(), "[editor]\nformat_on_save = true\n");
    key(&mut s.app, KeyCode::Char('s'), M::CONTROL);
    s.wait("saved", |app, _| !app.doc().is_modified() && app.doc().text() == "a = 1\n");
    assert_eq!(fs::read_to_string(&s.file).unwrap(), "a = 1\n");
}

#[test]
fn a_silent_server_does_not_keep_a_file_unsaved() {
    let options = Options { delay: Some("textDocument/formatting"), ..Options::default() };
    let mut s = start("a  = 1\n", options, "[editor]\nformat_on_save = true\n");
    s.app.doc_goto(1, 1);
    s.app.dispatch(Action::InsertChar('#'));
    key(&mut s.app, KeyCode::Char('s'), M::CONTROL);
    assert!(s.app.doc().is_modified(), "waiting for the server");
    for _ in 0..3 {
        s.app.tick();
    }
    assert_eq!(fs::read_to_string(&s.file).unwrap(), "#a  = 1\n", "{}", s.app.status());
}

#[test]
fn saving_does_not_format_unless_asked() {
    let mut s = start("a  = 1\n", Options::default(), "");
    key(&mut s.app, KeyCode::Char('s'), M::CONTROL);
    s.settle();
    assert!(!s.asked("textDocument/formatting"));
}

#[test]
fn a_quick_fix_is_chosen_in_a_list_and_applied() {
    let mut s = start("x = 1\n", Options::default(), "");
    s.app.dispatch(Action::QuickFix);
    s.wait("list", |app, _| app.menu().is_some());
    let screen = draw(&mut s.app).join("\n");
    assert!(screen.contains("Ajouter un en-tête"), "{screen}");
    key(&mut s.app, KeyCode::Enter, M::NONE);
    assert_eq!(s.app.doc().text(), "# fixed\nx = 1\n");
    assert_eq!(fs::read_to_string(&s.file).unwrap(), "x = 1\n", "nothing written");
}

#[test]
fn a_fix_made_by_a_command_is_accepted() {
    let mut s = start("x = 1\n", Options::default(), "");
    s.app.dispatch(Action::QuickFix);
    s.wait("list", |app, _| app.menu().is_some());
    key(&mut s.app, KeyCode::Down, M::NONE);
    key(&mut s.app, KeyCode::Enter, M::NONE);
    s.wait("applied", |app, _| app.doc().text() == "# by command\nx = 1\n");
}

#[test]
fn changes_nobody_asked_for_are_refused() {
    let options = Options { pushy: true, ..Options::default() };
    let mut s = start("x = 1\n", options, "");
    s.wait("answered", |_, log| log.methods.iter().any(|m| m == "reply"));
    s.settle();
    assert_eq!(s.app.doc().text(), "x = 1\n");
}

#[test]
fn nothing_to_fix_is_said() {
    let options = Options { nowhere: true, ..Options::default() };
    let mut s = start("x = 1\n", options, "");
    s.app.dispatch(Action::QuickFix);
    s.wait("said", |app, _| app.status().contains("Aucune correction"));
    assert!(s.app.menu().is_none());
}
