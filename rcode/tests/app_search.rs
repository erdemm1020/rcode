//! The file finder and the search in the project.
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers as M};
use rcode::app::{App, Message};
use rcode::cli::FileArg;
use rcode::clipboard::Clipboard;
use rcode::config::Config;
use std::sync::mpsc::{Receiver, channel};
use std::{fs, path::PathBuf, time::Duration, time::Instant};

struct Setup {
    app: App,
    messages: Receiver<Message>,
    dir: PathBuf,
}

fn start(name: &str) -> Setup {
    let dir = std::env::temp_dir().join(format!("rcode-appfind-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("src/main.rs"), "fn main() {\n    helper();\n}\n").unwrap();
    fs::write(dir.join("src/helper.rs"), "pub fn helper() {}\n").unwrap();
    fs::write(dir.join("notes.md"), "Helper notes\n").unwrap();
    let dir = rcode::workspace::identity(&dir);
    let mut app = App::new(Config::default(), Clipboard::internal());
    let (sender, messages) = channel();
    app.attach(sender);
    app.open_args(&[FileArg { path: dir.clone(), line: None, column: None }]);
    Setup { app, messages, dir }
}

impl Setup {
    fn key(&mut self, code: KeyCode, mods: M) {
        self.app.handle(Event::Key(KeyEvent::new(code, mods)));
    }

    fn typed(&mut self, s: &str) {
        s.chars().for_each(|c| self.key(KeyCode::Char(c), M::NONE));
    }

    /// Waits for the search to finish.
    #[track_caller]
    fn settle(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while self.app.searching() {
            assert!(Instant::now() < deadline, "search never ended");
            if let Ok(message) = self.messages.recv_timeout(Duration::from_millis(20)) {
                self.app.receive(message);
            }
        }
    }

    fn items(&self) -> Vec<String> {
        let palette = self.app.palette().expect("a list is open");
        palette.matches.iter().map(|&i| palette.items[i].label.clone()).collect()
    }

    fn name(&self) -> String {
        let path = self.app.doc().path().unwrap();
        rcode::workspace::slashed(path.strip_prefix(&self.dir).unwrap())
    }
}

#[test]
fn ctrl_p_opens_a_file_of_the_project() {
    let mut s = start("finder");
    s.key(KeyCode::Char('p'), M::CONTROL);
    s.settle();
    assert_eq!(s.items(), ["notes.md", "src/helper.rs", "src/main.rs"]);
    s.typed("mai");
    s.settle();
    assert_eq!(s.items(), ["src/main.rs"]);
    s.key(KeyCode::Enter, M::NONE);
    assert!(s.app.palette().is_none() && !s.app.explorer_focused());
    assert_eq!(s.name(), "src/main.rs");
}

#[test]
fn a_leading_angle_bracket_turns_the_finder_into_the_palette() {
    let mut s = start("angle");
    s.key(KeyCode::Char('p'), M::CONTROL);
    s.typed(">enreg");
    assert_eq!(s.items()[0], "Fichier : enregistrer");
    s.key(KeyCode::Backspace, M::NONE);
    for _ in 0..5 {
        s.key(KeyCode::Backspace, M::NONE);
    }
    s.settle();
    assert_eq!(s.items().len(), 3, "back to files");
}

#[test]
fn searching_the_project_jumps_to_the_line() {
    let mut s = start("text");
    s.key(KeyCode::Char('k'), M::CONTROL);
    s.typed("helper");
    s.settle();
    assert_eq!(s.items(), ["notes.md:1", "src/helper.rs:1", "src/main.rs:2"]);
    s.key(KeyCode::Char('t'), M::CONTROL); // case sensitive
    s.settle();
    assert_eq!(s.items(), ["src/helper.rs:1", "src/main.rs:2"]);
    s.key(KeyCode::Down, M::NONE);
    s.key(KeyCode::Enter, M::NONE);
    assert_eq!(s.name(), "src/main.rs");
    assert_eq!(s.app.doc().line_col(s.app.doc().cursor()), (1, 4));
}

#[test]
fn the_search_starts_from_the_selection_and_sees_unsaved_text() {
    let mut s = start("unsaved");
    s.key(KeyCode::Char('p'), M::CONTROL);
    s.typed("notes");
    s.settle();
    s.key(KeyCode::Enter, M::NONE);
    s.typed("zebra ");
    s.app.doc_goto(1, 1);
    for _ in 0..5 {
        s.key(KeyCode::Right, M::SHIFT);
    }
    s.key(KeyCode::Char('k'), M::CONTROL);
    assert_eq!(s.app.palette().unwrap().query.text, "zebra");
    s.settle();
    assert_eq!(s.items(), ["notes.md:1"]);
    s.key(KeyCode::Esc, M::NONE);
    assert!(s.app.palette().is_none() && !s.app.searching());
}

#[test]
fn without_the_background_threads_search_says_so() {
    let mut app = App::new(Config::default(), Clipboard::internal());
    app.handle(Event::Key(KeyEvent::new(KeyCode::Char('p'), M::CONTROL)));
    assert!(app.palette().is_none() && !app.status().is_empty());
}
