//! Language server features, against a fake server.
#[path = "support/fake_lsp.rs"]
mod fake_lsp;

use fake_lsp::{Options, Shared};
use ratatui::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers as M, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::{Terminal, backend::TestBackend, buffer::Buffer, style::Modifier};
use rcode::app::{App, Message};
use rcode::cli::FileArg;
use rcode::clipboard::Clipboard;
use rcode::config::Config;
use rcode::lsp::uri::path_to_uri;
use rcode::ui;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::{fs, io, path::PathBuf, time::Duration, time::Instant};

struct Setup {
    app: App,
    messages: Receiver<Message>,
    log: Shared,
    file: PathBuf,
    other: PathBuf,
}

fn folder() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("rcode-lsp-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    rcode::workspace::identity(&dir)
}

fn start_with(content: &str, mut options: Options, mut config: Config) -> Setup {
    // The tests run inside a repository: its branch would take room in the
    // status line, sooner or later.
    config.git.enabled = false;
    let dir = folder();
    let (file, other) = (dir.join("main.py"), dir.join("other.py"));
    fs::write(&file, content).unwrap();
    fs::write(&other, "# other\ndef name():\n    name\n").unwrap();
    options.other = Some(other.clone());
    let (connect, log) = fake_lsp::connector(options);
    let mut app = App::new(config, Clipboard::internal());
    let (sender, messages) = channel();
    app.set_connector(connect);
    app.attach(sender);
    app.open_args(&[FileArg { path: file.clone(), line: None, column: None }]);
    Setup { app, messages, log, file, other }
}

fn start(content: &str) -> Setup {
    let mut s = start_with(content, Options::default(), Config::default());
    s.synced();
    s
}

impl Setup {
    /// Handles messages until `done` is true.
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

    /// Waits until the server holds exactly the editor's text.
    #[track_caller]
    fn synced(&mut self) {
        let uri = path_to_uri(&self.file);
        self.wait("documents in sync", move |app, log| {
            log.documents.get(&uri).is_some_and(|text| {
                app.doc().path().is_none_or(|p| path_to_uri(p) != uri) || *text == app.doc().text()
            })
        });
    }

    /// Lets pending messages arrive.
    fn drain(&mut self) {
        while let Ok(message) = self.messages.recv_timeout(Duration::from_millis(150)) {
            self.app.receive(message);
        }
    }

    fn key(&mut self, code: KeyCode, mods: M) {
        self.app.handle(Event::Key(KeyEvent::new(code, mods)));
    }

    fn press(&mut self, code: KeyCode) {
        self.key(code, M::NONE);
    }

    fn typed(&mut self, s: &str) {
        s.chars().for_each(|c| self.press(KeyCode::Char(c)));
    }

    fn draw(&mut self) -> Buffer {
        let mut terminal = Terminal::new(TestBackend::new(70, 14)).unwrap();
        terminal.draw(|f| ui::draw(f, &mut self.app)).unwrap();
        terminal.backend().buffer().clone()
    }

    fn screen(&mut self) -> Vec<String> {
        let buffer = self.draw();
        (0..14).map(|y| (0..70).map(|x| buffer[(x, y)].symbol()).collect()).collect()
    }

    fn labels(&self) -> Vec<String> {
        self.app.completion().map_or(Vec::new(), |c| c.labels())
    }

    fn items(&self) -> Vec<String> {
        let palette = self.app.palette().expect("a list is open");
        palette.matches.iter().map(|&i| palette.items[i].label.clone()).collect()
    }

    fn name(&self) -> String {
        self.app.doc().path().unwrap().file_name().unwrap().to_string_lossy().into()
    }
}

