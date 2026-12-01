//! Git in the editor, on a real repository.
#[path = "support/repo.rs"]
mod repo;

use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers as M};
use ratatui::{Terminal, backend::TestBackend, buffer::Buffer};
use rcode::app::{App, Message};
use rcode::cli::FileArg;
use rcode::clipboard::Clipboard;
use rcode::config::Config;
use rcode::git::{Change, FileState};
use rcode::ui;
use std::sync::mpsc::{Receiver, channel};
use std::{path::Path, path::PathBuf, time::Duration, time::Instant};

struct Setup {
    app: App,
    messages: Receiver<Message>,
    dir: PathBuf,
}

fn start(name: &str, config: Config, prepare: impl Fn(&Path)) -> Setup {
    let dir = repo::repository(&format!("app-{name}"));
    prepare(&dir);
    let mut app = App::new(config, Clipboard::internal());
    let (sender, messages) = channel();
    app.attach(sender);
    let args = [dir.clone(), dir.join("a.txt")];
    app.open_args(&args.map(|path| FileArg { path, line: None, column: None }));
    let mut s = Setup { app, messages, dir };
    s.settle();
    s
}

impl Setup {
    /// Waits for every answer from Git.
    #[track_caller]
    fn settle(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while self.app.git_busy() {
            assert!(Instant::now() < deadline, "git never answered");
            if let Ok(message) = self.messages.recv_timeout(Duration::from_millis(20)) {
                self.app.receive(message);
            }
        }
    }

    fn key(&mut self, code: KeyCode, mods: M) {
        self.app.handle(Event::Key(KeyEvent::new(code, mods)));
    }

    fn typed(&mut self, s: &str) {
        s.chars().for_each(|c| self.key(KeyCode::Char(c), M::NONE));
    }

    fn command(&mut self, name: &str) {
        self.key(KeyCode::F(1), M::NONE);
        self.typed(name);
        self.key(KeyCode::Enter, M::NONE);
        self.settle();
    }

    fn marks(&self) -> Vec<(usize, Change)> {
        self.app.git_marks(self.app.view().doc).to_vec()
    }

    fn draw(&mut self) -> Buffer {
        let mut terminal = Terminal::new(TestBackend::new(90, 14)).unwrap();
        terminal.draw(|f| ui::draw(f, &mut self.app)).unwrap();
        terminal.backend().buffer().clone()
    }

    fn screen(&mut self) -> Vec<String> {
        let buffer = self.draw();
        (0..14).map(|y| (0..90).map(|x| buffer[(x, y)].symbol()).collect()).collect()
    }
}

#[test]
fn the_branch_and_unsaved_changes_are_shown() {
    let mut s = start("marks", Config::default(), |_| {});
    assert_eq!(s.app.branch(), Some("main"));
    assert!(s.marks().is_empty());
    assert!(s.screen()[13].contains("main"));
    s.typed("new\n");
    s.key(KeyCode::Enter, M::NONE);
    s.settle();
    assert!(!s.marks().is_empty(), "before saving");
    let buffer = s.draw();
    // The mark is the first cell of the gutter, right of the explorer.
    assert_eq!(buffer[(31, 1)].symbol(), "▎");
    assert_eq!(Some(buffer[(31, 1)].fg), s.app.theme().git_added.fg);
    for _ in 0..3 {
        s.key(KeyCode::Char('z'), M::CONTROL);
    }
    s.settle();
    assert!(s.marks().is_empty(), "{:?}", s.marks());
}

#[test]
fn changed_files_are_coloured_in_the_explorer() {
    let mut s = start("tree", Config::default(), |dir| {
        repo::write(dir, "src/b.txt", "changed\n");
        repo::write(dir, "fresh.txt", "");
    });
    let state = |s: &Setup, file: &str| s.app.file_state(&s.dir.join(file));
    assert_eq!(state(&s, "src/b.txt"), Some(FileState::Modified));
    assert_eq!(state(&s, "fresh.txt"), Some(FileState::Untracked));
    assert_eq!(state(&s, "a.txt"), None);
    let screen = s.screen();
    assert!(screen.iter().any(|l| l.contains("fresh.txt") && l.contains(" U")), "{screen:#?}");
}

