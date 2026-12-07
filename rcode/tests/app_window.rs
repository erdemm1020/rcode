//! The application inside its own window (rcode-gui).
use ratatui::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers as M, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::Position;
use ratatui::{Terminal, backend::TestBackend, buffer::Buffer};
use rcode::action::Action;
use rcode::app::App;
use rcode::cli::FileArg;
use rcode::clipboard::Clipboard;
use rcode::config::Config;
use rcode::ui;
use rcode::workspace::identity;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{fs, path::PathBuf};

fn file(name: &str, content: &str) -> PathBuf {
    // Tests run in parallel: each gets its own folder.
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let next = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("rcode-window-{}-{next}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    fs::write(&path, content).unwrap();
    path
}

fn window(name: &str, content: &str, mut config: Config) -> App {
    config.git.enabled = false;
    let mut app = App::new(config, Clipboard::internal());
    app.in_window(true);
    app.open_args(&[FileArg { path: file(name, content), line: None, column: None }]);
    app
}

fn draw(app: &mut App) -> (Buffer, Option<Position>) {
    let mut terminal = Terminal::new(TestBackend::new(60, 12)).unwrap();
    let mut cursor = None;
    let done = terminal.draw(|f| cursor = ui::draw_text(f, app)).unwrap();
    (done.buffer.clone(), cursor)
}

fn all(buffer: &Buffer) -> String {
    buffer.content.iter().map(|c| c.symbol()).collect()
}

fn row(buffer: &Buffer, y: u16) -> String {
    (0..buffer.area.width).map(|x| buffer[(x, y)].symbol()).collect()
}

#[test]
fn only_the_text_is_drawn_under_two_rows_of_tabs() {
    let mut app = window("a.txt", "hello\n", Config::default());
    let (buffer, cursor) = draw(&mut app);
    assert!(row(&buffer, 2).contains("hello"), "{}", row(&buffer, 2));
    // The window paints the tabs and the status bar itself.
    assert!(!all(&buffer).contains("a.txt"), "{}", all(&buffer));
    assert!(!all(&buffer).contains("UTF-8"));
    assert_eq!(cursor, Some(Position::new(app.screen().panes[0].gutter, 2)));
}

#[test]
fn the_palette_is_placed_but_not_drawn() {
    let mut app = window("a.txt", "hello\n", Config::default());
    app.dispatch(Action::Palette);
    let (buffer, cursor) = draw(&mut app);
    assert!(app.screen().palette.height > 0);
    assert!(!all(&buffer).contains('╭'), "{}", all(&buffer));
    // The caret stays the editor's: the window knows where its own fields are.
    assert_eq!(cursor.map(|c| c.y), Some(2));
}

#[test]
fn the_mouse_always_works_in_a_window() {
    let mut config = Config::default();
    config.editor.mouse = false;
    let mut app = window("a.txt", "hello\n", config);
    draw(&mut app);
    let column = app.screen().panes[0].gutter + 3;
    app.handle(Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column,
        row: 2,
        modifiers: M::NONE,
    }));
    assert_eq!(app.doc().cursor(), 3);
}

#[test]
fn every_command_shortcut_is_shown_and_stays_so() {
    let mut app = window("a.txt", "", Config::default());
    // A window gets every key: nothing is kept by a terminal.
    assert_eq!(app.keymap().shortcut(&Action::Find).as_deref(), Some("Cmd+F"));
    // A change of the settings builds the shortcuts again.
    app.dispatch(Action::ToggleVim);
    assert_eq!(app.keymap().shortcut(&Action::Find).as_deref(), Some("Cmd+F"));
    app.handle(Event::Key(KeyEvent::new(KeyCode::Esc, M::NONE)));
}

#[test]
fn without_a_command_key_control_is_shown() {
    let mut app = App::new(Config::default(), Clipboard::internal());
    app.in_window(false);
    assert_eq!(app.keymap().shortcut(&Action::Find).as_deref(), Some("Ctrl+F"));
}

#[test]
fn a_wheel_event_of_a_window_is_one_line() {
    // The window counts the pixels itself and sends one event per line.
    let mut app = window("a.txt", &"x\n".repeat(100), Config::default());
    draw(&mut app);
    app.handle(Event::Mouse(MouseEvent {
        kind: MouseEventKind::ScrollDown,
        column: 20,
        row: 4,
        modifiers: M::NONE,
    }));
    draw(&mut app);
    assert_eq!(app.view().top, 1);
}

#[test]
fn option_types_what_it_is_not_bound_to() {
    let app = window("a.txt", "", Config::default());
    let alt = |c| KeyEvent::new(KeyCode::Char(c), M::ALT);
    assert!(app.is_shortcut(alt('z')), "Alt+Z folds long lines");
    // A French keyboard writes a brace with Option and a parenthesis.
    assert!(!app.is_shortcut(alt('(')));
}

