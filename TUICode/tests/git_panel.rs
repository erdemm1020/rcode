//! Indexing and committing from the Git window, on a real repository.
#[path = "support/repo.rs"]
mod repo;

use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers as M};
use ratatui::{Terminal, backend::TestBackend};
use rcode::action::Action;
use rcode::app::{App, Message};
use rcode::cli::FileArg;
use rcode::clipboard::Clipboard;
use rcode::config::Config;
use std::process::Command;
use std::sync::mpsc::{Receiver, channel};
use std::{fs, path::Path, path::PathBuf, time::Duration, time::Instant};

struct Setup {
    app: App,
    messages: Receiver<Message>,
    dir: PathBuf,
}

/// Commits made by the editor must not depend on the user's own settings.
fn isolate(dir: &Path) {
    let hooks = dir.join(".git/no-hooks");
    fs::create_dir_all(&hooks).unwrap();
    for (key, value) in [
        ("user.name", "t"),
        ("user.email", "t@example.invalid"),
        ("commit.gpgsign", "false"),
        ("core.hooksPath", hooks.to_str().unwrap()),
    ] {
        repo::git(dir, &["config", key, value]);
    }
}

fn open(dir: PathBuf) -> Setup {
    let mut app = App::new(Config::default(), Clipboard::internal());
    let (sender, messages) = channel();
    app.attach(sender);
    app.open_args(&[FileArg { path: dir.clone(), line: None, column: None }]);
    let mut s = Setup { app, messages, dir };
    s.settle();
    s
}

fn start(name: &str) -> Setup {
    let dir = repo::repository(&format!("panel-{name}"));
    isolate(&dir);
    repo::write(&dir, "a.txt", "one\nchanged\n");
    repo::write(&dir, "new.txt", "fresh\n");
    let mut s = open(dir);
    s.app.dispatch(Action::GitPanel);
    s.settle();
    s
}

impl Setup {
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

    fn key(&mut self, code: KeyCode) {
        self.app.handle(Event::Key(KeyEvent::new(code, M::NONE)));
        self.settle();
    }

    fn typed(&mut self, s: &str) {
        s.chars().for_each(|c| self.key(KeyCode::Char(c)));
    }

    /// `staged` and the path of each row.
    fn rows(&self) -> Vec<(bool, String)> {
        let panel = self.app.git_panel().expect("the Git window");
        panel.rows.iter().map(|r| (r.staged, r.path.clone())).collect()
    }

    fn select(&mut self, path: &str) {
        let row = self.rows().iter().position(|r| r.1 == path).unwrap();
        self.app.dispatch(Action::GitRow(row));
    }

