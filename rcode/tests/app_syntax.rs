//! Highlighting through the real parsing thread.
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers as M};
use ratatui::{Terminal, backend::TestBackend, buffer::Buffer, style::Modifier};
use rcode::app::{App, Message};
use rcode::cli::FileArg;
use rcode::clipboard::Clipboard;
use rcode::config::Config;
use rcode::ui;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::{fs, path::PathBuf, time::Duration};

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rcode-hl-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn start(file: &str, content: &str) -> (App, Receiver<Message>) {
    // Tests run in parallel: each gets its own folder.
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let path = tmp(&format!("{}-{file}", NEXT.fetch_add(1, Ordering::Relaxed))).join(file);
    fs::write(&path, content).unwrap();
    // The tests run inside a repository: its branch would take room in the
    // status line, sooner or later.
    let mut config = Config::default();
    config.git.enabled = false;
    let mut app = App::new(config, Clipboard::internal());
    let (sender, receiver) = channel();
    app.attach(sender);
    app.open_args(&[FileArg { path, line: None, column: None }]);
    (app, receiver)
}

/// Waits for the parsing thread to catch up.
fn settle(app: &mut App, receiver: &Receiver<Message>) {
    while app.parsing() {
        let message = receiver.recv_timeout(Duration::from_secs(10)).expect("parser answers");
        app.receive(message);
    }
}

fn key(app: &mut App, code: KeyCode, mods: M) {
    app.handle(Event::Key(KeyEvent::new(code, mods)));
}

fn typed(app: &mut App, s: &str) {
    s.chars().for_each(|c| key(app, KeyCode::Char(c), M::NONE));
}

fn draw(app: &mut App) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(60, 10)).unwrap();
    terminal.draw(|f| ui::draw(f, app)).unwrap();
    terminal.backend().buffer().clone()
}

fn line(buffer: &Buffer, y: u16) -> String {
    (0..buffer.area.width).map(|x| buffer[(x, y)].symbol()).collect()
}

/// The cell where `text` starts.
fn cell<'a>(buffer: &'a Buffer, text: &str) -> &'a ratatui::buffer::Cell {
    for y in 0..buffer.area.height {
        if let Some(at) = line(buffer, y).find(text) {
            return &buffer[(line(buffer, y)[..at].chars().count() as u16, y)];
        }
    }
    panic!("{text:?} not on screen");
}

#[test]
fn code_is_coloured_once_parsed() {
    let (mut app, rx) = start("a.rs", "fn main() { let s = \"txt\"; }\n");
    settle(&mut app, &rx);
    let screen = draw(&mut app);
    let theme = app.theme();
    assert_eq!(Some(cell(&screen, "fn ").fg), theme.syntax("keyword").fg);
    assert_eq!(Some(cell(&screen, "\"txt").fg), theme.syntax("string").fg);
    assert!(line(&screen, 9).contains("Rust"));
}

#[test]
fn colours_follow_the_edits_even_while_a_parse_is_running() {
    let (mut app, rx) = start("a.rs", "x\n");
    // Typed before the first result comes back.
    typed(&mut app, "// ");
    settle(&mut app, &rx);
    let screen = draw(&mut app);
    assert_eq!(Some(cell(&screen, "// x").fg), app.theme().syntax("comment").fg);
    key(&mut app, KeyCode::Char('z'), M::CONTROL);
    settle(&mut app, &rx);
    let screen = draw(&mut app);
    assert_ne!(Some(cell(&screen, "x ").fg), app.theme().syntax("comment").fg);
}

#[test]
fn syntax_errors_are_underlined_counted_and_explained() {
    let (mut app, rx) = start("a.c", "int a;\nint x = 1\n");
    settle(&mut app, &rx);
    let screen = draw(&mut app);
    assert!(line(&screen, 9).contains("✗ 1"), "{}", line(&screen, 9));
    assert!(!cell(&screen, "int a").modifier.contains(Modifier::UNDERLINED));
    let after_one = {
        let y = (0..10).find(|&y| line(&screen, y).contains("x = 1")).unwrap();
        let text = line(&screen, y);
        let at = text[..text.find("x = 1").unwrap()].chars().count() + 5;
        screen[(at as u16, y)].clone()
    };
    assert!(after_one.modifier.contains(Modifier::UNDERLINED), "a missing token shows");
    app.doc_goto(2, 1);
    assert!(line(&draw(&mut app), 9).contains("« ; » manquant"));
    key(&mut app, KeyCode::End, M::NONE);
    typed(&mut app, ";");
    settle(&mut app, &rx);
    assert!(!line(&draw(&mut app), 9).contains('✗'));
}

#[test]
fn a_language_sets_its_indentation() {
    let (mut app, rx) = start("a.yml", "a:\n");
    settle(&mut app, &rx);
    app.doc_goto(2, 1);
    key(&mut app, KeyCode::Tab, M::NONE);
    assert_eq!(app.doc().text(), "a:\n  ");
}

