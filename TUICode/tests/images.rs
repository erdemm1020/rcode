//! Images in tabs, drawn with half blocks so that no terminal support is needed.
use image::{DynamicImage, Rgb, RgbImage};
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers as M};
use ratatui::style::Color;
use ratatui::{Terminal, backend::TestBackend, buffer::Buffer};
use rcode::app::{App, Message};
use rcode::cli::FileArg;
use rcode::clipboard::Clipboard;
use rcode::config::Config;
use rcode::images::{Picker, decode, is_image};
use rcode::ui;
use std::sync::mpsc::{Receiver, channel};
use std::{fs, path::Path, path::PathBuf, time::Duration, time::Instant};

const RED: Color = Color::Rgb(255, 0, 0);
const BLUE: Color = Color::Rgb(0, 0, 255);

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rcode-img-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    rcode::workspace::identity(&dir)
}

/// A plain picture, in the format of the extension.
fn picture(path: &Path, width: u32, height: u32, color: [u8; 3]) {
    let image = RgbImage::from_pixel(width, height, Rgb(color));
    DynamicImage::ImageRgb8(image).save(path).unwrap();
}

struct Setup {
    app: App,
    messages: Receiver<Message>,
}

fn start_with(path: &Path, config: Config) -> Setup {
    let mut app = App::new(config, Clipboard::internal());
    let (sender, messages) = channel();
    app.attach(sender);
    app.open_args(&[FileArg { path: path.into(), line: None, column: None }]);
    Setup { app, messages }
}

fn start(path: &Path) -> Setup {
    let mut s = start_with(path, Config::default());
    s.app.set_picker(Picker::halfblocks());
    s
}

impl Setup {
    fn draw_sized(&mut self, width: u16, height: u16) -> Buffer {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|f| ui::draw(f, &mut self.app)).unwrap();
        terminal.backend().buffer().clone()
    }

    /// Draws until every picture asked for has arrived.
    #[track_caller]
    fn show(&mut self) -> Buffer {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let buffer = self.draw_sized(80, 24);
            if !self.app.images_busy() {
                return buffer;
            }
            assert!(Instant::now() < deadline, "the picture never came");
            if let Ok(message) = self.messages.recv_timeout(Duration::from_millis(20)) {
                self.app.receive(message);
            }
        }
    }

    fn key(&mut self, code: KeyCode, mods: M) {
        self.app.handle(Event::Key(KeyEvent::new(code, mods)));
    }
}

/// Cells showing a colour, whether as foreground or background.
fn painted(buffer: &Buffer, color: Color) -> Vec<(u16, u16)> {
    buffer
        .area
        .positions()
        .filter(|&p| buffer[p].fg == color || buffer[p].bg == color)
        .map(|p| (p.x, p.y))
        .collect()
}

fn text(buffer: &Buffer) -> String {
    buffer.content.iter().map(|c| c.symbol()).collect()
}

#[test]
fn supported_formats_are_recognised_and_decoded() {
    for name in ["a.png", "a.JPG", "a.jpeg", "a.gif", "a.webp", "a.bmp"] {
        assert!(is_image(Path::new(name)), "{name}");
    }
    assert!(!is_image(Path::new("a.svg")) && !is_image(Path::new("png")));
    let dir = tmp("formats");
    for name in ["a.png", "a.jpg", "a.gif", "a.webp", "a.bmp"] {
        let path = dir.join(name);
        picture(&path, 12, 8, [10, 20, 30]);
        let decoded = decode(&path).unwrap();
        assert_eq!((decoded.width, decoded.height), (12, 8), "{name}");
    }
    fs::write(dir.join("bad.png"), b"not a picture").unwrap();
    assert!(decode(&dir.join("bad.png")).is_err());
}

#[test]
fn huge_pictures_are_reduced_but_keep_their_announced_size() {
    let path = tmp("huge").join("a.png");
    picture(&path, 6000, 100, [1, 2, 3]);
    let decoded = decode(&path).unwrap();
    assert_eq!((decoded.width, decoded.height), (6000, 100));
    assert!(decoded.pixels.width() <= 4096);
}

#[test]
fn a_picture_opens_in_a_tab_fitted_to_the_pane() {
    let path = tmp("open").join("big.png");
    picture(&path, 2000, 2000, [255, 0, 0]);
    let mut s = start(&path);
    let screen = s.show();
    let cells = painted(&screen, RED);
    assert!(cells.len() > 100, "{}", cells.len());
    // Nothing spills over the tab bar or the status bar.
    assert!(cells.iter().all(|&(_, y)| y > 0 && y < 23));
    // A square stays a square: half as many rows as columns.
    let columns =
        cells.iter().map(|c| c.0).max().unwrap() - cells.iter().map(|c| c.0).min().unwrap() + 1;
    let rows =
        cells.iter().map(|c| c.1).max().unwrap() - cells.iter().map(|c| c.1).min().unwrap() + 1;
    assert!(columns.abs_diff(rows * 2) <= 2, "{columns}x{rows}");
    let all = text(&screen);
    assert!(all.contains("big.png") && all.contains("2000×2000"), "{all}");
}

