//! Temporary tabs: a single click in the explorer shows a file, a double click keeps it.
use ratatui::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers as M, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::{Terminal, backend::TestBackend, buffer::Buffer, style::Modifier};
use rcode::app::App;
use rcode::cli::FileArg;
use rcode::clipboard::Clipboard;
use rcode::config::Config;
use rcode::ui;
use std::{fs, path::Path, path::PathBuf};

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rcode-preview-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    for file in ["a.txt", "b.txt", "c.txt"] {
        fs::write(dir.join(file), "text\n").unwrap();
    }
    rcode::workspace::identity(&dir)
}

fn app_with(config: Config, paths: &[&Path]) -> App {
    let mut app = App::new(config, Clipboard::internal());
    let args: Vec<FileArg> =
        paths.iter().map(|p| FileArg { path: p.to_path_buf(), line: None, column: None }).collect();
    app.open_args(&args);
    app
}

fn app_on(paths: &[&Path]) -> App {
    app_with(Config::default(), paths)
}

fn key(app: &mut App, code: KeyCode, mods: M) {
    app.handle(Event::Key(KeyEvent::new(code, mods)));
}

fn typed(app: &mut App, s: &str) {
    s.chars().for_each(|c| key(app, KeyCode::Char(c), M::NONE));
}

fn draw(app: &mut App) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(100, 20)).unwrap();
    terminal.draw(|f| ui::draw(f, app)).unwrap();
    terminal.backend().buffer().clone()
}

/// Screen cells of every occurrence of `text`, top to bottom.
fn find(buffer: &Buffer, text: &str) -> Vec<(u16, u16)> {
    let mut found = Vec::new();
    for y in 0..buffer.area.height {
        let line: String = (0..buffer.area.width).map(|x| buffer[(x, y)].symbol()).collect();
        for (at, _) in line.match_indices(text) {
            found.push((line[..at].chars().count() as u16, y));
        }
    }
    found
}

fn click_at(app: &mut App, (column, row): (u16, u16)) {
    for kind in [MouseEventKind::Down(MouseButton::Left), MouseEventKind::Up(MouseButton::Left)] {
        app.handle(Event::Mouse(MouseEvent { kind, column, row, modifiers: M::NONE }));
    }
}

/// Clicks a file in the explorer: below the tab bar, in the left part.
fn click_file(app: &mut App, name: &str) {
    let buffer = draw(app);
    let at = find(&buffer, name).into_iter().find(|&(x, y)| x < 20 && y > 0).expect(name);
    click_at(app, at);
}

fn tab(app: &mut App, name: &str) -> (u16, u16) {
    let buffer = draw(app);
    find(&buffer, name).into_iter().find(|&(_, y)| y == 0).expect(name)
}

/// The tabs of the focused pane, temporary ones between brackets.
fn tabs(app: &App) -> Vec<String> {
    let workspace = app.workspace();
    workspace
        .pane()
        .views
        .iter()
        .map(|view| {
            let path = workspace.document(view.doc).path();
            let name = path.map_or("?".into(), |p| p.file_name().unwrap().to_string_lossy());
            match workspace.is_preview(view) {
                true => format!("[{name}]"),
                false => name.into_owned(),
            }
        })
        .collect()
}

#[test]
fn a_single_click_opens_a_temporary_tab_that_the_next_one_replaces() {
    let dir = tmp("replace");
    let mut app = app_on(&[&dir]);
    click_file(&mut app, "a.txt");
    assert_eq!(tabs(&app), ["[a.txt]"]);
    click_file(&mut app, "b.txt");
    assert_eq!(tabs(&app), ["[b.txt]"]);
    assert_eq!(app.workspace().find(&dir.join("a.txt")), None, "the document is closed");
}

#[test]
fn a_double_click_in_the_explorer_keeps_the_file() {
    let dir = tmp("double");
    let mut app = app_on(&[&dir]);
    click_file(&mut app, "a.txt");
    click_file(&mut app, "a.txt");
    assert_eq!(tabs(&app), ["a.txt"]);
    click_file(&mut app, "b.txt");
    assert_eq!(tabs(&app), ["a.txt", "[b.txt]"]);
    // A kept file clicked again stays kept, and the temporary one stays.
    click_file(&mut app, "a.txt");
    assert_eq!(tabs(&app), ["a.txt", "[b.txt]"]);
    assert_eq!(app.workspace().pane().active, 0);
    click_file(&mut app, "c.txt");
    assert_eq!(tabs(&app), ["a.txt", "[c.txt]"]);
}

#[test]
fn editing_keeps_the_file_even_once_undone() {
    let dir = tmp("edit");
    let mut app = app_on(&[&dir]);
    click_file(&mut app, "a.txt");
    typed(&mut app, "x");
    assert_eq!(tabs(&app), ["a.txt"]);
    key(&mut app, KeyCode::Char('z'), M::CONTROL);
    click_file(&mut app, "b.txt");
    assert_eq!(tabs(&app), ["a.txt", "[b.txt]"]);
}

#[test]
fn a_double_click_on_the_tab_keeps_the_file() {
    let dir = tmp("tab");
    let mut app = app_on(&[&dir]);
    click_file(&mut app, "a.txt");
    let at = tab(&mut app, "a.txt");
    click_at(&mut app, at);
    assert_eq!(tabs(&app), ["[a.txt]"], "one click only activates");
    click_at(&mut app, at);
    assert_eq!(tabs(&app), ["a.txt"]);
}

#[test]
fn the_title_of_a_temporary_tab_is_in_italics() {
    let dir = tmp("italic");
    let mut app = app_on(&[&dir]);
    click_file(&mut app, "a.txt");
    let at = tab(&mut app, "a.txt");
    assert!(draw(&mut app)[at].modifier.contains(Modifier::ITALIC));
    click_at(&mut app, at);
    click_at(&mut app, at);
    let at = tab(&mut app, "a.txt");
    assert!(!draw(&mut app)[at].modifier.contains(Modifier::ITALIC));
}

#[test]
fn the_keyboard_and_the_command_line_open_files_for_good() {
    let dir = tmp("keyboard");
    let mut app = app_on(&[&dir, &dir.join("a.txt")]);
    assert_eq!(tabs(&app), ["a.txt"]);
    click_file(&mut app, "b.txt");
    // Enter in the explorer keeps the file already shown.
    key(&mut app, KeyCode::Char('e'), M::CONTROL);
    assert!(app.explorer_focused());
    key(&mut app, KeyCode::Enter, M::NONE);
    assert_eq!(tabs(&app), ["a.txt", "b.txt"]);
}

#[test]
fn a_command_keeps_the_temporary_tab() {
    let dir = tmp("command");
    let mut app = app_on(&[&dir]);
    click_file(&mut app, "a.txt");
    key(&mut app, KeyCode::F(1), M::NONE);
    typed(&mut app, "garder ouvert");
    key(&mut app, KeyCode::Enter, M::NONE);
    assert_eq!(tabs(&app), ["a.txt"]);
}

#[test]
fn temporary_tabs_can_be_turned_off() {
    let dir = tmp("off");
    let mut config = Config::default();
    config.editor.preview_tabs = false;
    let mut app = app_with(config, &[&dir]);
    click_file(&mut app, "a.txt");
    click_file(&mut app, "b.txt");
    assert_eq!(tabs(&app), ["a.txt", "b.txt"]);
}