#[test]
fn the_server_follows_every_edit() {
    let mut s = start("é = '😀'\r\nx = 1\r\n");
    s.app.doc_goto(1, 8);
    s.typed("ü");
    s.app.handle(Event::Paste("a\nb\nc".into()));
    s.synced();
    s.key(KeyCode::Char('a'), M::CONTROL);
    s.key(KeyCode::Tab, M::NONE);
    s.synced();
    s.key(KeyCode::Char('z'), M::CONTROL);
    s.key(KeyCode::Backspace, M::NONE);
    s.synced();
    // Too many changes to list: the whole text is sent.
    s.app.handle(Event::Paste("y\n".repeat(700)));
    s.key(KeyCode::Char('a'), M::CONTROL);
    s.key(KeyCode::Tab, M::NONE);
    s.synced();
    let log = s.log.lock().unwrap();
    assert_eq!(log.started, 1);
    assert!(log.methods.contains(&"reply".to_string()), "server requests get an answer");
    let count = |m: &str| log.methods.iter().filter(|x| *x == m).count();
    assert_eq!(count("textDocument/didOpen"), 1);
}

#[test]
fn utf8_positions_are_used_when_the_server_chooses_them() {
    let options = Options { utf8: true, ..Options::default() };
    let mut s = start_with("é😀 = 1\n", options, Config::default());
    s.synced();
    s.app.doc_goto(1, 3);
    s.typed("ü");
    s.app.handle(Event::Paste("BAD".into()));
    s.synced();
    s.wait("diagnostic", |app, _| !app.diagnostics().is_empty());
    let found = s.app.diagnostics();
    assert_eq!(
        &s.app.doc().text().chars().collect::<Vec<_>>()[found[0].range.clone()],
        ['B', 'A', 'D']
    );
}

#[test]
fn saving_and_closing_are_announced() {
    let mut s = start("a = 1\n");
    s.typed("b");
    s.key(KeyCode::Char('s'), M::CONTROL);
    s.wait("didSave", |_, log| log.methods.iter().any(|m| m == "textDocument/didSave"));
    s.key(KeyCode::Char('w'), M::CONTROL);
    s.wait("didClose", |_, log| log.documents.is_empty());
}

#[test]
fn diagnostics_are_underlined_counted_and_explained() {
    let mut s = start("ok\nx = BAD\nWARN\n");
    s.wait("diagnostics", |app, _| app.diagnostics().len() == 2);
    let screen = s.screen();
    assert!(screen[13].contains("✗ 1") && screen[13].contains("▲ 1"), "{}", screen[13]);
    let buffer = s.draw();
    let x = screen[2].chars().position(|c| c == 'B').unwrap() as u16;
    assert!(buffer[(x, 2)].modifier.contains(Modifier::UNDERLINED));
    assert_eq!(Some(buffer[(x, 2)].fg), s.app.theme().error.fg);
    assert!(!buffer[(x - 2, 2)].modifier.contains(Modifier::UNDERLINED));
    s.key(KeyCode::F(9), M::NONE);
    assert_eq!(s.app.doc().line_col(s.app.doc().cursor()), (1, 4));
    assert!(s.screen()[13].contains("mauvais code"));
    s.key(KeyCode::F(9), M::NONE);
    assert!(s.screen()[13].contains("attention"));
    s.key(KeyCode::F(9), M::SHIFT);
    assert_eq!(s.app.doc().line_col(s.app.doc().cursor()), (1, 4));
}

#[test]
fn completion_appears_while_typing_and_applies_extra_edits() {
    let mut s = start("\n");
    s.typed("p");
    s.wait("popup", |app, _| app.completion().is_some());
    assert_eq!(s.labels(), ["print", "private"]);
    s.typed("ri");
    s.press(KeyCode::Down);
    s.press(KeyCode::Up);
    assert_eq!(s.app.completion().unwrap().selected, 0);
    let screen = s.screen();
    assert!(screen.iter().any(|l| l.contains("print") && l.contains("fake")), "{screen:#?}");
    s.press(KeyCode::Enter);
    assert!(s.app.completion().is_none());
    assert_eq!(s.app.doc().text(), "print\n");
    s.wait("import", |app, _| app.doc().text() == "import print\nprint\n");
    assert_eq!(s.app.doc().line_col(s.app.doc().cursor()), (1, 5));
    s.synced();
}

