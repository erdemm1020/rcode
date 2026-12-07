//! The theme market: the catalogue, installing, using, removing, updating.
use ratatui::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers as M, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::style::Color;
use ratatui::{Terminal, backend::TestBackend};
use rcode::action::Action;
use rcode::app::{App, ThemeState};
use rcode::clipboard::Clipboard;
use rcode::config::Config;
use rcode::market;
use rcode::theme::Theme;
use rcode::ui;
use std::{fs, path::Path, path::PathBuf};

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rcode-market-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn app_in(folder: &Path) -> App {
    let mut app = App::new(Config::default(), Clipboard::internal());
    app.load_user_files(folder);
    app
}

fn press(app: &mut App, code: KeyCode) {
    app.handle(Event::Key(KeyEvent::new(code, M::NONE)));
}

fn type_in(app: &mut App, text: &str) {
    text.chars().for_each(|c| press(app, KeyCode::Char(c)));
}

fn screen(app: &mut App) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
    terminal.draw(|f| ui::draw(f, app)).unwrap();
    let buffer = terminal.backend().buffer().clone();
    (0..buffer.area.height)
        .map(|y| (0..buffer.area.width).map(|x| buffer[(x, y)].symbol()).collect())
        .collect()
}

/// Opens the market and leaves only the theme wanted in the list.
fn select(app: &mut App, name: &str) {
    if app.market().is_some() {
        app.dispatch(Action::MarketClose);
    }
    app.dispatch(Action::ThemeMarket);
    press(app, KeyCode::Char('/'));
    type_in(app, name);
    assert_eq!(app.market_rows()[0].name, name);
}

fn state(app: &App, name: &str) -> ThemeState {
    app.market_rows().iter().find(|r| r.name == name).expect(name).state
}

fn contrast(a: Color, b: Color) -> f64 {
    let light = |c: Color| {
        let Color::Rgb(r, g, b) = c else { panic!("not RGB: {c:?}") };
        let channel = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
    };
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[test]
fn the_catalogue_offers_thirty_readable_themes() {
    let catalogue = market::catalogue();
    assert!(catalogue.len() >= 30, "{}", catalogue.len());
    let dir = tmp("catalogue");
    let mut names: Vec<&str> = catalogue.iter().map(|e| e.name.as_str()).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), catalogue.len(), "unique names");
    for entry in &catalogue {
        assert!(market::valid_name(&entry.name), "{}", entry.name);
        assert!(!entry.title.is_empty() && !entry.after.is_empty() && !entry.licence.is_empty());
        let text = market::bundled(&entry.name).expect(&entry.name);
        fs::write(dir.join(format!("{}.toml", entry.name)), text).unwrap();
        let (theme, error) = Theme::load(&entry.name, Some(&dir));
        assert_eq!(error, None, "{}", entry.name);
        let (fg, bg) = (theme.text.fg.unwrap(), theme.text.bg.unwrap());
        assert!(contrast(fg, bg) >= 4.0, "{}: text {:.1}", entry.name, contrast(fg, bg));
        let focus = theme.panel_focused;
        assert!(contrast(focus.fg.unwrap(), focus.bg.unwrap()) >= 3.0, "{}: focus", entry.name);
        assert_eq!(contrast(bg, Color::Rgb(0, 0, 0)) < 5.0, entry.dark, "{}: dark", entry.name);
        for capture in ["keyword", "string", "comment", "function", "type", "number"] {
            let colour = theme.syntax(capture).fg.unwrap();
            assert!(contrast(colour, bg) >= 1.8, "{}: {capture}", entry.name);
        }
    }
}

#[test]
fn the_market_lists_every_theme() {
    let mut app = app_in(&tmp("list"));
    app.dispatch(Action::ThemeMarket);
    let rows = app.market_rows();
    assert!(rows.len() >= 33, "builtins and catalogue");
    assert_eq!(state(&app, "one-dark"), ThemeState::Used);
    assert_eq!(state(&app, "one-light"), ThemeState::Included);
    assert_eq!(state(&app, "dracula"), ThemeState::Available);
    let text = screen(&mut app).join("\n");
    for wanted in ["Marché des thèmes", "One Dark", "Dracula", "Aperçu", "installer"] {
        assert!(text.contains(wanted), "{wanted}\n{text}");
    }
    press(&mut app, KeyCode::Char('q'));
    assert!(app.market().is_none());
}

#[test]
fn enter_installs_a_theme_and_uses_it() {
    let dir = tmp("install");
    let mut app = app_in(&dir);
    select(&mut app, "dracula");
    assert!(!dir.join("themes/dracula.toml").exists());
    press(&mut app, KeyCode::Enter);
    assert!(dir.join("themes/dracula.toml").exists());
    assert_eq!(app.config().ui.theme, "dracula");
    assert_eq!(app.theme().text.bg, Some(Color::Rgb(0x28, 0x2a, 0x36)));
    assert_eq!(state(&app, "dracula"), ThemeState::Used);
    let saved = fs::read_to_string(dir.join("config.toml")).unwrap();
    assert!(saved.contains("theme = \"dracula\""), "{saved}");
}

