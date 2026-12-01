use ratatui::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers as M, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::{Terminal, backend::TestBackend};
use rcode::app::App;
use rcode::cli::FileArg;
use rcode::clipboard::Clipboard;
use rcode::config::Config;
use rcode::ui;
use std::{fs, path::Path, path::PathBuf};

fn app() -> App {
    App::new(Config::default(), Clipboard::internal())
}

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rcode-app-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn open(app: &mut App, path: &Path, line: Option<usize>) {
    app.open_args(&[FileArg { path: path.into(), line, column: None }]);
}

fn key(app: &mut App, code: KeyCode, mods: M) {
    app.handle(Event::Key(KeyEvent::new(code, mods)));
}

fn ctrl(app: &mut App, c: char) {
    key(app, KeyCode::Char(c), M::CONTROL);
}

fn enter(app: &mut App) {
    key(app, KeyCode::Enter, M::NONE);
}

fn typed(app: &mut App, s: &str) {
    s.chars().for_each(|c| key(app, KeyCode::Char(c), M::NONE));
}

fn mouse(app: &mut App, kind: MouseEventKind, column: u16, row: u16) {
    app.handle(Event::Mouse(MouseEvent { kind, column, row, modifiers: M::NONE }));
}

fn click(app: &mut App, column: u16, row: u16) {
    mouse(app, MouseEventKind::Down(MouseButton::Left), column, row);
    mouse(app, MouseEventKind::Up(MouseButton::Left), column, row);
}

fn draw(app: &mut App, w: u16, h: u16) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
    terminal.draw(|f| ui::draw(f, app)).unwrap();
    let buffer = terminal.backend().buffer();
    (0..h).map(|y| (0..w).map(|x| buffer[(x, y)].symbol()).collect()).collect()
}

#[test]
fn starts_with_one_empty_document() {
    let app = app();
    assert_eq!((app.tab_count(), app.doc().text().as_str()), (1, ""));
}

#[test]
fn arguments_open_files_at_the_requested_line() {
    let dir = tmp("args");
    let (a, b) = (dir.join("a.txt"), dir.join("b.txt"));
    fs::write(&a, "1\n2\n3\n").unwrap();
    let mut app = app();
    app.open_args(&[
        FileArg { path: a.clone(), line: Some(3), column: None },
        FileArg { path: b, line: None, column: None },
    ]);
    assert_eq!(app.tab_count(), 2);
    assert_eq!(app.doc().line_col(app.doc().cursor()), (2, 0));
    open(&mut app, &a, None);
    assert_eq!(app.tab_count(), 2, "same file must not open twice");
}

#[test]
fn quitting_with_changes_asks_first() {
    let mut app = app();
    typed(&mut app, "x");
    ctrl(&mut app, 'q');
    enter(&mut app);
    assert!(!app.should_quit(), "Enter alone must not discard work");
    typed(&mut app, "n");
    assert!(app.prompt().is_none() && !app.should_quit());
    ctrl(&mut app, 'q');
    typed(&mut app, "o");
    assert!(app.should_quit());
}

#[test]
fn quitting_without_changes_is_immediate() {
    let mut app = app();
    ctrl(&mut app, 'q');
    assert!(app.should_quit());
}

#[test]
fn saving_an_untitled_document_asks_for_a_name() {
    let path = tmp("untitled").join("sub/x.txt");
    let mut app = app();
    typed(&mut app, "hello");
    ctrl(&mut app, 's');
    app.handle(Event::Paste(path.display().to_string()));
    enter(&mut app);
    assert_eq!(fs::read_to_string(&path).unwrap(), "hello");
    assert!(!app.doc().is_modified() && app.prompt().is_none());
}

#[test]
fn saving_over_another_file_asks_first() {
    let path = tmp("over").join("x.txt");
    fs::write(&path, "old").unwrap();
    let mut app = app();
    typed(&mut app, "new");
    ctrl(&mut app, 's');
    app.handle(Event::Paste(path.display().to_string()));
    enter(&mut app);
    assert_eq!(fs::read_to_string(&path).unwrap(), "old");
    typed(&mut app, "o");
    assert_eq!(fs::read_to_string(&path).unwrap(), "new");
}

#[test]
fn external_changes_are_not_overwritten_silently() {
    let path = tmp("external").join("x.txt");
    fs::write(&path, "a").unwrap();
    let mut app = app();
    open(&mut app, &path, None);
    typed(&mut app, "b");
    fs::write(&path, "theirs").unwrap();
    ctrl(&mut app, 's');
    assert_eq!(fs::read_to_string(&path).unwrap(), "theirs");
    typed(&mut app, "o");
    assert_eq!(fs::read_to_string(&path).unwrap(), "ba");
}