#[test]
fn completion_closes_when_it_no_longer_applies() {
    let mut s = start("\n");
    s.typed("p");
    s.wait("popup", |app, _| app.completion().is_some());
    s.press(KeyCode::Esc);
    assert!(s.app.completion().is_none());
    assert_eq!(s.app.doc().text(), "p\n");
    s.key(KeyCode::Char(' '), M::CONTROL);
    s.wait("popup again", |app, _| app.completion().is_some());
    s.typed(" ");
    assert!(s.app.completion().is_none(), "a space ends the word");
    s.typed("zz");
    s.drain();
    s.typed("q");
    assert!(s.app.completion().is_none(), "nothing matches zzq");
    s.typed(" obj.");
    s.wait("trigger character", |app, _| app.completion().is_some());
    assert_eq!(s.labels().len(), 3);
    s.press(KeyCode::Left);
    assert!(s.app.completion().is_none());
}

#[test]
fn a_late_completion_for_old_text_is_dropped() {
    let options = Options { delay: Some("textDocument/completion"), ..Options::default() };
    let mut s = start_with("\n", options, Config::default());
    s.synced();
    s.typed("p");
    s.wait("request", |_, log| log.methods.iter().any(|m| m == "textDocument/completion"));
    s.press(KeyCode::Enter);
    s.drain();
    assert!(s.app.completion().is_none());
}

#[test]
fn clicking_a_completion_accepts_it_and_auto_popup_can_be_disabled() {
    let mut config = Config::default();
    config.lsp.auto_complete = false;
    let mut s = start_with("\n", Options::default(), config);
    s.synced();
    s.typed("pr");
    s.drain();
    assert!(s.app.completion().is_none());
    s.key(KeyCode::Char(' '), M::CONTROL);
    s.wait("popup", |app, _| app.completion().is_some());
    let screen = s.screen();
    let (y, line) = screen.iter().enumerate().find(|(_, l)| l.contains("private")).unwrap();
    let x = line.chars().position(|c| c == 'v').unwrap() as u16;
    s.app.handle(Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: x,
        row: y as u16,
        modifiers: M::NONE,
    }));
    assert_eq!(s.app.doc().text(), "private\n");
}

#[test]
fn definition_jumps_there_and_back() {
    let mut s = start("name()\n");
    s.key(KeyCode::F(12), M::NONE);
    s.wait("jump", |app, _| app.doc().path().is_some_and(|p| p.ends_with("other.py")));
    assert_eq!(s.app.doc().line_col(s.app.doc().cursor()), (1, 4));
    s.key(KeyCode::Char('t'), M::CONTROL);
    assert_eq!((s.name().as_str(), s.app.doc().cursor()), ("main.py", 0));
}

#[test]
fn ctrl_click_goes_to_the_definition() {
    let mut s = start("x\nname()\n");
    s.screen();
    s.app.handle(Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 7,
        row: 2,
        modifiers: M::CONTROL,
    }));
    s.wait("jump", |app, _| app.doc().path().is_some_and(|p| p.ends_with("other.py")));
}

#[test]
fn references_are_listed_and_selectable() {
    let mut s = start("name = 1\nprint(name)\n");
    s.key(KeyCode::F(12), M::SHIFT);
    s.wait("list", |app, _| app.palette().is_some());
    let items = s.items();
    assert_eq!(items.len(), 4, "{items:?}");
    assert!(items[0].ends_with("main.py:1") && items[3].ends_with("other.py:3"), "{items:?}");
    assert!(s.screen().iter().any(|l| l.contains("print(name)")), "line previews");
    s.press(KeyCode::Down);
    s.press(KeyCode::Enter);
    assert_eq!(s.app.doc().line_col(s.app.doc().cursor()), (1, 6));
}