#[test]
fn saving_under_a_new_name_changes_the_language() {
    let (mut app, rx) = start("a.txt", "def f(): pass\n");
    assert!(!app.parsing(), "nothing to parse in a text file");
    let target = tmp("renamed").join("b.py");
    key(&mut app, KeyCode::Char('s'), M::ALT);
    app.handle(Event::Paste(target.display().to_string()));
    key(&mut app, KeyCode::Enter, M::NONE);
    settle(&mut app, &rx);
    let screen = draw(&mut app);
    assert!(line(&screen, 9).contains("Python"));
    assert_eq!(Some(cell(&screen, "def").fg), app.theme().syntax("keyword").fg);
}

#[test]
fn closing_a_document_during_its_parse_is_harmless() {
    let (mut app, rx) = start("a.rs", &"fn f() {}\n".repeat(20_000));
    key(&mut app, KeyCode::Char('w'), M::CONTROL);
    assert!(app.doc().path().is_none());
    while let Ok(message) = rx.recv_timeout(Duration::from_millis(500)) {
        app.receive(message);
    }
    assert!(!app.parsing());
}

#[test]
fn user_theme_and_languages_come_from_the_config_folder() {
    let dir = tmp("userdir");
    fs::create_dir_all(dir.join("themes")).unwrap();
    fs::create_dir_all(dir.join("languages")).unwrap();
    fs::write(dir.join("themes/mine.toml"), "[ui]\ntext = { fg = \"#010101\" }").unwrap();
    fs::write(dir.join("languages/rust.toml"), "tab_width = 3").unwrap();
    let file = dir.join("a.rs");
    fs::write(&file, "").unwrap();
    let mut config = Config::default();
    config.ui.theme = "mine".into();
    let mut app = App::new(config, Clipboard::internal());
    app.load_user_files(&dir);
    app.open_args(&[FileArg { path: file, line: None, column: None }]);
    assert_eq!(app.status(), "");
    key(&mut app, KeyCode::Tab, M::NONE);
    assert_eq!(app.doc().text(), "   ");
}

#[test]
fn large_minified_files_stay_plain() {
    let long = format!("const A: &[u32] = &[{}];\n", "1, ".repeat(500_000));
    let (mut app, _rx) = start("a.rs", &long);
    assert!(!app.parsing(), "its tree would use gigabytes of memory");
    assert!(line(&draw(&mut app), 9).contains("sans couleurs"));
    // The same amount of code on ordinary lines is parsed.
    let (app, _rx) = start("b.rs", &"fn f() {}\n".repeat(150_000));
    assert!(app.parsing());
}

#[test]
fn a_reparse_that_takes_too_long_is_abandoned() {
    // An error near the start makes Tree-sitter recover through the whole file.
    let code = "fn item(value: u32) -> u32 { value + 1 } // line\n".repeat(25_000);
    let (mut app, rx) = start("big.rs", &code);
    settle(&mut app, &rx);
    typed(&mut app, "x");
    let started = std::time::Instant::now();
    settle(&mut app, &rx);
    assert!(started.elapsed() < Duration::from_millis(1500), "{:?}", started.elapsed());
    // The previous colours stay, moved with the text.
    let screen = draw(&mut app);
    assert_eq!(Some(cell(&screen, "// line").fg), app.theme().syntax("comment").fg);
    // Once the error is gone, parsing catches up quickly.
    key(&mut app, KeyCode::Char('z'), M::CONTROL);
    settle(&mut app, &rx);
    let screen = draw(&mut app);
    assert_eq!(Some(cell(&screen, "fn ").fg), app.theme().syntax("keyword").fg);
}

#[test]
fn xml_is_coloured() {
    let (mut app, rx) = start("a.axaml", "<Grid Margin=\"4\">\n</Grid>\n");
    settle(&mut app, &rx);
    let screen = draw(&mut app);
    let theme = app.theme();
    assert_eq!(Some(cell(&screen, "Grid").fg), theme.syntax("tag").fg);
    assert_eq!(Some(cell(&screen, "\"4\"").fg), theme.syntax("string").fg);
}

#[test]
fn embedded_data_does_not_take_the_colours_away() {
    // A picture written in base64, left in a comment: one node, however long.
    let code = format!("class A {{\n    // \"{}\"\n}}\n", "/9j4AAQSkZJRg+A=".repeat(100_000));
    let (mut app, rx) = start("MainWindow.axaml.cs", &code);
    settle(&mut app, &rx);
    let screen = draw(&mut app);
    assert_eq!(Some(cell(&screen, "class").fg), app.theme().syntax("keyword").fg);
    assert!(!line(&screen, 9).contains("sans couleurs"));
}

#[test]
fn instructions_with_windows_line_ends_are_not_errors() {
    // How MAUI files begin; the grammar rejects the line end.
    let header = "<?xml version=\"1.0\"?>\r\n<?xaml-comp compile=\"true\" ?>\r\n";
    let (mut app, rx) = start("a.xaml", &format!("{header}<A>\r\n</A>\r\n"));
    settle(&mut app, &rx);
    assert!(!line(&draw(&mut app), 9).contains('✗'), "{}", line(&draw(&mut app), 9));
    // Real mistakes are still shown, an unfinished instruction among them.
    for broken in ["<A>\r\n<B>\r\n</A>\r\n", "<?pi a\r\n<A/>\r\n"] {
        let (mut app, rx) = start("b.xaml", broken);
        settle(&mut app, &rx);
        assert!(line(&draw(&mut app), 9).contains('✗'), "{broken:?}");
    }
}