#[test]
fn a_picture_file_is_never_written() {
    let path = tmp("readonly").join("a.png");
    picture(&path, 20, 20, [255, 0, 0]);
    let before = fs::read(&path).unwrap();
    let mut s = start(&path);
    s.show();
    for c in "abc".chars() {
        s.key(KeyCode::Char(c), M::NONE);
    }
    s.key(KeyCode::Enter, M::NONE);
    s.key(KeyCode::Char('s'), M::CONTROL);
    assert!(s.app.prompt().is_none() && !s.app.status().is_empty());
    s.key(KeyCode::Char('s'), M::ALT);
    assert!(s.app.prompt().is_none(), "not even under another name");
    assert!(!s.app.doc().is_modified());
    assert_eq!(fs::read(&path).unwrap(), before);
    s.key(KeyCode::Char('w'), M::CONTROL);
    assert!(s.app.prompt().is_none() && s.app.doc().path().is_none());
}

#[test]
fn splits_and_window_size_changes_redraw_the_picture() {
    let path = tmp("split").join("a.png");
    picture(&path, 2000, 2000, [255, 0, 0]);
    let mut s = start(&path);
    let one = painted(&s.show(), RED).len();
    s.key(KeyCode::F(7), M::NONE);
    let two = s.show();
    let cells = painted(&two, RED);
    assert!(cells.iter().any(|c| c.0 < 38) && cells.iter().any(|c| c.0 > 42), "both panes");
    s.key(KeyCode::F(8), M::NONE);
    assert!(!painted(&s.show(), RED).is_empty() && one > 0);
    s.draw_sized(1, 1);
    s.draw_sized(0, 0);
}

#[test]
fn the_palette_hides_the_picture_behind_it() {
    let path = tmp("palette").join("a.png");
    picture(&path, 2000, 2000, [255, 0, 0]);
    let mut s = start(&path);
    s.show();
    s.key(KeyCode::F(1), M::NONE);
    assert!(painted(&s.show(), RED).is_empty());
    s.key(KeyCode::Esc, M::NONE);
    assert!(!painted(&s.show(), RED).is_empty());
}

#[test]
fn a_changed_picture_is_loaded_again() {
    let path = tmp("reload").join("a.png");
    picture(&path, 200, 200, [255, 0, 0]);
    let mut s = start(&path);
    s.show();
    picture(&path, 300, 200, [0, 0, 255]);
    assert!(s.app.tick());
    let screen = s.show();
    assert!(!painted(&screen, BLUE).is_empty() && painted(&screen, RED).is_empty());
    assert!(text(&screen).contains("300×200"));
}

#[test]
fn problems_are_explained_in_the_tab() {
    let dir = tmp("errors");
    fs::write(dir.join("bad.png"), b"nope").unwrap();
    let mut s = start(&dir.join("bad.png"));
    assert!(text(&s.show()).contains("illisible"));
    let mut s = start(&dir.join("missing.png"));
    assert!(s.app.doc().path().is_none() && !s.app.status().is_empty());
    s.show();
    assert!(!dir.join("missing.png").exists());
}

#[test]
fn the_terminal_is_only_questioned_when_a_picture_shows() {
    let dir = tmp("lazy");
    fs::write(dir.join("a.txt"), "x").unwrap();
    picture(&dir.join("a.png"), 20, 20, [255, 0, 0]);
    let mut s = start_with(&dir.join("a.txt"), Config::default());
    s.draw_sized(80, 24);
    assert!(!s.app.needs_picker());
    let mut s = start_with(&dir.join("a.png"), Config::default());
    s.draw_sized(80, 24);
    assert!(s.app.needs_picker());
    s.app.set_picker(Picker::halfblocks());
    assert!(!s.app.needs_picker());
}

#[test]
fn pictures_can_be_turned_off() {
    let path = tmp("off").join("a.png");
    picture(&path, 20, 20, [255, 0, 0]);
    let mut config = Config::default();
    config.images.protocol = "off".into();
    let mut s = start_with(&path, config);
    let screen = s.show();
    assert!(painted(&screen, RED).is_empty() && !s.app.needs_picker());
    assert!(text(&screen).contains("désactivé"));
}

#[test]
fn the_protocol_setting_is_checked() {
    for value in ["auto", "kitty", "iterm2", "sixel", "halfblocks", "off"] {
        let text = format!("[images]\nprotocol = \"{value}\"");
        assert!(Config::parse(&text).is_ok(), "{value}");
    }
    assert!(Config::parse("[images]\nprotocol = \"ascii\"").is_err());
}