#[test]
fn a_theme_can_be_installed_without_being_used() {
    let dir = tmp("only");
    let mut app = app_in(&dir);
    app.dispatch(Action::ThemeMarket);
    let row = app.market_rows().iter().position(|r| r.name == "nord").unwrap();
    app.dispatch(Action::MarketRow(row));
    press(&mut app, KeyCode::Char('i'));
    assert_eq!(state(&app, "nord"), ThemeState::Installed);
    assert_eq!(app.config().ui.theme, "one-dark");
}

#[test]
fn removing_asks_twice_and_leaves_the_theme_in_use() {
    let dir = tmp("remove");
    let mut app = app_in(&dir);
    select(&mut app, "nord");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Delete);
    assert!(dir.join("themes/nord.toml").exists(), "first press only warns");
    assert!(app.status().contains("Suppr"), "{}", app.status());
    press(&mut app, KeyCode::Delete);
    assert!(!dir.join("themes/nord.toml").exists());
    assert_eq!(app.config().ui.theme, "one-dark");
    assert_eq!(state(&app, "nord"), ThemeState::Available);
    // What comes with the editor stays.
    press(&mut app, KeyCode::Esc);
    select(&mut app, "one-light");
    press(&mut app, KeyCode::Delete);
    press(&mut app, KeyCode::Delete);
    assert_eq!(state(&app, "one-light"), ThemeState::Included);
}

#[test]
fn a_theme_of_the_user_is_never_overwritten() {
    let dir = tmp("mine");
    fs::create_dir_all(dir.join("themes")).unwrap();
    let mine = "[ui]\ntext = { fg = \"#ffffff\", bg = \"#000000\" }\n";
    fs::write(dir.join("themes/dracula.toml"), mine).unwrap();
    fs::write(dir.join("themes/perso.toml"), mine).unwrap();
    let mut app = app_in(&dir);
    app.dispatch(Action::ThemeMarket);
    assert_eq!(state(&app, "perso"), ThemeState::Installed);
    select(&mut app, "dracula");
    press(&mut app, KeyCode::Enter);
    assert_eq!(fs::read_to_string(dir.join("themes/dracula.toml")).unwrap(), mine);
    assert_eq!(app.theme().text.bg, Some(Color::Rgb(0, 0, 0)));
}

const INDEX: &str = "[[theme]]\nname = \"fresh\"\ntitle = \"Fresh\"\ndark = true\n\
                     after = \"quelqu'un\"\nlicence = \"MIT\"\n\
                     [[theme]]\nname = \"../evil\"\ntitle = \"Evil\"\ndark = true\n\
                     after = \"x\"\nlicence = \"MIT\"\n\
                     [[theme]]\nname = \"broken\"\ntitle = \"Broken\"\ndark = true\n\
                     after = \"x\"\nlicence = \"MIT\"\n";

#[test]
fn the_market_can_be_updated_online() {
    let dir = tmp("online");
    let mut app = app_in(&dir);
    app.set_theme_source(std::sync::Arc::new(|file: &str| match file {
        "index.toml" => Ok(INDEX.to_string()),
        "fresh.toml" => Ok("[ui]\ntext = { fg = \"#eeeeee\", bg = \"#111111\" }\n".into()),
        "broken.toml" => Ok("[ui]\ntext = \"not a colour\"\n".into()),
        other => Err(format!("absent : {other}")),
    }));
    app.dispatch(Action::ThemeMarket);
    let before = app.market_rows().len();
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(app.market_rows().len(), before + 2, "{}", app.status());
    assert!(app.market_rows().iter().all(|r| !r.name.contains("evil")));
    press(&mut app, KeyCode::Esc);
    select(&mut app, "broken");
    press(&mut app, KeyCode::Enter);
    assert!(!dir.join("themes/broken.toml").exists(), "an invalid theme is refused");
    assert_eq!(app.config().ui.theme, "one-dark");
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Esc);
    select(&mut app, "fresh");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.theme().text.bg, Some(Color::Rgb(0x11, 0x11, 0x11)));
}

#[test]
fn a_failed_update_keeps_the_catalogue() {
    let mut app = app_in(&tmp("offline"));
    app.set_theme_source(std::sync::Arc::new(|_: &str| Err("pas de réseau".to_string())));
    app.dispatch(Action::ThemeMarket);
    let before = app.market_rows().len();
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(app.market_rows().len(), before);
    assert!(app.status().contains("pas de réseau"), "{}", app.status());
}

#[test]
fn the_mouse_selects_installs_and_closes() {
    let dir = tmp("mouse");
    let mut app = app_in(&dir);
    app.dispatch(Action::ThemeMarket);
    let lines = screen(&mut app);
    let (y, line) = lines.iter().enumerate().find(|(_, l)| l.contains("Dracula")).unwrap();
    let x = line[..line.find("Dracula").unwrap()].chars().count() as u16;
    let click = |app: &mut App, x: u16, y: u16| {
        app.handle(Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: x,
            row: y,
            modifiers: M::NONE,
        }));
    };
    click(&mut app, x, y as u16);
    let selected = app.market().unwrap().row;
    assert_eq!(app.market_rows()[selected].name, "dracula");
    screen(&mut app);
    // A second click on the selected theme installs and uses it.
    click(&mut app, x, y as u16);
    assert_eq!(app.config().ui.theme, "dracula");
    screen(&mut app);
    click(&mut app, 0, 0);
    assert!(app.market().is_none());
}