#[test]
fn renaming_changes_every_file_without_writing_them() {
    let mut s = start("name = 1\nname += name\n");
    s.press(KeyCode::F(2));
    assert_eq!(s.app.prompt().unwrap().fields[0].text, "name");
    for _ in 0..4 {
        s.press(KeyCode::Backspace);
    }
    s.typed("total");
    s.press(KeyCode::Enter);
    s.wait("edits", |app, _| app.doc().text().starts_with("total"));
    assert_eq!(s.app.doc().text(), "total = 1\ntotal += total\n");
    assert!(s.app.status().contains("5 changement(s) dans 2 fichier(s)"), "{}", s.app.status());
    assert_eq!(s.app.tab_count(), 2, "the other file is opened");
    assert_eq!(s.name(), "main.py");
    assert!(fs::read_to_string(&s.other).unwrap().contains("def name"), "not saved yet");
    s.synced();
    s.press(KeyCode::F(1));
    s.typed("tout enregistrer");
    s.press(KeyCode::Enter);
    assert!(fs::read_to_string(&s.other).unwrap().contains("def total"));
    assert!(fs::read_to_string(&s.file).unwrap().starts_with("total"));
    s.key(KeyCode::Char('z'), M::CONTROL);
    assert_eq!(s.app.doc().text(), "name = 1\nname += name\n", "one undo step");
}

#[test]
fn a_rename_is_abandoned_when_the_text_changed_meanwhile() {
    let options = Options { delay: Some("textDocument/rename"), ..Options::default() };
    let mut s = start_with("name\n", options, Config::default());
    s.synced();
    s.press(KeyCode::F(2));
    s.typed("2");
    s.press(KeyCode::Enter);
    s.wait("request", |_, log| log.methods.iter().any(|m| m == "textDocument/rename"));
    s.typed("# ");
    s.wait("refusal", |app, _| app.status().contains("modifié"));
    assert_eq!(s.app.doc().text(), "# name\n");
    assert_eq!(s.app.tab_count(), 1);
}

#[test]
fn a_missing_server_is_reported_once_and_editing_goes_on() {
    let dir = folder();
    let file = dir.join("a.py");
    fs::write(&file, "x\n").unwrap();
    let mut app = App::new(Config::default(), Clipboard::internal());
    let (sender, _messages) = channel();
    app.set_connector(Box::new(|_, _| Err(io::ErrorKind::NotFound.into())));
    app.attach(sender);
    app.open_args(&[FileArg { path: file, line: None, column: None }]);
    assert!(app.status().contains("pyright-langserver"), "{}", app.status());
    for c in ['a', 'b'] {
        app.handle(Event::Key(KeyEvent::new(KeyCode::Char(c), M::NONE)));
        assert_eq!(app.status(), "");
    }
    app.handle(Event::Key(KeyEvent::new(KeyCode::F(12), M::NONE)));
    assert!(!app.status().is_empty());
    assert_eq!(app.doc().text(), "abx\n");
}

#[test]
fn a_server_that_dies_is_reported_and_can_be_restarted() {
    let options = Options { die_on: Some("textDocument/definition"), ..Options::default() };
    let mut s = start_with("BAD\n", options, Config::default());
    s.synced();
    s.wait("diagnostics", |app, _| app.diagnostics().len() == 1);
    s.key(KeyCode::F(12), M::NONE);
    s.wait("report", |app, _| app.status().contains("arrêté"));
    assert!(s.app.diagnostics().is_empty());
    s.typed("a");
    assert_eq!(s.log.lock().unwrap().started, 1, "no restart loop");
    s.press(KeyCode::F(1));
    s.typed("redémarrer");
    s.press(KeyCode::Enter);
    s.synced();
    assert_eq!(s.log.lock().unwrap().started, 2);
}

#[test]
fn servers_can_be_turned_off() {
    let mut config = Config::default();
    config.lsp.enabled = false;
    let mut s = start_with("x\n", Options::default(), config);
    s.drain();
    assert_eq!(s.log.lock().unwrap().started, 0);
}

impl Setup {
    /// Moves the pointer to `column` of the text starting with `needle` on screen.
    fn point(&mut self, needle: &str, column: usize, mods: M) -> (u16, u16) {
        let screen = self.screen();
        let (x, y) = screen
            .iter()
            .enumerate()
            .skip(1)
            .find_map(|(y, line)| {
                let at = line.find(needle)?;
                Some(((line[..at].chars().count() + column) as u16, y as u16))
            })
            .unwrap_or_else(|| panic!("{needle:?} not on screen: {screen:#?}"));
        self.mouse(MouseEventKind::Moved, (x, y), mods);
        (x, y)
    }

