//! A folder opens again the way it was left.
use rcode::action::Action;
use rcode::app::App;
use rcode::cli::FileArg;
use rcode::clipboard::Clipboard;
use rcode::config::Config;
use std::fs;
use std::path::{Path, PathBuf};

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rcode-session-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("config")).unwrap();
    fs::create_dir_all(dir.join("work")).unwrap();
    for file in ["a.txt", "b.txt", "c.txt"] {
        fs::write(dir.join("work").join(file), "one\ntwo\nthree\n").unwrap();
    }
    rcode::workspace::identity(&dir)
}

fn start(dir: &Path, config: &str, paths: &[PathBuf]) -> App {
    let mut app = App::new(Config::parse(config).unwrap(), Clipboard::internal());
    app.load_user_files(&dir.join("config"));
    let args: Vec<FileArg> =
        paths.iter().map(|p| FileArg { path: p.clone(), line: None, column: None }).collect();
    app.open_args(&args);
    app
}

/// Tabs of every pane, the active one marked.
fn tabs(app: &App) -> Vec<Vec<String>> {
    let workspace = app.workspace();
    let names = |id| {
        let pane = workspace.pane_by_id(id).unwrap();
        let tabs = pane.views.iter().enumerate().map(|(i, v)| {
            let doc = workspace.document(v.doc);
            let name = doc
                .path()
                .map_or("-".into(), |p| p.file_name().unwrap().to_string_lossy().into_owned());
            if i == pane.active { name + "*" } else { name }
        });
        tabs.collect()
    };
    workspace.pane_ids().into_iter().map(names).collect()
}

/// Two panes: `a`, `b` on the left; `c` on the right, with the focus.
fn leave_something(dir: &Path) {
    let work = dir.join("work");
    let mut app = start(dir, "", std::slice::from_ref(&work));
    app.dispatch(Action::FocusEditor);
    let open = |app: &mut App, name: &str| {
        app.open_args(&[FileArg { path: dir.join("work").join(name), line: None, column: None }]);
    };
    open(&mut app, "a.txt");
    open(&mut app, "b.txt");
    app.doc_goto(2, 3);
    app.dispatch(Action::SplitRight);
    open(&mut app, "c.txt");
    app.dispatch(Action::ActivateTab(0));
    app.dispatch(Action::Close);
    app.shutdown();
}

#[test]
fn tabs_splits_and_cursors_come_back() {
    let dir = tmp("back");
    leave_something(&dir);
    let app = start(&dir, "", &[dir.join("work")]);
    assert_eq!(tabs(&app), [vec!["a.txt", "b.txt*"], vec!["c.txt*"]]);
    assert_eq!(app.workspace().active_pane(), app.workspace().pane_ids()[1]);
    let left = app.workspace().pane_by_id(app.workspace().pane_ids()[0]).unwrap();
    let doc = app.workspace().document(left.views[left.active].doc);
    assert_eq!(doc.line_col(doc.cursor()), (1, 2));
    assert!(app.explorer().is_some() && !app.explorer_focused());
}

#[test]
fn a_file_asked_for_is_added_on_top() {
    let dir = tmp("on-top");
    leave_something(&dir);
    let app = start(&dir, "", &[dir.join("work"), dir.join("work/a.txt")]);
    assert_eq!(tabs(&app)[1], ["c.txt", "a.txt*"]);
}

#[test]
fn it_can_be_turned_off() {
    let dir = tmp("off");
    leave_something(&dir);
    let app = start(&dir, "[editor]\nrestore_session = false\n", &[dir.join("work")]);
    assert_eq!(tabs(&app), [vec!["-*"]]);
}

#[test]
fn files_gone_since_are_left_out() {
    let dir = tmp("gone");
    leave_something(&dir);
    fs::remove_file(dir.join("work/c.txt")).unwrap();
    let app = start(&dir, "", &[dir.join("work")]);
    assert_eq!(tabs(&app), [vec!["a.txt", "b.txt*"]]);
}

#[test]
fn a_broken_session_file_is_ignored() {
    let dir = tmp("broken");
    leave_something(&dir);
    for entry in fs::read_dir(dir.join("config/sessions")).unwrap() {
        fs::write(entry.unwrap().path(), "{ not a session").unwrap();
    }
    let app = start(&dir, "", &[dir.join("work")]);
    assert_eq!(tabs(&app), [vec!["-*"]]);
}

#[test]
fn without_a_folder_nothing_is_kept() {
    let dir = tmp("files");
    let mut app = start(&dir, "", &[dir.join("work/a.txt")]);
    app.shutdown();
    assert!(!dir.join("config/sessions").exists());
}

#[test]
fn the_session_is_also_written_while_running() {
    let dir = tmp("tick");
    let mut app = start(&dir, "", &[dir.join("work"), dir.join("work/b.txt")]);
    app.tick();
    drop(app);
    let app = start(&dir, "", &[dir.join("work")]);
    assert_eq!(tabs(&app), [vec!["b.txt*"]]);
}
