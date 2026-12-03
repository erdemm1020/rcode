//! Links without a language server, or beside one that says too little.
#[path = "support/fake_lsp.rs"]
mod fake_lsp;

use ratatui::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers as M, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::{Terminal, backend::TestBackend, style::Modifier};
use rcode::app::{App, Message};
use rcode::cli::FileArg;
use rcode::clipboard::Clipboard;
use rcode::config::Config;
use rcode::ui;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};
use std::{fs, path::PathBuf};

struct Setup {
    app: App,
    messages: Receiver<Message>,
}

fn folder(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rcode-links-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    // A marker, so that the search stays in this folder.
    fs::create_dir_all(dir.join(".git")).unwrap();
    for (file, text) in files {
        fs::write(dir.join(file), text).unwrap();
    }
    rcode::workspace::identity(&dir)
}

fn start(file: PathBuf, server: Option<fake_lsp::Options>) -> Setup {
    let mut config = Config::default();
    config.git.enabled = false;
    let mut app = App::new(config, Clipboard::internal());
    let (sender, messages) = channel();
    if let Some(options) = server {
        app.set_connector(fake_lsp::connector(options).0);
    }
    app.attach(sender);
    app.open_args(&[FileArg { path: file, line: None, column: None }]);
    Setup { app, messages }
}

impl Setup {
    #[track_caller]
    fn wait(&mut self, what: &str, done: impl Fn(&App) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !done(&self.app) {
            assert!(Instant::now() < deadline, "timeout: {what}; {}", self.app.status());
            if let Ok(message) = self.messages.recv_timeout(Duration::from_millis(20)) {
                self.app.receive(message);
            }
        }
    }

    fn drain(&mut self) {
        while let Ok(message) = self.messages.recv_timeout(Duration::from_millis(150)) {
            self.app.receive(message);
        }
    }

    fn key(&mut self, code: KeyCode, mods: M) {
        self.app.handle(Event::Key(KeyEvent::new(code, mods)));
    }

    fn at(&self) -> (String, usize, usize) {
        let doc = self.app.doc();
        let name = doc.path().unwrap().file_name().unwrap().to_string_lossy().into_owned();
        let (line, column) = doc.line_col(doc.cursor());
        (name, line, column)
    }

    /// Screen cell `column` cells into the first `needle` below the tabs.
    fn cell(&mut self, needle: &str, column: u16) -> (u16, u16) {
        let mut terminal = Terminal::new(TestBackend::new(70, 14)).unwrap();
        terminal.draw(|f| ui::draw(f, &mut self.app)).unwrap();
        let buffer = terminal.backend().buffer();
        (1..14)
            .find_map(|y| {
                let line: String = (0..70).map(|x| buffer[(x, y)].symbol()).collect();
                let at = line.find(needle)?;
                Some((line[..at].chars().count() as u16 + column, y))
            })
            .expect(needle)
    }

    fn mouse(&mut self, kind: MouseEventKind, (column, row): (u16, u16), modifiers: M) {
        self.app.handle(Event::Mouse(MouseEvent { kind, column, row, modifiers }));
    }

    fn underlined(&mut self) -> String {
        let mut terminal = Terminal::new(TestBackend::new(70, 14)).unwrap();
        terminal.draw(|f| ui::draw(f, &mut self.app)).unwrap();
        let buffer = terminal.backend().buffer();
        buffer
            .content
            .iter()
            .filter(|c| c.modifier.contains(Modifier::UNDERLINED))
            .map(|c| c.symbol())
            .collect()
    }

    fn ctrl_click(&mut self, needle: &str, column: u16) {
        let at = self.cell(needle, column);
        self.mouse(MouseEventKind::Down(MouseButton::Left), at, M::CONTROL);
        self.mouse(MouseEventKind::Up(MouseButton::Left), at, M::CONTROL);
    }
}

const MAIN: &str = "import { helper } from \"./util\";\nhelper(missing);\n";
const UTIL: &str = "// util\nexport function helper() {}\n";

#[test]
fn without_a_server_a_name_still_leads_to_its_definition() {
    let dir = folder("name", &[("main.ts", MAIN), ("util.ts", UTIL)]);
    let mut s = start(dir.join("main.ts"), None);
    s.ctrl_click("helper(", 2);
    s.wait("jump", |app| app.doc().path().is_some_and(|p| p.ends_with("util.ts")));
    assert_eq!(s.at(), ("util.ts".into(), 1, 16));
    s.key(KeyCode::Char('t'), M::CONTROL);
    assert_eq!(s.at().0, "main.ts");
    // Nothing to go to.
    s.ctrl_click("missing", 1);
    s.wait("answer", |app| app.status().contains("Aucune définition"));
}

#[test]
fn without_a_server_names_and_paths_are_underlined() {
    let dir = folder("hover", &[("main.ts", MAIN), ("util.ts", UTIL)]);
    let mut s = start(dir.join("main.ts"), None);
    s.drain();
    let at = s.cell("helper(", 2);
    s.mouse(MouseEventKind::Moved, at, M::CONTROL);
    s.wait("link", |app| app.link().is_some());
    assert_eq!(s.underlined(), "helper");
    let at = s.cell("missing", 1);
    s.mouse(MouseEventKind::Moved, at, M::CONTROL);
    s.drain();
    assert_eq!(s.underlined(), "");
    // The whole path, wherever the pointer is on it.
    let at = s.cell("\"./util", 2);
    s.mouse(MouseEventKind::Moved, at, M::CONTROL);
    assert_eq!(s.underlined(), "./util");
    s.mouse(MouseEventKind::Down(MouseButton::Left), at, M::CONTROL);
    assert_eq!(s.at().0, "util.ts");
}

#[test]
fn several_definitions_are_listed() {
    let twice = "export function helper() {}\n";
    let dir = folder("several", &[("main.ts", "helper();\n"), ("a.ts", twice), ("b.ts", twice)]);
    let mut s = start(dir.join("main.ts"), None);
    s.key(KeyCode::F(12), M::NONE);
    s.wait("list", |app| app.palette().is_some());
    let palette = s.app.palette().unwrap();
    assert_eq!(palette.matches.len(), 2);
}

#[test]
fn a_server_that_finds_nothing_is_helped() {
    let dir = folder(
        "nowhere",
        &[("main.py", "from tools import run\nrun()\n"), ("tools.py", "def run():\n    pass\n")],
    );
    let options = fake_lsp::Options { nowhere: true, ..Default::default() };
    let mut s = start(dir.join("main.py"), Some(options));
    s.drain();
    s.app.doc_goto(2, 1);
    s.key(KeyCode::F(12), M::NONE);
    s.wait("jump", |app| app.doc().path().is_some_and(|p| p.ends_with("tools.py")));
}

#[test]
fn a_c_prototype_in_a_header_leads_on_to_the_body() {
    let dir = folder(
        "body",
        &[
            ("main.c", "#include \"util.h\"\nint main(void) { return name(1); }\n"),
            ("util.h", "// util\nint name(int x);\n"),
            ("util.c", "#include \"util.h\"\n\nint name(int x) { return x; }\n"),
        ],
    );
    // Like clangd without a compilation database: the header, line 2.
    let options = fake_lsp::Options { other: Some(dir.join("util.h")), ..Default::default() };
    let mut s = start(dir.join("main.c"), Some(options));
    s.drain();
    s.app.doc_goto(2, 25);
    s.key(KeyCode::F(12), M::NONE);
    s.wait("body", |app| app.doc().path().is_some_and(|p| p.ends_with("util.c")));
    assert_eq!(s.at(), ("util.c".into(), 2, 4));
}