#[test]
fn closing_a_modified_tab_asks_and_the_last_one_leaves_an_empty_document() {
    let mut app = app();
    typed(&mut app, "x");
    ctrl(&mut app, 'w');
    assert_eq!(app.doc().text(), "x");
    typed(&mut app, "o");
    assert_eq!((app.tab_count(), app.doc().text().as_str()), (1, ""));
}

#[test]
fn copy_and_paste() {
    let mut app = app();
    typed(&mut app, "ab");
    ctrl(&mut app, 'a');
    ctrl(&mut app, 'c');
    key(&mut app, KeyCode::End, M::NONE);
    ctrl(&mut app, 'v');
    assert_eq!(app.doc().text(), "abab");
}

#[test]
fn key_releases_are_ignored() {
    use ratatui::crossterm::event::KeyEventKind;
    let mut app = app();
    let release = KeyEvent::new_with_kind(KeyCode::Char('a'), M::NONE, KeyEventKind::Release);
    app.handle(Event::Key(release));
    assert_eq!(app.doc().text(), "");
}

#[test]
fn find_selects_while_typing_and_cycles() {
    let mut app = app();
    app.handle(Event::Paste("foo bar foo".into()));
    key(&mut app, KeyCode::Home, M::NONE);
    ctrl(&mut app, 'f');
    typed(&mut app, "FOO");
    assert_eq!(app.doc().selection(), Some(0..3));
    enter(&mut app);
    assert_eq!(app.doc().selection(), Some(8..11));
    key(&mut app, KeyCode::Up, M::NONE);
    assert_eq!(app.doc().selection(), Some(0..3));
    key(&mut app, KeyCode::Esc, M::NONE);
    assert!(app.prompt().is_none());
    key(&mut app, KeyCode::F(3), M::NONE);
    assert_eq!(app.doc().selection(), Some(8..11));
    assert_eq!(app.doc().text(), "foo bar foo", "the query must not reach the text");
}

#[test]
fn replace_one_by_one_then_all() {
    let mut app = app();
    app.handle(Event::Paste("a a a".into()));
    key(&mut app, KeyCode::Home, M::NONE);
    ctrl(&mut app, 'r');
    typed(&mut app, "a");
    key(&mut app, KeyCode::Tab, M::NONE);
    typed(&mut app, "bb");
    enter(&mut app);
    assert_eq!(app.doc().text(), "bb a a");
    ctrl(&mut app, 'a');
    assert_eq!(app.doc().text(), "bb bb bb");
    assert!(app.status().contains('2'));
}

#[test]
fn renders_text_line_numbers_and_status() {
    let path = tmp("render").join("hello.rs");
    fs::write(&path, "fn main() {\n\t\u{1b}[31m\n}\n").unwrap();
    let mut app = app();
    open(&mut app, &path, None);
    let screen = draw(&mut app, 120, 6);
    assert!(screen[0].contains("hello.rs"), "tab bar: {}", screen[0]);
    assert!(screen[1].contains("1 fn main() {"), "{}", screen[1]);
    assert!(screen[2].contains("2     ·[31m"), "escapes are neutralised: {}", screen[2]);
    assert!(screen[5].contains("hello.rs") && screen[5].contains("Lg 1, Col 1"));
}

#[test]
fn tiny_terminals_do_not_panic() {
    let mut app = app();
    ctrl(&mut app, 'r');
    for (w, h) in [(1, 1), (5, 2), (0, 0)] {
        draw(&mut app, w, h);
    }
}

#[test]
fn the_view_follows_the_cursor() {
    let mut app = app();
    app.handle(Event::Paste("x\n".repeat(200)));
    key(&mut app, KeyCode::Home, M::CONTROL);
    draw(&mut app, 40, 11);
    app.doc_goto(100, 1);
    let screen = draw(&mut app, 40, 11);
    assert!(screen[5].trim_start().starts_with("100 "), "{screen:#?}");
}

