//! Saving by itself, after a pause in typing.
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers as M};
use rcode::app::App;
use rcode::cli::FileArg;
use rcode::clipboard::Clipboard;
use rcode::config::Config;
use std::{fs, path::PathBuf};

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rcode-auto-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    rcode::workspace::identity(&dir)
}

/// An application showing `a.txt`, which holds `x`.
fn start(name: &str, autosave: bool, delay: u32) -> (App, PathBuf) {
    let file = folder(name).join("a.txt");
    fs::write(&file, "x\n").unwrap();
    let mut config = Config::default();
    (config.editor.autosave, config.editor.autosave_delay) = (autosave, delay);
    let mut app = App::new(config, Clipboard::internal());
    app.open_args(&[FileArg { path: file.clone(), line: None, column: None }]);
    (app, file)
}

fn typed(app: &mut App, s: &str) {
    for c in s.chars() {
        app.handle(Event::Key(KeyEvent::new(KeyCode::Char(c), M::NONE)));
    }
}

fn ticks(app: &mut App, count: usize) {
    (0..count).for_each(|_| _ = app.tick());
}

#[test]
fn nothing_is_saved_unless_asked() {
    let (mut app, file) = start("off", false, 1);
    typed(&mut app, "a");
    ticks(&mut app, 10);
    assert_eq!(fs::read_to_string(file).unwrap(), "x\n");
    assert!(app.doc().is_modified());
}

#[test]
fn a_pause_in_typing_saves_the_file() {
    let (mut app, file) = start("pause", true, 2);
    typed(&mut app, "a");
    ticks(&mut app, 2);
    assert_eq!(fs::read_to_string(&file).unwrap(), "x\n", "the pause is not long enough");
    ticks(&mut app, 1);
    assert_eq!(fs::read_to_string(&file).unwrap(), "ax\n");
    assert!(!app.doc().is_modified() && app.prompt().is_none());
    ticks(&mut app, 5);
    assert_eq!(fs::read_to_string(&file).unwrap(), "ax\n");
}

#[test]
fn typing_again_restarts_the_wait() {
    let (mut app, file) = start("again", true, 2);
    typed(&mut app, "a");
    ticks(&mut app, 2);
    typed(&mut app, "b");
    ticks(&mut app, 2);
    assert_eq!(fs::read_to_string(&file).unwrap(), "x\n");
    ticks(&mut app, 1);
    assert_eq!(fs::read_to_string(&file).unwrap(), "abx\n");
}

#[test]
fn a_file_changed_by_someone_else_is_not_overwritten() {
    let (mut app, file) = start("other", true, 1);
    typed(&mut app, "mine ");
    fs::write(&file, "theirs, and longer\n").unwrap();
    ticks(&mut app, 5);
    assert_eq!(fs::read_to_string(&file).unwrap(), "theirs, and longer\n");
    assert!(app.doc().is_modified());
}

#[test]
fn a_document_without_a_name_is_left_alone() {
    let mut app = App::new(
        Config {
            editor: rcode::config::Editor { autosave: true, ..Default::default() },
            ..Default::default()
        },
        Clipboard::internal(),
    );
    typed(&mut app, "draft");
    ticks(&mut app, 5);
    assert!(app.prompt().is_none(), "no question comes out of nowhere");
    assert_eq!(app.doc().text(), "draft");
}

#[test]
fn the_settings_are_read_and_checked() {
    let config = Config::parse("[editor]\nautosave = true\nautosave_delay = 5\n").unwrap();
    assert!(config.editor.autosave && config.editor.autosave_delay == 5);
    let defaults = Config::default().editor;
    assert!(!defaults.autosave && defaults.autosave_delay == 2);
    for bad in [0, 61] {
        let text = format!("[editor]\nautosave_delay = {bad}\n");
        assert!(Config::parse(&text).unwrap_err().contains("autosave_delay"), "{bad}");
    }
}
