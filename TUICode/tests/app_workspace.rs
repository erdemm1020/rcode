//! Explorer, file management, tabs, splits and palette.
use ratatui::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers as M, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::{Terminal, backend::TestBackend};
use rcode::app::{App, PromptKind};
use rcode::cli::FileArg;
use rcode::clipboard::Clipboard;
use rcode::config::Config;
use rcode::ui;
use std::{fs, path::Path, path::PathBuf};

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rcode-ws-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("a.txt"), "alpha\n").unwrap();
    fs::write(dir.join("b.txt"), "beta\n").unwrap();
    fs::write(dir.join("src/main.rs"), "fn main() {}\n").unwrap();
    rcode::workspace::identity(&dir)
}

fn app_on(paths: &[&Path]) -> App {
    let mut app = App::new(Config::default(), Clipboard::internal());
    let args: Vec<FileArg> =
        paths.iter().map(|p| FileArg { path: p.to_path_buf(), line: None, column: None }).collect();
    app.open_args(&args);
    app
}

fn key(app: &mut App, code: KeyCode, mods: M) {
    app.handle(Event::Key(KeyEvent::new(code, mods)));
}

fn press(app: &mut App, code: KeyCode) {
    key(app, code, M::NONE);
}

fn ctrl(app: &mut App, c: char) {
    key(app, KeyCode::Char(c), M::CONTROL);
}

fn typed(app: &mut App, s: &str) {
    s.chars().for_each(|c| press(app, KeyCode::Char(c)));
}

fn mouse(app: &mut App, kind: MouseEventKind, column: u16, row: u16) {
    app.handle(Event::Mouse(MouseEvent { kind, column, row, modifiers: M::NONE }));
}

fn click(app: &mut App, (column, row): (u16, u16)) {
    mouse(app, MouseEventKind::Down(MouseButton::Left), column, row);
    mouse(app, MouseEventKind::Up(MouseButton::Left), column, row);
}

fn draw(app: &mut App) -> Vec<String> {
    draw_sized(app, 100, 20)
}

fn draw_sized(app: &mut App, w: u16, h: u16) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
    terminal.draw(|f| ui::draw(f, app)).unwrap();
    let buffer = terminal.backend().buffer();
    (0..h).map(|y| (0..w).map(|x| buffer[(x, y)].symbol()).collect()).collect()
}

/// Screen cell of the first occurrence of `text`.
fn locate(screen: &[String], text: &str) -> (u16, u16) {
    screen
        .iter()
        .enumerate()
        .find_map(|(y, line)| {
            let at = line.find(text)?;
            Some((line[..at].chars().count() as u16, y as u16))
        })
        .unwrap_or_else(|| panic!("{text:?} not on screen: {screen:#?}"))
}

fn name(app: &App) -> String {
    app.doc().path().map_or(String::new(), |p| p.file_name().unwrap().to_string_lossy().into())
}

/// Moves the explorer selection to the entry called `wanted`.
fn select(app: &mut App, wanted: &str) {
    press(app, KeyCode::Home);
    for _ in 0..50 {
        if app.explorer().unwrap().selected().name == wanted {
            return;
        }
        press(app, KeyCode::Down);
    }
    panic!("no entry {wanted}");
}

fn replace_input(app: &mut App, text: &str) {
    while !app.prompt().unwrap().fields[0].text.is_empty() {
        press(app, KeyCode::Backspace);
    }
    typed(app, text);
}

#[test]
fn a_folder_argument_opens_the_explorer() {
    let dir = tmp("folder");
    let app = app_on(&[&dir]);
    assert!(app.explorer_focused());
    assert_eq!(app.explorer().unwrap().root(), dir);
    assert_eq!((app.tab_count(), app.doc().path()), (1, None));
    assert_eq!(app.status(), "");
}

#[test]
fn file_arguments_leave_the_explorer_hidden_until_asked() {
    let dir = tmp("hidden");
    let mut app = app_on(&[&dir.join("a.txt")]);
    assert!(app.explorer().is_none() && !app.explorer_focused());
    ctrl(&mut app, 'b');
    assert!(app.explorer().is_some() && app.explorer_focused());
    press(&mut app, KeyCode::Esc);
    assert!(app.explorer().is_some() && !app.explorer_focused());
    ctrl(&mut app, 'e');
    assert!(app.explorer_focused());
    ctrl(&mut app, 'b');
    assert!(app.explorer().is_none() && !app.explorer_focused());
}

