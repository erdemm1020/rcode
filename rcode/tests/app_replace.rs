//! Replacing through the whole project, with a preview.
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers as M};
use ratatui::{Terminal, backend::TestBackend};
use rcode::action::Action;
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
    let dir = std::env::temp_dir().join(format!("rcode-replace-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("src/main.rs"), "fn main() {\n    helper(helper);\n}\n").unwrap();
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

    /// Searches for "helper" and types what replaces it.
    fn replacing(&mut self, with: &str) {
        self.app.dispatch(Action::SearchProject);
        self.typed("helper");
        self.settle();
        self.key(KeyCode::Char('r'), M::CONTROL);
        self.typed(with);
    }

    /// The text of an open document.
    fn text(&mut self, file: &str) -> Option<String> {
        let path = self.dir.join(file);
        let id = self.app.workspace().find(&path)?;
        Some(self.app.workspace().document(id).text())
    }

    fn screen(&mut self) -> String {
        let mut terminal = Terminal::new(TestBackend::new(100, 20)).unwrap();
        terminal.draw(|f| rcode::ui::draw(f, &mut self.app)).unwrap();
        let buffer = terminal.backend().buffer().clone();
        (0..20)
            .map(|y| (0..100).map(|x| buffer[(x, y)].symbol()).collect::<String>() + "\n")
            .collect()
    }
}

#[test]
fn the_preview_shows_each_line_as_it_will_be() {
    let mut s = start("preview");
    s.replacing("aide");
    let screen = s.screen();
    assert!(screen.contains("Remplacer par"), "{screen}");
    assert!(screen.contains("pub fn helperaide() {}"), "old then new:\n{screen}");
    assert!(s.text("src/helper.rs").is_none(), "nothing touched yet");
}

#[test]
fn everything_found_is_replaced_without_writing() {
    let mut s = start("all");
    s.replacing("aide");
    s.key(KeyCode::Enter, M::ALT);
    assert!(s.app.palette().is_none(), "{}", s.app.status());
    assert_eq!(s.text("src/main.rs").unwrap(), "fn main() {\n    aide(aide);\n}\n");
    assert_eq!(s.text("src/helper.rs").unwrap(), "pub fn aide() {}\n");
    assert_eq!(s.text("notes.md").unwrap(), "aide notes\n");
    assert_eq!(fs::read_to_string(s.dir.join("notes.md")).unwrap(), "Helper notes\n");
    assert!(s.app.status().contains("4 remplacement(s) dans 3 fichier(s)"), "{}", s.app.status());
    // One step undoes a whole file.
    let main = s.app.workspace().find(&s.dir.join("src/main.rs")).unwrap();
    s.app.open_args(&[FileArg { path: s.dir.join("src/main.rs"), line: None, column: None }]);
    assert_eq!(s.app.view().doc, main);
    s.app.dispatch(Action::Undo);
    assert_eq!(s.app.doc().text(), "fn main() {\n    helper(helper);\n}\n");
}

#[test]
fn a_line_can_be_left_out() {
    let mut s = start("out");
    s.replacing("aide");
    let palette = s.app.palette().unwrap();
    let notes =
        palette.matches.iter().position(|&i| palette.items[i].label.starts_with("notes")).unwrap();
    for _ in 0..notes {
        s.key(KeyCode::Down, M::NONE);
    }
    s.key(KeyCode::Delete, M::NONE);
    s.key(KeyCode::Enter, M::ALT);
    assert!(s.text("notes.md").is_none());
    assert_eq!(s.text("src/helper.rs").unwrap(), "pub fn aide() {}\n");
}

#[test]
fn the_case_asked_for_is_kept() {
    let mut s = start("case");
    s.replacing("aide");
    s.key(KeyCode::Char('t'), M::CONTROL);
    s.settle();
    s.key(KeyCode::Enter, M::ALT);
    assert!(s.text("notes.md").is_none(), "Helper has a capital");
    assert_eq!(s.text("src/helper.rs").unwrap(), "pub fn aide() {}\n");
}

#[test]
fn the_search_field_can_be_reached_again() {
    let mut s = start("fields");
    s.replacing("aide");
    s.key(KeyCode::Tab, M::NONE);
    s.typed("(");
    s.settle();
    s.key(KeyCode::Enter, M::ALT);
    assert_eq!(s.text("src/main.rs").unwrap(), "fn main() {\n    aidehelper);\n}\n");
}