#[test]
fn a_window_without_an_icon_font_shows_no_icon_in_the_status() {
    let app = window("a.rs", "fn a() {}\n", Config::default());
    let icon = |text: &str| text.chars().any(|c| ('\u{e000}'..='\u{f8ff}').contains(&c));
    let (left, _) = ui::shared::status_text(&app, true);
    assert!(icon(&left), "{left}");
    let (left, right) = ui::shared::status_text(&app, false);
    assert!(!icon(&left) && !icon(&right), "{left}{right}");
}

/// A folder holding one file, with a configuration folder next to it.
fn project(file_name: &str) -> (PathBuf, PathBuf) {
    let path = file(file_name, "x\n");
    let folder = path.parent().unwrap().join("project");
    let config = path.parent().unwrap().join("config");
    fs::create_dir_all(&folder).unwrap();
    fs::create_dir_all(&config).unwrap();
    fs::rename(path, folder.join(file_name)).unwrap();
    (folder, config)
}

fn quiet() -> App {
    let mut config = Config::default();
    config.git.enabled = false;
    App::new(config, Clipboard::internal())
}

#[test]
fn the_last_folder_opened_is_remembered() {
    let (folder, config) = project("a.txt");
    assert_eq!(rcode::app::last_folder(&config), None);
    let mut app = quiet();
    app.load_user_files(&config);
    app.open_args(&[FileArg { path: folder.clone(), line: None, column: None }]);
    assert_eq!(rcode::app::last_folder(&config), Some(identity(&folder)));
    // A folder that is gone is not opened again.
    fs::remove_dir_all(&folder).unwrap();
    assert_eq!(rcode::app::last_folder(&config), None);
}

#[test]
fn the_system_opens_folders_and_files() {
    let (folder, _) = project("b.txt");
    let mut app = quiet();
    app.open_from_system(std::slice::from_ref(&folder));
    assert!(app.explorer().is_some());
    app.open_from_system(&[folder.join("b.txt")]);
    assert_eq!(app.doc().text().to_string(), "x\n");
}

#[test]
fn opening_a_folder_never_drops_unsaved_text() {
    let (folder, config) = project("c.txt");
    // A session of the folder, which restoring would put in place of the tabs.
    let mut first = quiet();
    first.load_user_files(&config);
    first.open_args(&[FileArg { path: folder.clone(), line: None, column: None }]);
    first.open_from_system(&[folder.join("c.txt")]);
    first.shutdown();

    let mut app = quiet();
    app.load_user_files(&config);
    assert!(!app.would_lose());
    app.dispatch(Action::InsertChar('z'));
    assert!(app.would_lose());
    app.open_from_system(&[folder]);
    assert!(app.would_lose(), "the modified document is still there");
}

/// The Finder writes accents apart from their letter: the same file all the same.
#[cfg(target_os = "macos")]
#[test]
fn the_two_spellings_of_an_accent_are_one_file() {
    let (folder, _) = project("à.txt");
    let mut app = quiet();
    app.open_from_system(&[folder.join("\u{e0}.txt")]);
    app.dispatch(Action::InsertChar('z'));
    app.open_from_system(&[folder.join("a\u{300}.txt")]);
    assert_eq!(app.tab_count(), 1);
    assert_eq!(app.doc().text().to_string(), "zx\n");
}

/// The window's cells follow its code font, narrower than the lists beside it:
/// the explorer takes more of them for the same configured width.
#[test]
fn the_explorer_keeps_its_room_in_a_window() {
    let (folder, _) = project("d.txt");
    let mut config = Config::default();
    config.git.enabled = false;
    config.explorer.width = 24;
    let mut app = App::new(config, Clipboard::internal());
    app.in_window(true);
    app.open_from_system(&[folder]);
    let mut terminal = Terminal::new(TestBackend::new(100, 20)).unwrap();
    let mut width = |app: &mut App| {
        terminal
            .draw(|f| {
                let _ = ui::draw_text(f, app);
            })
            .unwrap();
        app.screen().explorer.width
    };
    assert_eq!(width(&mut app), 28);
    // Both keys always move it, and the stored width stays in terminal columns.
    app.dispatch(Action::Narrower);
    assert_eq!((width(&mut app), app.explorer_width()), (24, 20));
    app.dispatch(Action::Wider);
    assert_eq!((width(&mut app), app.explorer_width()), (28, 24));
    // Dragging the edge puts it where the pointer is.
    let mouse =
        |kind, column| Event::Mouse(MouseEvent { kind, column, row: 5, modifiers: M::NONE });
    app.handle(mouse(MouseEventKind::Down(MouseButton::Left), 28));
    app.handle(mouse(MouseEventKind::Drag(MouseButton::Left), 36));
    app.handle(mouse(MouseEventKind::Up(MouseButton::Left), 36));
    assert_eq!(width(&mut app), 36);
}
