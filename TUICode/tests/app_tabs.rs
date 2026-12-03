//! Moving tabs, with the mouse and the keyboard.
use ratatui::crossterm::event::{
    Event, KeyModifiers as M, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::{Terminal, backend::TestBackend};
use rcode::action::Action;
use rcode::app::App;
use rcode::cli::FileArg;
use rcode::clipboard::Clipboard;
use rcode::config::Config;
use rcode::ui;
use std::fs;

fn app_with(name: &str, files: &[&str]) -> App {
    let dir = std::env::temp_dir().join(format!("rcode-tabs-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let args: Vec<FileArg> = files
        .iter()
        .map(|f| {
            fs::write(dir.join(f), "text\n").unwrap();
            FileArg { path: dir.join(f), line: None, column: None }
        })
        .collect();
    let mut app = App::new(Config::default(), Clipboard::internal());
    app.open_args(&args);
    app
}

/// File names of the tabs of the focused pane, the active one marked.
fn tabs(app: &App) -> Vec<String> {
    let pane = app.workspace().pane();
    let names = pane.views.iter().enumerate().map(|(i, v)| {
        let path = app.workspace().document(v.doc).path().unwrap();
        let mark = if i == pane.active { "*" } else { "" };
        format!("{}{mark}", path.file_name().unwrap().to_string_lossy())
    });
    names.collect()
}

fn lines(app: &mut App) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(120, 20)).unwrap();
    terminal.draw(|f| ui::draw(f, app)).unwrap();
    let buffer = terminal.backend().buffer().clone();
    (0..20).map(|y| (0..120).map(|x| buffer[(x, y)].symbol()).collect()).collect()
}

/// Column of the `nth` appearance of `name` in the tab bar.
fn column(app: &mut App, name: &str, nth: usize) -> u16 {
    let bar = lines(app)[0].clone();
    let (at, _) = bar.match_indices(name).nth(nth).unwrap_or_else(|| panic!("{name}: {bar}"));
    bar[..at].chars().count() as u16
}

fn mouse(app: &mut App, kind: MouseEventKind, column: u16) {
    app.handle(Event::Mouse(MouseEvent { kind, column, row: 0, modifiers: M::NONE }));
    lines(app);
}

fn drag(app: &mut App, from: u16, to: u16) {
    mouse(app, MouseEventKind::Down(MouseButton::Left), from);
    mouse(app, MouseEventKind::Drag(MouseButton::Left), to);
    // The pointer resting there moves nothing more.
    mouse(app, MouseEventKind::Drag(MouseButton::Left), to);
    mouse(app, MouseEventKind::Up(MouseButton::Left), to);
}

#[test]
fn a_tab_dragged_over_another_takes_its_place() {
    let mut app = app_with("order", &["a.txt", "bb-longer-name.txt", "c.txt"]);
    assert_eq!(tabs(&app), ["a.txt*", "bb-longer-name.txt", "c.txt"]);
    let (a, c) = (column(&mut app, "a.txt", 0), column(&mut app, "c.txt", 0));
    drag(&mut app, a, c + 4);
    assert_eq!(tabs(&app), ["bb-longer-name.txt", "c.txt", "a.txt*"]);
    let (b, a) = (column(&mut app, "bb-longer-name", 0), column(&mut app, "a.txt", 0));
    drag(&mut app, a, b + 1);
    assert_eq!(tabs(&app), ["a.txt*", "bb-longer-name.txt", "c.txt"]);
}

#[test]
fn a_click_alone_does_not_move_a_tab() {
    let mut app = app_with("click", &["a.txt", "b.txt"]);
    let b = column(&mut app, "b.txt", 0);
    mouse(&mut app, MouseEventKind::Down(MouseButton::Left), b);
    mouse(&mut app, MouseEventKind::Up(MouseButton::Left), b);
    mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), 0);
    assert_eq!(tabs(&app), ["a.txt", "b.txt*"]);
}

#[test]
fn a_tab_can_go_to_another_pane() {
    let mut app = app_with("panes", &["a.txt", "b.txt"]);
    app.dispatch(Action::SplitRight);
    // The right pane shows a.txt; open its second file by moving b there.
    app.dispatch(Action::FocusPane(app.workspace().pane_ids()[0]));
    app.dispatch(Action::ActivateTab(1));
    let from = column(&mut app, "b.txt", 0);
    let to = column(&mut app, "a.txt", 1);
    drag(&mut app, from, to + 12);
    assert_eq!(app.workspace().active_pane(), app.workspace().pane_ids()[1]);
    assert_eq!(tabs(&app), ["a.txt", "b.txt*"]);
    app.dispatch(Action::PrevPane);
    assert_eq!(tabs(&app), ["a.txt*"]);
}

#[test]
fn the_keyboard_moves_the_active_tab() {
    let mut app = app_with("keys", &["a.txt", "b.txt"]);
    app.dispatch(Action::MoveTabRight);
    assert_eq!(tabs(&app), ["b.txt", "a.txt*"]);
    app.dispatch(Action::MoveTabRight);
    assert_eq!(tabs(&app), ["b.txt", "a.txt*"]);
    app.dispatch(Action::MoveTabLeft);
    assert_eq!(tabs(&app), ["a.txt*", "b.txt"]);
}