#[test]
fn enter_opens_the_selected_file_and_gives_it_the_focus() {
    let dir = tmp("enter");
    let mut app = app_on(&[&dir]);
    select(&mut app, "b.txt");
    typed(&mut app, "zzz");
    assert_eq!(app.doc().text(), "", "typing in the tree must not edit text");
    press(&mut app, KeyCode::Enter);
    assert_eq!((name(&app).as_str(), app.explorer_focused()), ("b.txt", false));
}

#[test]
fn creating_a_file_and_a_folder_from_the_explorer() {
    let dir = tmp("create");
    let mut app = app_on(&[&dir]);
    select(&mut app, "src");
    typed(&mut app, "a");
    typed(&mut app, "new/x.rs");
    press(&mut app, KeyCode::Enter);
    assert!(dir.join("src/new/x.rs").is_file());
    assert_eq!((name(&app).as_str(), app.explorer_focused()), ("x.rs", false));
    assert_eq!(app.explorer().unwrap().selected().name, "x.rs");
    ctrl(&mut app, 'e');
    select(&mut app, "a.txt");
    typed(&mut app, "f");
    typed(&mut app, "docs");
    press(&mut app, KeyCode::Enter);
    assert!(dir.join("docs").is_dir());
    assert_eq!(app.explorer().unwrap().selected().name, "docs");
    typed(&mut app, "a");
    typed(&mut app, "x.rs");
    press(&mut app, KeyCode::Enter);
    ctrl(&mut app, 'e');
    typed(&mut app, "a");
    typed(&mut app, "x.rs");
    press(&mut app, KeyCode::Enter);
    assert!(app.status().contains("existe"), "{}", app.status());
}

#[test]
fn renaming_a_folder_moves_the_open_documents_with_it() {
    let dir = tmp("rename");
    let mut app = app_on(&[&dir, &dir.join("src/main.rs")]);
    typed(&mut app, "// ");
    ctrl(&mut app, 'e');
    select(&mut app, "src");
    typed(&mut app, "r");
    assert_eq!(app.prompt().unwrap().fields[0].text, "src");
    replace_input(&mut app, "lib");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.doc().path(), Some(dir.join("lib/main.rs").as_path()));
    press(&mut app, KeyCode::Esc);
    ctrl(&mut app, 's');
    assert!(app.prompt().is_none(), "a rename is not an external change");
    assert_eq!(fs::read_to_string(dir.join("lib/main.rs")).unwrap(), "// fn main() {}\n");
    assert!(!dir.join("src").exists());
}

#[test]
fn deleting_asks_then_closes_only_unmodified_tabs() {
    let dir = tmp("delete");
    let mut app = app_on(&[&dir, &dir.join("a.txt"), &dir.join("b.txt")]);
    typed(&mut app, "mine "); // a.txt is now modified
    ctrl(&mut app, 'e');
    select(&mut app, "b.txt");
    typed(&mut app, "d");
    typed(&mut app, "n");
    assert!(dir.join("b.txt").exists());
    typed(&mut app, "d");
    typed(&mut app, "o");
    assert!(!dir.join("b.txt").exists());
    assert_eq!(app.tab_count(), 1);
    select(&mut app, "a.txt");
    press(&mut app, KeyCode::Delete);
    typed(&mut app, "o");
    assert!(!dir.join("a.txt").exists());
    assert_eq!(app.doc().text(), "mine alpha\n");
}

#[test]
fn the_root_folder_cannot_be_renamed_or_deleted() {
    let dir = tmp("root");
    let mut app = app_on(&[&dir]);
    press(&mut app, KeyCode::Home);
    for c in ['r', 'd'] {
        press(&mut app, KeyCode::Char(c));
        assert!(app.prompt().is_none());
        assert!(!app.status().is_empty());
    }
}

#[test]
fn the_palette_filters_and_runs_a_command() {
    let mut app = app_on(&[]);
    press(&mut app, KeyCode::F(1));
    typed(&mut app, "enreg");
    assert_eq!(app.doc().text(), "");
    press(&mut app, KeyCode::Enter);
    assert!(app.palette().is_none());
    assert!(matches!(app.prompt().map(|p| &p.kind), Some(PromptKind::SaveAs)));
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::F(1));
    press(&mut app, KeyCode::Down);
    assert_eq!(app.palette().unwrap().selected, 1);
    press(&mut app, KeyCode::Esc);
    assert!(app.palette().is_none() && app.prompt().is_none());
}

