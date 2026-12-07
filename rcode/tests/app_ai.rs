//! Suggestions shown after the cursor, and what the keys do with them.
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers as M};
use ratatui::{Terminal, backend::TestBackend};
use rcode::action::Action;
use rcode::ai::Backend;
use rcode::app::{App, Message};
use rcode::cli::FileArg;
use rcode::clipboard::Clipboard;
use rcode::config::Config;
use rcode::ui;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use std::{fs, path::PathBuf};

struct Setup {
    app: App,
    messages: Receiver<Message>,
    asked: Arc<Mutex<Vec<(String, String)>>>,
}

fn folder(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("rcode-ai-{}-{n}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// The model answers `answer` followed by what it saw before the cursor.
fn start_with(
    file: &str,
    content: &str,
    enabled: bool,
    answer: Result<&'static str, &'static str>,
) -> Setup {
    let path = folder("t").join(file);
    fs::write(&path, content).unwrap();
    let mut config = Config::default();
    (config.ai.enabled, config.ai.delay) = (enabled, 0);
    let mut app = App::new(config, Clipboard::internal());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = asked.clone();
    let backend: Backend = Box::new(move |prompt, model| {
        log.lock().unwrap().push((prompt.before.clone(), model.to_string()));
        answer.map(String::from).map_err(String::from)
    });
    app.set_ai_backend(backend);
    let (sender, messages) = channel();
    app.attach(sender);
    app.open_args(&[FileArg { path, line: None, column: None }]);
    Setup { app, messages, asked }
}

fn start(content: &str) -> Setup {
    start_with("a.rs", content, true, Ok(" + 1;"))
}

impl Setup {
    fn key(&mut self, code: KeyCode) {
        self.app.handle(Event::Key(KeyEvent::new(code, M::NONE)));
    }

    fn typed(&mut self, s: &str) {
        s.chars().for_each(|c| self.key(KeyCode::Char(c)));
    }

    /// Handles messages until `done`, or fails.
    #[track_caller]
    fn wait(&mut self, what: &str, done: impl Fn(&App) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !done(&self.app) {
            assert!(Instant::now() < deadline, "timeout: {what}; {}", self.app.status());
            if let Ok(message) = self.messages.recv_timeout(Duration::from_millis(20)) {
                self.app.receive(message);
            }
        }
    }

    /// Nothing else is coming.
    fn quiet(&mut self) {
        while let Ok(message) = self.messages.recv_timeout(Duration::from_millis(150)) {
            self.app.receive(message);
        }
    }

    fn calls(&self) -> usize {
        self.asked.lock().unwrap().len()
    }
}

#[test]
fn nothing_is_sent_unless_enabled() {
    let mut s = start_with("a.rs", "let a = \n", false, Ok("x"));
    s.app.doc_goto(1, 9);
    s.typed("b");
    s.quiet();
    assert_eq!((s.calls(), s.app.suggestion()), (0, None));
}

#[test]
fn a_suggestion_appears_after_typing_and_tab_takes_it() {
    let mut s = start("let a = \n");
    s.app.doc_goto(1, 9);
    s.typed("b");
    s.wait("suggestion", |a| a.suggestion().is_some());
    assert_eq!(s.app.suggestion(), Some(" + 1;"));
    assert_eq!(
        s.asked.lock().unwrap()[0],
        ("let a = b".to_string(), "claude-haiku-5-5".to_string())
    );
    s.key(KeyCode::Tab);
    assert_eq!(s.app.doc().text(), "let a = b + 1;\n");
    assert_eq!(s.app.suggestion(), None);
    // One undo takes back the suggestion only.
    s.app.handle(Event::Key(KeyEvent::new(KeyCode::Char('z'), M::CONTROL)));
    assert_eq!(s.app.doc().text(), "let a = b\n");
}

#[test]
fn escape_and_any_edit_or_move_dismiss_it() {
    let mut s = start("let a = \n");
    s.app.doc_goto(1, 9);
    s.typed("b");
    s.wait("first", |a| a.suggestion().is_some());
    s.key(KeyCode::Esc);
    assert_eq!(s.app.suggestion(), None);
    s.quiet();
    s.typed("c");
    s.wait("second", |a| a.suggestion().is_some());
    s.key(KeyCode::Left);
    assert_eq!(s.app.suggestion(), None, "the cursor moved");
    s.key(KeyCode::Right);
    assert_eq!(s.app.suggestion(), None, "and it does not come back by itself");
}

#[test]
fn only_the_answer_to_the_latest_state_is_shown() {
    let mut s = start("\n");
    s.typed("a");
    s.typed("b");
    s.wait("suggestion", |a| a.suggestion().is_some());
    s.quiet();
    assert_eq!(s.app.suggestion(), Some(" + 1;"));
    let before = s.asked.lock().unwrap().last().unwrap().0.clone();
    assert_eq!(before, "ab", "the answer belongs to what is on screen");
}

#[test]
fn files_with_secrets_and_the_middle_of_a_line_are_left_alone() {
    let mut s = start_with(".env", "KEY=\n", true, Ok("x"));
    s.app.doc_goto(1, 5);
    s.typed("1");
    s.quiet();
    assert_eq!(s.calls(), 0);

    let mut s = start("let a = 1;\n");
    s.app.doc_goto(1, 5);
    s.typed("z");
    s.quiet();
    assert_eq!(s.calls(), 0, "text follows the cursor on its line");
}

#[test]
fn the_suggestion_can_be_asked_for_by_hand() {
    let mut s = start("let a = 1;\nlet b = ");
    s.app.doc_goto(2, 9);
    s.app.dispatch(Action::Suggest);
    s.wait("suggestion", |a| a.suggestion().is_some());
    s.app.dispatch(Action::AcceptSuggestion);
    assert_eq!(s.app.doc().text(), "let a = 1;\nlet b =  + 1;");
}

#[test]
fn a_failure_is_shown_once_in_the_status_bar() {
    let mut s = start_with("a.rs", "x\n", true, Err("clé refusée"));
    s.app.doc_goto(1, 2);
    s.typed("y");
    s.wait("error", |a| a.status().contains("clé refusée"));
    assert!(s.app.status().starts_with("IA"), "{}", s.app.status());
    assert_eq!(s.app.suggestion(), None);
}

#[test]
fn the_suggestion_is_drawn_dimmed_after_the_cursor() {
    let mut s = start("let a = \n");
    s.app.doc_goto(1, 9);
    s.typed("b");
    s.wait("suggestion", |a| a.suggestion().is_some());
    let mut terminal = Terminal::new(TestBackend::new(60, 8)).unwrap();
    terminal.draw(|f| ui::draw(f, &mut s.app)).unwrap();
    let buffer = terminal.backend().buffer().clone();
    let line = |y: u16| -> String { (0..60).map(|x| buffer[(x, y)].symbol()).collect() };
    let y = (0..8).find(|&y| line(y).contains("let a = b + 1;")).expect("the line is shown");
    let row = line(y);
    let first = row[..row.find("let a = b + 1;").unwrap()].chars().count() as u16;
    let ghost = &buffer[(first + 9, y)];
    assert_eq!(ghost.symbol(), " ");
    let plus = &buffer[(first + 10, y)];
    assert_eq!(plus.symbol(), "+");
    assert_eq!(plus.fg, s.app.theme().ghost.fg.unwrap());
    assert_ne!(plus.fg, buffer[(first, y)].fg, "not the colour of the text");
}
