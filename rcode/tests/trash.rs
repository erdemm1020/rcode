//! Deleted files go to the trash, unless the user asked otherwise.
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers as M};
use rcode::app::App;
use rcode::cli::FileArg;
use rcode::clipboard::Clipboard;
use rcode::config::Config;
use std::sync::{Arc, Mutex};
use std::{fs, path::PathBuf};

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rcode-trash-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("work")).unwrap();
    fs::write(dir.join("work/a.txt"), "alpha\n").unwrap();
    rcode::workspace::identity(&dir)
}

fn app_on(dir: &std::path::Path, config: &str) -> App {
    let mut app = App::new(Config::parse(config).unwrap(), Clipboard::internal());
    app.open_args(&[FileArg { path: dir.join("work"), line: None, column: None }]);
    app
}

fn press(app: &mut App, code: KeyCode) {
    app.handle(Event::Key(KeyEvent::new(code, M::NONE)));
}

/// Selects `a.txt` in the explorer and asks to delete it.
fn delete_a(app: &mut App) -> String {
    press(app, KeyCode::Home);
    press(app, KeyCode::Down);
    press(app, KeyCode::Delete);
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 12)).unwrap();
    terminal.draw(|f| rcode::ui::draw(f, app)).unwrap();
    let buffer = terminal.backend().buffer().clone();
    (0..12).flat_map(|y| (0..100).map(move |x| (x, y))).map(|p| buffer[p].symbol()).collect()
}

/// A trash that moves files into `bin`, noting what it was given.
fn trash_into(app: &mut App, bin: PathBuf) -> Arc<Mutex<Vec<PathBuf>>> {
    let seen: Arc<Mutex<Vec<PathBuf>>> = Arc::default();
    let noted = seen.clone();
    app.set_trash(Arc::new(move |path| {
        noted.lock().unwrap().push(path.to_path_buf());
        fs::rename(path, bin.join(path.file_name().unwrap())).map_err(|e| e.to_string())
    }));
    seen
}

#[test]
fn a_deleted_file_goes_to_the_trash() {
    let dir = tmp("bin");
    let mut app = app_on(&dir, "");
    let seen = trash_into(&mut app, dir.clone());
    let screen = delete_a(&mut app);
    assert!(screen.contains("à la corbeille"), "{screen}");
    press(&mut app, KeyCode::Char('o'));
    assert_eq!(seen.lock().unwrap().len(), 1, "{}", app.status());
    assert!(!dir.join("work/a.txt").exists());
    assert_eq!(fs::read_to_string(dir.join("a.txt")).unwrap(), "alpha\n");
    assert!(app.status().contains("corbeille"), "{}", app.status());
}

#[test]
fn a_trash_that_fails_deletes_nothing() {
    let dir = tmp("fails");
    let mut app = app_on(&dir, "");
    app.set_trash(Arc::new(|_| Err("pas de corbeille ici".into())));
    delete_a(&mut app);
    press(&mut app, KeyCode::Char('o'));
    assert!(dir.join("work/a.txt").exists());
    assert!(app.status().contains("pas de corbeille ici"), "{}", app.status());
}

#[test]
fn the_trash_can_be_turned_off() {
    let dir = tmp("off");
    let mut app = app_on(&dir, "[explorer]\nuse_trash = false\n");
    let seen = trash_into(&mut app, dir.clone());
    let screen = delete_a(&mut app);
    assert!(screen.contains("définitivement"), "{screen}");
    press(&mut app, KeyCode::Char('o'));
    assert!(!dir.join("work/a.txt").exists() && !dir.join("a.txt").exists());
    assert!(seen.lock().unwrap().is_empty());
}