#[test]
fn file_commands_from_the_editor_apply_to_the_open_file() {
    let dir = tmp("palette-file");
    let mut app = app_on(&[&dir.join("a.txt")]);
    press(&mut app, KeyCode::F(1));
    typed(&mut app, "supprimer");
    press(&mut app, KeyCode::Enter);
    typed(&mut app, "o");
    assert!(!dir.join("a.txt").exists());
    assert_eq!(app.doc().path(), None);
}

#[test]
fn ctrl_o_on_a_folder_shows_it_in_the_explorer() {
    let dir = tmp("ctrl-o");
    let mut app = app_on(&[]);
    ctrl(&mut app, 'o');
    app.handle(Event::Paste(dir.display().to_string()));
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.explorer().unwrap().root(), dir);
    assert!(app.explorer_focused());
}

#[test]
fn splits_show_the_same_text_and_close_without_asking() {
    let dir = tmp("split");
    let mut app = app_on(&[&dir.join("a.txt")]);
    ctrl(&mut app, '\\');
    typed(&mut app, "new ");
    let screen = draw(&mut app);
    assert_eq!(screen[1].matches("new alpha").count(), 2, "{screen:#?}");
    ctrl(&mut app, 'w');
    assert!(app.prompt().is_none());
    assert_eq!(app.workspace().pane_ids().len(), 1);
    ctrl(&mut app, 'w');
    assert!(app.prompt().is_some(), "last view of a modified file");
}

#[test]
fn closing_a_pane_with_unsaved_text_asks() {
    let mut app = app_on(&[]);
    ctrl(&mut app, ']');
    ctrl(&mut app, 'n');
    typed(&mut app, "x");
    press(&mut app, KeyCode::F(1));
    typed(&mut app, "fermer le panneau");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.workspace().pane_ids().len(), 2);
    typed(&mut app, "o");
    assert_eq!(app.workspace().pane_ids().len(), 1);
}

#[test]
fn clicking_tabs_switches_and_closes_them() {
    let dir = tmp("tabs");
    let mut app = app_on(&[&dir.join("a.txt"), &dir.join("b.txt")]);
    let screen = draw(&mut app);
    click(&mut app, locate(&screen, "b.txt"));
    assert_eq!(name(&app), "b.txt");
    typed(&mut app, "!");
    let screen = draw(&mut app);
    assert!(screen[0].contains('●'), "{}", screen[0]);
    // The cross of the first tab.
    let (x, y) = locate(&screen, "×");
    click(&mut app, (x, y));
    assert_eq!((app.tab_count(), name(&app).as_str()), (1, "b.txt"));
}

#[test]
fn clicking_another_pane_focuses_it_and_places_the_cursor() {
    let dir = tmp("pane-click");
    let mut app = app_on(&[&dir.join("a.txt")]);
    ctrl(&mut app, '\\');
    let right = app.workspace().active_pane();
    let screen = draw(&mut app);
    let (x, y) = locate(&screen, "alpha"); // left pane
    click(&mut app, (x + 3, y));
    assert_ne!(app.workspace().active_pane(), right);
    assert_eq!(app.doc().cursor(), 3);
}

#[test]
fn clicking_the_explorer_and_the_palette() {
    let dir = tmp("clicks");
    let mut app = app_on(&[&dir]);
    let screen = draw(&mut app);
    click(&mut app, locate(&screen, "src"));
    let screen = draw(&mut app);
    click(&mut app, locate(&screen, "main.rs"));
    assert_eq!((name(&app).as_str(), app.explorer_focused()), ("main.rs", false));
    press(&mut app, KeyCode::F(1));
    let screen = draw(&mut app);
    click(&mut app, locate(&screen, "diviser à droite"));
    assert_eq!(app.workspace().pane_ids().len(), 2);
    press(&mut app, KeyCode::F(1));
    draw(&mut app);
    click(&mut app, (0, 19)); // outside: closes it
    assert!(app.palette().is_none());
}

#[test]
fn icons_can_be_disabled() {
    let dir = tmp("icons");
    let private = |screen: &[String]| {
        screen.iter().flat_map(|l| l.chars()).any(|c| ('\u{e000}'..'\u{f8ff}').contains(&c))
    };
    let mut app = app_on(&[&dir, &dir.join("a.txt")]);
    assert!(private(&draw(&mut app)));
    let mut config = Config::default();
    config.ui.icons = false;
    let mut app = App::new(config, Clipboard::internal());
    app.open_args(&[FileArg { path: dir, line: None, column: None }]);
    let screen = draw(&mut app);
    assert!(!private(&screen) && screen.iter().any(|l| l.contains("▸ src")), "{screen:#?}");
}