    fn mouse(&mut self, kind: MouseEventKind, (column, row): (u16, u16), modifiers: M) {
        self.app.handle(Event::Mouse(MouseEvent { kind, column, row, modifiers }));
    }

    fn underlined(&mut self) -> String {
        let buffer = self.draw();
        buffer
            .content
            .iter()
            .filter(|c| c.modifier.contains(Modifier::UNDERLINED))
            .map(|c| c.symbol())
            .collect()
    }

    fn asked(&self) -> usize {
        let log = self.log.lock().unwrap();
        log.methods.iter().filter(|m| *m == "textDocument/definition").count()
    }
}

#[test]
fn holding_ctrl_over_a_name_underlines_it() {
    let mut s = start("x\nname(1)\n");
    assert_eq!(s.underlined(), "");
    s.point("name(", 1, M::CONTROL);
    s.wait("link", |app, _| app.link().is_some());
    assert_eq!(s.underlined(), "name");
    // Moving inside the same word asks nothing more.
    s.point("name(", 3, M::CONTROL);
    s.drain();
    assert_eq!((s.asked(), s.underlined().as_str()), (1, "name"));
    // Without the key, or elsewhere, the underline goes away.
    s.point("name(", 1, M::NONE);
    assert_eq!(s.underlined(), "");
    s.point("name(", 1, M::ALT);
    s.wait("link", |app, _| app.link().is_some());
    s.point("name(", 4, M::CONTROL);
    assert_eq!(s.underlined(), "");
    s.point("name(", 1, M::CONTROL);
    s.wait("link", |app, _| app.link().is_some());
    s.press(KeyCode::Right);
    assert_eq!(s.underlined(), "");
    assert_eq!(s.app.status(), "");
}

#[test]
fn what_has_no_definition_is_not_underlined() {
    let options = Options { nowhere: true, ..Options::default() };
    let mut s = start_with("nothing\n", options, Config::default());
    s.synced();
    s.wait("ready", |_, log| !log.documents.is_empty());
    s.point("nothing", 0, M::CONTROL);
    s.wait("question", |_, log| log.methods.iter().any(|m| m == "textDocument/definition"));
    s.drain();
    assert_eq!((s.underlined().as_str(), s.app.status()), ("", ""));
}

#[test]
fn pointing_without_a_server_says_nothing() {
    let mut config = Config::default();
    config.lsp.enabled = false;
    let mut s = start_with("name\n", Options::default(), config);
    s.point("name", 0, M::CONTROL);
    assert_eq!((s.underlined().as_str(), s.app.status()), ("", ""));
}

#[test]
fn ctrl_click_on_a_link_follows_it() {
    let mut s = start("x\nname()\n");
    let at = s.point("name(", 1, M::CONTROL);
    s.wait("link", |app, _| app.link().is_some());
    s.mouse(MouseEventKind::Down(MouseButton::Left), at, M::CONTROL);
    s.mouse(MouseEventKind::Up(MouseButton::Left), at, M::CONTROL);
    s.wait("jump", |app, _| app.doc().path().is_some_and(|p| p.ends_with("other.py")));
    assert_eq!(s.underlined(), "");
}

#[test]
fn asking_for_the_definition_of_a_definition_lists_the_references() {
    let mut s = start("name()\n");
    s.key(KeyCode::F(12), M::NONE);
    s.wait("jump", |app, _| app.doc().path().is_some_and(|p| p.ends_with("other.py")));
    s.synced();
    let at = s.point("def name", 5, M::CONTROL);
    s.mouse(MouseEventKind::Down(MouseButton::Left), at, M::CONTROL);
    s.wait("references", |app, _| app.palette().is_some());
    let items = s.items();
    assert!(items.iter().any(|i| i.ends_with("main.py:1")), "{items:?}");
}