#[test]
fn mouse_places_the_cursor_selects_and_scrolls() {
    let path = tmp("mouse").join("m.txt");
    fs::write(&path, "alpha beta\ngamma\n".to_string() + &"z\n".repeat(50)).unwrap();
    let mut app = app();
    open(&mut app, &path, None);
    draw(&mut app, 40, 11);
    // The gutter is 5 cells wide: " NNN ".
    click(&mut app, 5 + 2, 2);
    assert_eq!(app.doc().line_col(app.doc().cursor()), (1, 2));
    click(&mut app, 5 + 7, 1);
    click(&mut app, 5 + 7, 1);
    assert_eq!(app.doc().selected_text().as_deref(), Some("beta"));
    click(&mut app, 5, 2);
    mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), 5 + 3, 2);
    // A drag only counts while the button is down.
    assert_eq!(app.doc().selection(), None);
    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 5, 1);
    mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), 5 + 5, 1);
    assert_eq!(app.doc().selected_text().as_deref(), Some("alpha"));
    mouse(&mut app, MouseEventKind::ScrollDown, 10, 3);
    let screen = draw(&mut app, 40, 11);
    assert!(screen[1].trim_start().starts_with("4 "), "{screen:#?}");
    assert_eq!(app.doc().selected_text().as_deref(), Some("alpha"));
}

#[test]
fn osc52_encodes_the_text_in_base64() {
    assert_eq!(rcode::clipboard::osc52("hi!?"), "\x1b]52;c;aGkhPw==\x07");
}

#[test]
fn dragging_onto_the_first_row_scrolls_up() {
    let mut app = app();
    app.handle(Event::Paste("x\n".repeat(50)));
    draw(&mut app, 40, 11);
    let top = app.view().top;
    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 5, 5);
    mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), 5, 0);
    assert_eq!(app.view().top, top - 1);
}

#[test]
fn pasting_into_the_input_bar_keeps_only_the_first_line() {
    let mut app = app();
    ctrl(&mut app, 'f');
    app.handle(Event::Paste("ab\rcd".into()));
    assert_eq!(app.prompt().unwrap().fields[0].text, "ab");
}

#[test]
fn long_lines_scroll_horizontally() {
    let mut app = app();
    app.handle(Event::Paste("-".repeat(500) + "END"));
    let screen = draw(&mut app, 30, 4);
    assert!(screen[1].contains("---END"), "{screen:#?}");
    key(&mut app, KeyCode::Home, M::NONE);
    assert!(!draw(&mut app, 30, 4)[1].contains("END"));
}

#[test]
fn files_changed_elsewhere_are_reloaded_unless_modified() {
    let dir = tmp("auto-reload");
    let (a, b) = (dir.join("a.txt"), dir.join("b.txt"));
    fs::write(&a, "a1\n").unwrap();
    fs::write(&b, "b1\n").unwrap();
    let mut app = app();
    open(&mut app, &a, None);
    open(&mut app, &b, None);
    typed(&mut app, "mine ");
    assert!(!app.tick(), "nothing changed");
    fs::write(&a, "a changed\n").unwrap();
    fs::write(&b, "b changed\n").unwrap();
    assert!(app.tick());
    assert_eq!(app.doc().text(), "mine b1\n", "unsaved work is never replaced");
    assert!(app.status().contains("b.txt"), "{}", app.status());
    key(&mut app, KeyCode::F(6), M::NONE);
    assert_eq!(app.doc().text(), "a changed\n");
    assert!(!app.doc().is_modified());
    key(&mut app, KeyCode::Right, M::NONE);
    assert!(!app.tick(), "each change is reported once");
    fs::remove_file(&a).unwrap();
    assert!(app.tick());
    assert_eq!(app.doc().text(), "a changed\n", "a deleted file stays open");
    assert!(app.status().contains("supprimé"), "{}", app.status());
}

#[test]
fn typing_in_a_code_file_closes_brackets_and_indents() {
    let dir = tmp("smart");
    let (rust, yaml) = (dir.join("a.rs"), dir.join("b.yml"));
    let mut app = app();
    open(&mut app, &rust, None);
    typed(&mut app, "fn main() {");
    enter(&mut app);
    typed(&mut app, "x();");
    assert_eq!(app.doc().text(), "fn main() {\n    x();\n}");
    // Pasted text is taken as it is.
    open(&mut app, &yaml, None);
    app.handle(Event::Paste("(".into()));
    enter(&mut app);
    typed(&mut app, "a:");
    enter(&mut app);
    assert_eq!(app.doc().text(), "(\na:\n  ");
}

#[test]
fn smart_editing_can_be_disabled() {
    let mut config = Config::default();
    config.editor.auto_close = false;
    config.editor.auto_indent = false;
    let mut app = App::new(config, Clipboard::internal());
    typed(&mut app, "{");
    enter(&mut app);
    assert_eq!(app.doc().text(), "{\n");
}