    fn git(&self, args: &[&str]) -> String {
        let out = Command::new("git").arg("-C").arg(&self.dir).args(args).output().unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    fn screen(&mut self) -> String {
        let mut terminal = Terminal::new(TestBackend::new(100, 24)).unwrap();
        terminal.draw(|f| rcode::ui::draw(f, &mut self.app)).unwrap();
        let buffer = terminal.backend().buffer().clone();
        (0..24)
            .map(|y| (0..100).map(|x| buffer[(x, y)].symbol()).collect::<String>() + "\n")
            .collect()
    }
}

#[test]
fn the_window_lists_what_changed() {
    let mut s = start("list");
    assert_eq!(s.rows(), [(false, "a.txt".into()), (false, "new.txt".into())]);
    let screen = s.screen();
    for wanted in ["Git", "Non indexés", "a.txt", "new.txt", "indexer", "commit"] {
        assert!(screen.contains(wanted), "{wanted}\n{screen}");
    }
    s.key(KeyCode::Char('q'));
    assert!(s.app.git_panel().is_none());
}

#[test]
fn space_stages_and_unstages() {
    let mut s = start("stage");
    s.select("new.txt");
    s.key(KeyCode::Char(' '));
    assert_eq!(s.git(&["diff", "--cached", "--name-only"]), "new.txt\n");
    assert_eq!(s.rows(), [(true, "new.txt".into()), (false, "a.txt".into())]);
    s.select("new.txt");
    s.key(KeyCode::Char(' '));
    assert_eq!(s.git(&["diff", "--cached", "--name-only"]), "");
}

#[test]
fn what_is_indexed_gets_committed() {
    let mut s = start("commit");
    s.key(KeyCode::Char('a'));
    s.key(KeyCode::Char('c'));
    s.typed("second commit q");
    s.key(KeyCode::Enter);
    assert_eq!(s.git(&["log", "-1", "--format=%s"]), "second commit q\n", "{}", s.app.status());
    assert!(s.rows().is_empty());
    assert!(s.app.status().contains("Commit"), "{}", s.app.status());
}

#[test]
fn nothing_is_committed_without_something_indexed_and_a_message() {
    let mut s = start("empty");
    s.key(KeyCode::Char('c'));
    assert!(s.app.git_panel().unwrap().message.is_none(), "nothing indexed");
    s.key(KeyCode::Char('a'));
    s.key(KeyCode::Char('c'));
    s.key(KeyCode::Enter);
    assert!(s.app.git_panel().unwrap().message.is_some(), "an empty message waits");
    s.key(KeyCode::Esc);
    assert!(s.app.git_panel().unwrap().message.is_none());
    assert_eq!(s.git(&["log", "--format=%s"]), "first\n");
}

#[test]
fn a_failed_commit_says_why_and_keeps_the_message() {
    let mut s = start("hook");
    repo::git(&s.dir, &["config", "user.name", ""]);
    s.key(KeyCode::Char('a'));
    s.key(KeyCode::Char('c'));
    s.typed("refused");
    s.key(KeyCode::Enter);
    assert!(s.app.status().contains("Commit impossible"), "{}", s.app.status());
    assert_eq!(s.app.git_panel().unwrap().message.as_ref().unwrap().text, "refused");
}

#[test]
fn enter_shows_the_difference() {
    let mut s = start("diff");
    s.select("a.txt");
    s.key(KeyCode::Enter);
    assert!(s.app.git_panel().is_none());
    assert!(s.app.doc().text().contains("+changed"), "{}", s.app.doc().text());
}

#[test]
fn a_file_can_be_unindexed_before_the_first_commit() {
    let dir = repo::folder("panel-unborn");
    repo::git(&dir, &["init", "-q"]);
    isolate(&dir);
    repo::write(&dir, "x.txt", "x\n");
    let mut s = open(dir);
    s.app.dispatch(Action::GitPanel);
    s.settle();
    s.key(KeyCode::Char(' '));
    assert_eq!(s.rows(), [(true, "x.txt".into())]);
    s.key(KeyCode::Char(' '));
    assert_eq!(s.rows(), [(false, "x.txt".into())], "{}", s.app.status());
    assert!(s.dir.join("x.txt").exists());
}

#[test]
fn outside_a_repository_there_is_no_window() {
    let mut s = open(repo::folder("panel-none"));
    s.app.dispatch(Action::GitPanel);
    assert!(s.app.git_panel().is_none());
    assert!(s.app.status().contains("Git"), "{}", s.app.status());
}

#[test]
fn indexing_everything_leaves_conflicts_alone() {
    let dir = repo::repository("panel-conflict");
    isolate(&dir);
    repo::git(&dir, &["checkout", "-q", "-b", "other"]);
    repo::write(&dir, "a.txt", "theirs\n");
    repo::git(&dir, &["commit", "-qam", "theirs"]);
    repo::git(&dir, &["checkout", "-q", "-"]);
    repo::write(&dir, "a.txt", "ours\n");
    repo::git(&dir, &["commit", "-qam", "ours"]);
    // The merge stops on the conflict: its failure is the point.
    let merge = Command::new("git").arg("-C").arg(&dir).args(["merge", "other"]).output();
    assert!(!merge.unwrap().status.success());
    repo::write(&dir, "new.txt", "fresh\n");
    let mut s = open(dir);
    s.app.dispatch(Action::GitPanel);
    s.settle();
    s.key(KeyCode::Char('a'));
    assert_eq!(s.rows(), [(true, "new.txt".into()), (false, "a.txt".into())]);
    assert!(s.app.status().contains("conflit"), "{}", s.app.status());
}