#[test]
fn saving_and_committing_elsewhere_update_the_marks() {
    let mut s = start("commit", Config::default(), |_| {});
    s.typed("X");
    s.key(KeyCode::Char('s'), M::CONTROL);
    s.settle();
    assert_eq!(s.marks(), [(0, Change::Modified)]);
    assert_eq!(s.app.file_state(&s.dir.join("a.txt")), Some(FileState::Modified));
    repo::git(&s.dir, &["commit", "-qam", "second"]);
    repo::git(&s.dir, &["switch", "-qc", "feature"]);
    for _ in 0..3 {
        s.app.tick();
    }
    s.settle();
    assert_eq!(s.app.branch(), Some("feature"));
    assert!(s.marks().is_empty());
}

#[test]
fn checking_out_another_version_reloads_the_file() {
    let mut s = start("checkout", Config::default(), |dir| {
        repo::write(dir, "a.txt", "dirty\n");
    });
    assert!(!s.marks().is_empty());
    repo::git(&s.dir, &["checkout", "-q", "--", "a.txt"]);
    s.app.tick();
    assert_eq!(s.app.doc().text(), "one\ntwo\nthree\nfour\n");
    s.settle();
    assert!(s.marks().is_empty());
}

#[test]
fn the_diff_of_a_file_opens_read_only() {
    let mut s = start("diff", Config::default(), |dir| {
        repo::write(dir, "a.txt", "one\nTWO\nthree\nfour\n");
    });
    s.key(KeyCode::Char('g'), M::CONTROL);
    s.settle();
    let text = s.app.doc().text();
    assert!(text.contains("-two\n+TWO"), "{text}");
    s.typed("zz");
    s.key(KeyCode::Backspace, M::NONE);
    s.app.handle(Event::Paste("zz".into()));
    assert_eq!(s.app.doc().text(), text);
    assert!(!s.app.doc().is_modified() && !s.app.status().is_empty());
    let screen = s.screen();
    assert!(screen[0].contains("diff : a.txt"), "{}", screen[0]);
    let (y, line) = screen.iter().enumerate().find(|(_, l)| l.contains("+TWO")).unwrap();
    let x = line.chars().position(|c| c == '+').unwrap() as u16;
    assert_eq!(Some(s.draw()[(x, y as u16)].fg), s.app.theme().git_added.fg);
    // Asking again reuses the tab.
    let tabs = s.app.tab_count();
    s.key(KeyCode::F(6), M::NONE);
    s.command("diff du fichier");
    assert_eq!(s.app.tab_count(), tabs);
}

#[test]
fn the_diff_of_the_project_and_navigation_between_changes() {
    let mut s = start("project", Config::default(), |dir| {
        repo::write(dir, "a.txt", "ONE\ntwo\nthree\nFOUR\n");
        repo::write(dir, "src/b.txt", "B\n");
    });
    s.key(KeyCode::Down, M::ALT);
    assert_eq!(s.app.doc().line_col(s.app.doc().cursor()).0, 3);
    s.key(KeyCode::Down, M::ALT);
    assert_eq!(s.app.doc().line_col(s.app.doc().cursor()).0, 0, "wraps around");
    s.key(KeyCode::Up, M::ALT);
    assert_eq!(s.app.doc().line_col(s.app.doc().cursor()).0, 3);
    s.command("diff du projet");
    let text = s.app.doc().text();
    assert!(text.contains("+FOUR") && text.contains("src/b.txt"), "{text}");
}

#[test]
fn git_can_be_turned_off() {
    let mut config = Config::default();
    config.git.enabled = false;
    let mut s = start("off", config, |dir| repo::write(dir, "a.txt", "dirty\n"));
    assert_eq!(s.app.branch(), None);
    assert!(s.marks().is_empty());
    s.key(KeyCode::Char('g'), M::CONTROL);
    assert!(!s.app.status().is_empty());
}
