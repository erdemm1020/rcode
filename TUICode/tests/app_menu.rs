//! The context menu, opened by the right button or Shift+F10.
use ratatui::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers as M, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::{Terminal, backend::TestBackend, buffer::Buffer};
use rcode::app::{App, PromptKind};
use rcode::cli::FileArg;
use rcode::clipboard::Clipboard;
use rcode::config::Config;
use rcode::ui;
use std::{fs, path::Path, path::PathBuf};

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rcode-menu-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("a.txt"), "alpha beta\nsecond\n").unwrap();
    fs::write(dir.join("b.txt"), "other\n").unwrap();
    fs::write(dir.join("c.txt"), "third\n").unwrap();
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

fn draw(app: &mut App) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(90, 24)).unwrap();
    terminal.draw(|f| ui::draw(f, app)).unwrap();
    terminal.backend().buffer().clone()
}

fn lines(buffer: &Buffer) -> Vec<String> {
    (0..buffer.area.height)
        .map(|y| (0..buffer.area.width).map(|x| buffer[(x, y)].symbol()).collect())
        .collect()
}

#[track_caller]
fn locate(app: &mut App, text: &str) -> (u16, u16) {
    let screen = lines(&draw(app));
    screen
        .iter()
        .enumerate()
        .find_map(|(y, line)| {
            let at = line.find(text)?;
            Some((line[..at].chars().count() as u16, y as u16))
        })
        .unwrap_or_else(|| panic!("{text:?} not on screen: {screen:#?}"))
}

fn mouse(app: &mut App, kind: MouseEventKind, (column, row): (u16, u16), modifiers: M) {
    app.handle(Event::Mouse(MouseEvent { kind, column, row, modifiers }));
}

fn button(app: &mut App, button: MouseButton, at: (u16, u16)) {
    mouse(app, MouseEventKind::Down(button), at, M::NONE);
    mouse(app, MouseEventKind::Up(button), at, M::NONE);
}

#[track_caller]
fn right_click(app: &mut App, text: &str) {
    let at = locate(app, text);
    button(app, MouseButton::Right, at);
}

/// Opens nothing: clicks an entry of the menu on screen.
#[track_caller]
fn choose(app: &mut App, entry: &str) {
    assert!(app.menu().is_some(), "no menu");
    let at = locate(app, entry);
    button(app, MouseButton::Left, at);
}

fn selected(app: &App) -> String {
    app.menu().unwrap().label().unwrap_or("").to_string()
}

fn name(app: &App) -> String {
    app.doc().path().map_or(String::new(), |p| p.file_name().unwrap().to_string_lossy().into())
}

#[test]
fn a_right_click_in_the_text_places_the_cursor_and_offers_commands() {
    let dir = tmp("text");
    let mut app = app_on(&[&dir.join("a.txt")]);
    right_click(&mut app, "second");
    assert_eq!(app.doc().line_col(app.doc().cursor()), (1, 0));
    let screen = lines(&draw(&mut app)).join("\n");
    for entry in ["Aller à la définition", "Copier", "Coller", "Chercher", "F12", "Ctrl+C"] {
        assert!(screen.contains(entry), "{entry}: {screen}");
    }
    choose(&mut app, "Tout sélectionner");
    assert!(app.menu().is_none());
    assert_eq!(app.doc().selected_text().as_deref(), Some("alpha beta\nsecond\n"));
}

#[test]
fn a_right_click_inside_the_selection_keeps_it() {
    let dir = tmp("selection");
    let mut app = app_on(&[&dir.join("a.txt")]);
    let at = locate(&mut app, "beta");
    button(&mut app, MouseButton::Left, at);
    button(&mut app, MouseButton::Left, at);
    assert_eq!(app.doc().selected_text().as_deref(), Some("beta"));
    right_click(&mut app, "beta");
    choose(&mut app, "Couper");
    assert_eq!(app.doc().text(), "alpha \nsecond\n");
    right_click(&mut app, "second");
    choose(&mut app, "Coller");
    assert_eq!(app.doc().text(), "alpha \nbetasecond\n");
}