#[test]
fn every_panel_survives_tiny_terminals() {
    let dir = tmp("tiny");
    let mut app = app_on(&[&dir, &dir.join("a.txt")]);
    for _ in 0..4 {
        ctrl(&mut app, '\\');
        ctrl(&mut app, ']');
    }
    for (w, h) in [(0, 0), (1, 1), (3, 2), (12, 4), (40, 6)] {
        draw_sized(&mut app, w, h);
        press(&mut app, KeyCode::F(1));
        draw_sized(&mut app, w, h);
        press(&mut app, KeyCode::Esc);
    }
}

#[test]
fn a_pane_scrolled_past_text_deleted_elsewhere_still_shows_it() {
    let mut app = app_on(&[]);
    app.handle(Event::Paste("line\n".repeat(100)));
    draw(&mut app);
    ctrl(&mut app, '\\');
    ctrl(&mut app, 'a');
    app.handle(Event::Paste("only".into()));
    let screen = draw(&mut app);
    assert_eq!(screen[1].matches("only").count(), 2, "{screen:#?}");
    // Focusing it and clicking must agree with what is drawn.
    click(&mut app, locate(&screen, "only"));
    assert_eq!(app.doc().line_col(app.doc().cursor()), (0, 0));
}

#[test]
fn splitting_also_works_with_function_keys() {
    let mut app = app_on(&[]);
    press(&mut app, KeyCode::F(7));
    press(&mut app, KeyCode::F(8));
    assert_eq!(app.workspace().pane_ids().len(), 3);
}

fn drag(app: &mut App, from: (u16, u16), to: (u16, u16)) {
    mouse(app, MouseEventKind::Down(MouseButton::Left), from.0, from.1);
    mouse(app, MouseEventKind::Drag(MouseButton::Left), to.0, to.1);
    mouse(app, MouseEventKind::Up(MouseButton::Left), to.0, to.1);
}

/// Column of the first vertical line on a row.
fn line_at(screen: &[String], row: usize) -> u16 {
    screen[row].chars().position(|c| c == '│').unwrap() as u16
}

#[test]
fn the_explorer_is_resized_by_dragging_its_edge() {
    let dir = tmp("resize-tree");
    let mut app = app_on(&[&dir, &dir.join("a.txt")]);
    let edge = line_at(&draw(&mut app), 5);
    assert_eq!(edge, 30);
    drag(&mut app, (edge, 5), (45, 8));
    assert_eq!(line_at(&draw(&mut app), 5), 45);
    drag(&mut app, (45, 5), (0, 5));
    assert_eq!(line_at(&draw(&mut app), 5), 10, "a minimum width remains");
    drag(&mut app, (10, 5), (99, 5));
    assert!(line_at(&draw(&mut app), 5) <= 80, "the editor keeps some room");
    assert_eq!(app.doc().selection(), None, "dragging an edge selects no text");
}

#[test]
fn split_panes_are_resized_with_the_mouse() {
    let dir = tmp("resize-split");
    let mut app = app_on(&[&dir.join("a.txt")]);
    press(&mut app, KeyCode::F(7));
    let edge = line_at(&draw(&mut app), 5);
    drag(&mut app, (edge, 5), (70, 5));
    assert_eq!(line_at(&draw(&mut app), 5), 70);
    press(&mut app, KeyCode::F(8)); // stack under the right pane
    let screen = draw(&mut app);
    let bar = (1..19).find(|&y| screen[y].matches("a.txt").count() == 1).unwrap() as u16;
    // Grab the lower tab bar beyond its only tab.
    drag(&mut app, (95, bar), (95, 5));
    assert!(draw(&mut app)[5].contains("a.txt"));
}

#[test]
fn keys_resize_whatever_has_the_focus() {
    let dir = tmp("resize-keys");
    let mut app = app_on(&[&dir, &dir.join("a.txt")]);
    draw(&mut app);
    ctrl(&mut app, 'e');
    key(&mut app, KeyCode::Right, M::CONTROL | M::ALT);
    assert_eq!(line_at(&draw(&mut app), 5), 34);
    ctrl(&mut app, 'e');
    press(&mut app, KeyCode::F(7));
    let screen = draw(&mut app);
    let before = screen[5].chars().enumerate().filter(|c| c.1 == '│').last().unwrap().0;
    key(&mut app, KeyCode::Right, M::CONTROL | M::ALT);
    let screen = draw(&mut app);
    let after = screen[5].chars().enumerate().filter(|c| c.1 == '│').last().unwrap().0;
    assert_eq!(after, before - 4);
}