#[test]
fn the_menu_is_driven_by_the_keyboard() {
    let dir = tmp("keys");
    let mut app = app_on(&[&dir.join("a.txt")]);
    key(&mut app, KeyCode::F(10), M::SHIFT);
    assert_eq!(selected(&app), "Aller à la définition");
    // What needs a language server is greyed out and skipped.
    press(&mut app, KeyCode::Down);
    assert_eq!(selected(&app), "Annuler");
    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Up);
    assert_eq!(selected(&app), "Commandes…", "it goes round");
    press(&mut app, KeyCode::Enter);
    assert!(app.menu().is_none() && app.palette().is_some());
    press(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::F(10), M::SHIFT);
    press(&mut app, KeyCode::Char('x'));
    assert!(app.menu().is_some(), "typing does nothing");
    press(&mut app, KeyCode::Esc);
    assert!(app.menu().is_none());
    assert_eq!(app.doc().text(), "alpha beta\nsecond\n");
}

#[test]
fn clicking_outside_closes_and_the_pointer_selects() {
    let dir = tmp("outside");
    let mut app = app_on(&[&dir.join("a.txt")]);
    right_click(&mut app, "alpha");
    let over = locate(&mut app, "Copier");
    mouse(&mut app, MouseEventKind::Moved, over, M::NONE);
    assert_eq!(selected(&app), "Copier");
    draw(&mut app);
    button(&mut app, MouseButton::Left, (88, 22));
    assert!(app.menu().is_none());
    assert_eq!(app.doc().cursor(), 0, "the click did nothing else");
}

#[test]
fn the_menu_stays_on_the_screen() {
    let dir = tmp("corner");
    let mut app = app_on(&[&dir.join("a.txt")]);
    draw(&mut app);
    button(&mut app, MouseButton::Right, (89, 22));
    let screen = lines(&draw(&mut app)).join("\n");
    assert!(screen.contains("Aller à la définition") && screen.contains("Commandes…"), "{screen}");
}

#[test]
fn tabs_have_their_own_menu() {
    let dir = tmp("tabs");
    let files = [dir.join("a.txt"), dir.join("b.txt"), dir.join("c.txt")];
    let mut app = app_on(&[&files[0], &files[1], &files[2]]);
    // `b` is modified: closing the others must not lose it.
    let at = locate(&mut app, "b.txt");
    button(&mut app, MouseButton::Left, at);
    press(&mut app, KeyCode::Char('!'));
    right_click(&mut app, "c.txt");
    assert_eq!(name(&app), "c.txt");
    choose(&mut app, "Fermer les autres");
    assert_eq!((app.tab_count(), name(&app).as_str()), (2, "c.txt"));
    assert!(app.status().contains("modifié"), "{}", app.status());
    right_click(&mut app, "c.txt");
    choose(&mut app, "Diviser à droite");
    assert_eq!(app.workspace().pane_ids().len(), 2);
}

#[test]
fn explorer_entries_have_their_own_menu() {
    let dir = tmp("tree");
    let mut app = app_on(&[&dir, &dir.join("a.txt")]);
    right_click(&mut app, "src");
    choose(&mut app, "Nouveau fichier");
    let kind = &app.prompt().expect("a name is asked").kind;
    assert!(matches!(kind, PromptKind::NewFile(base) if base.ends_with("src")));
    press(&mut app, KeyCode::Esc);

    right_click(&mut app, "b.txt");
    choose(&mut app, "Copier le chemin relatif");
    let at = locate(&mut app, "alpha");
    button(&mut app, MouseButton::Left, at);
    key(&mut app, KeyCode::Char('v'), M::CONTROL);
    assert!(app.doc().text().starts_with("b.txtalpha"), "{}", app.doc().text());

    right_click(&mut app, "c.txt");
    choose(&mut app, "Supprimer");
    assert!(matches!(app.prompt().unwrap().kind, PromptKind::Confirm(_)));
    press(&mut app, KeyCode::Esc);
    assert!(dir.join("c.txt").exists());

    right_click(&mut app, "c.txt");
    choose(&mut app, "Ouvrir à droite");
    assert_eq!((app.workspace().pane_ids().len(), name(&app).as_str()), (2, "c.txt"));
}

#[test]
fn a_right_click_with_control_follows_the_link() {
    // Some macOS terminals send Ctrl+click as the right button.
    let dir = tmp("control");
    fs::write(dir.join("a.md"), "[suite](b.txt)\n").unwrap();
    let mut app = app_on(&[&dir.join("a.md")]);
    let (x, y) = locate(&mut app, "b.txt");
    mouse(&mut app, MouseEventKind::Down(MouseButton::Right), (x + 1, y), M::CONTROL);
    assert!(app.menu().is_none());
    assert_eq!(name(&app), "b.txt");
}
