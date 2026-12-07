//! HTML, CSS and the scripts they hold: colouring, tags and colour previews.
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers as M};
use ratatui::style::Color;
use ratatui::{Terminal, backend::TestBackend, buffer::Buffer};
use rcode::app::{App, Message};
use rcode::cli::FileArg;
use rcode::clipboard::Clipboard;
use rcode::config::Config;
use rcode::syntax::{self, Grammar, Registry, colors};
use rcode::text::Document;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::{fs, time::Duration};

const PAGE: &str = "<!DOCTYPE html>\n<div class=\"box\">Issue #123</div>\n\
<style>.card { color: tomato; }</style>\n\
<script>const first = 1</script><script>let second = \"two\"</script>\n";

/// Capture name painted at the first occurrence of `needle`.
fn capture(file: &str, code: &str, needle: &str) -> String {
    let registry = Registry::builtin();
    let language = registry.detect(Path::new(file)).expect(file);
    let grammar = Grammar::load(language.grammar.as_deref().unwrap()).unwrap();
    let doc = Document::new(code);
    let tree = syntax::parse(&grammar, doc.rope(), None).unwrap();
    let painted = syntax::paint(&grammar, &tree, doc.rope(), 0..code.len());
    painted[code.find(needle).unwrap()].map_or(String::new(), |id| grammar.capture_name(id).into())
}

#[track_caller]
fn check(file: &str, code: &str, expected: &[(&str, &str)]) {
    for (needle, name) in expected {
        let found = capture(file, code, needle);
        assert!(found.starts_with(name), "{file}: {needle:?} is {found:?}, not {name:?}");
    }
}

#[test]
fn web_files_are_recognised() {
    let registry = Registry::builtin();
    for (file, expected) in [("index.html", "HTML"), ("a.HTM", "HTML"), ("style.css", "CSS")] {
        assert_eq!(registry.detect(Path::new(file)).map(|l| l.name.as_str()), Some(expected));
    }
}

#[test]
fn html_is_coloured_with_the_styles_and_scripts_it_holds() {
    check(
        "a.html",
        PAGE,
        &[
            ("div", "tag"),
            ("class=", "attribute"),
            ("box", "string"),
            ("card", "type"),
            ("color:", "property"),
            ("tomato", "constant"),
            ("const", "keyword"),
            ("let", "keyword"),
            ("two", "string"),
        ],
    );
}

#[test]
fn css_tells_classes_ids_and_variables_apart() {
    let code = "/* c */\n.card #main { --gap: 4px; margin: var(--gap); color: #fff; }\n";
    check(
        "a.css",
        code,
        &[
            ("/*", "comment"),
            ("card", "type"),
            ("main", "constructor"),
            ("--gap", "variable"),
            ("4", "number"),
            ("margin", "property"),
        ],
    );
}

#[test]
fn colour_values_are_found() {
    let found = |line: &str| -> Vec<(String, (u8, u8, u8))> {
        colors(line).into_iter().map(|c| (line[c.range].to_string(), c.rgb)).collect()
    };
    assert_eq!(
        found("a: #f00; b: #00FF00cc"),
        [("#f00".into(), (255, 0, 0)), ("#00FF00cc".into(), (0, 255, 0)),]
    );
    assert_eq!(
        found("x rgb(1, 2, 3) y rgba(4 5 6 / 50%)"),
        [("rgb(1, 2, 3)".into(), (1, 2, 3)), ("rgba(4 5 6 / 50%)".into(), (4, 5, 6)),]
    );
    assert_eq!(found("hsl(120, 100%, 25%)"), [("hsl(120, 100%, 25%)".into(), (0, 128, 0))]);
    assert_eq!(found("color: tomato;"), [("tomato".into(), (255, 99, 71))]);
    assert_eq!(found("#12 #12345 #fffx a#abc-d rgb(x) tomatoes é#"), []);
}

#[test]
fn tags_close_themselves_and_indent() {
    let registry = Registry::builtin();
    let rules = registry.detect(Path::new("a.html")).unwrap().rules();
    let typed = |before: &str, keys: &str| {
        let mut d = Document::new(before);
        (d.rules, d.tab_width) = (rules.clone(), 2);
        d.set_cursor(before.chars().count(), false);
        for c in keys.chars() {
            match c {
                '\n' => d.newline(),
                c => d.type_char(c),
            }
        }
        let mut text: Vec<char> = d.text().chars().collect();
        text.insert(d.cursor(), '|');
        text.into_iter().collect::<String>()
    };
    assert_eq!(typed("", "<div>"), "<div>|</div>");
    assert_eq!(typed("<a href=\"x\"", ">"), "<a href=\"x\">|</a>");
    assert_eq!(typed("<p\n  id=\"y\"", ">"), "<p\n  id=\"y\">|</p>");
    for open in ["<br", "<img src=\"a\"", "<br /", "</p", "<!-- x", "a ", "<a title=\"x"] {
        assert_eq!(typed(open, ">"), format!("{open}>|"), "{open}");
    }
    assert_eq!(typed("<script>if (a<b && c", ">"), "<script>if (a<b && c>|");
    // Enter between the two puts the closing tag on its own line.
    assert_eq!(typed("", "<ul>\n"), "<ul>\n  |\n</ul>");
    assert_eq!(typed("<section>", "\n"), "<section>\n  |");
    assert_eq!(typed("<br>", "\n"), "<br>\n|");
}

#[test]
fn xml_tags_close_whatever_their_name() {
    let rules = Registry::builtin().detect(Path::new("a.axaml")).unwrap().rules();
    let typed = |before: &str| {
        let mut d = Document::new(before);
        d.rules = rules.clone();
        d.set_cursor(before.chars().count(), false);
        d.type_char('>');
        d.text()
    };
    // Names that mean something in a page are ordinary here.
    assert_eq!(typed("<Link"), "<Link></Link>");
    let styled = "<Style Selector=\"Button\"><Setter.Value";
    assert_eq!(typed(styled), format!("{styled}></Setter.Value>"));
    for open in ["<Image Source=\"a\" /", "<?xml version=\"1.0\"?", "<!-- x", "</Grid"] {
        assert_eq!(typed(open), format!("{open}>"), "{open}");
    }
}

fn start(file: &str, content: &str, preview: bool) -> (App, Receiver<Message>) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("rcode-web-{}-{number}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(file), content).unwrap();
    let mut config = Config::default();
    config.git.enabled = false;
    config.lsp.enabled = false;
    config.editor.color_preview = preview;
    let mut app = App::new(config, Clipboard::internal());
    let (sender, receiver) = channel();
    app.attach(sender);
    app.open_args(&[FileArg { path: dir.join(file), line: None, column: None }]);
    while app.parsing() {
        let message = receiver.recv_timeout(Duration::from_secs(10)).expect("parser answers");
        app.receive(message);
    }
    (app, receiver)
}

fn draw(app: &mut App) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(80, 12)).unwrap();
    terminal.draw(|f| rcode::ui::draw(f, app)).unwrap();
    terminal.backend().buffer().clone()
}

/// Background of the cell where `text` starts.
fn behind(buffer: &Buffer, text: &str) -> Color {
    for y in 0..buffer.area.height {
        let line: String = (0..buffer.area.width).map(|x| buffer[(x, y)].symbol()).collect();
        if let Some(at) = line.find(text) {
            return buffer[(line[..at].chars().count() as u16, y)].bg;
        }
    }
    panic!("{text:?} not on screen");
}

#[test]
fn colours_are_shown_as_they_are() {
    let code = "#add { color: #ff0000; }\np { background: rgb(0, 0, 255); border-color: tomato }\n";
    let (mut app, _rx) = start("a.css", code, true);
    let screen = draw(&mut app);
    assert_eq!(behind(&screen, "#ff0000"), Color::Rgb(255, 0, 0));
    assert_eq!(behind(&screen, "rgb(0"), Color::Rgb(0, 0, 255));
    assert_eq!(behind(&screen, "tomato"), Color::Rgb(255, 99, 71));
    // An id is not a colour, even when it reads like one.
    assert_ne!(behind(&screen, "#add"), Color::Rgb(170, 221, 221));
    let (mut app, _rx) = start("b.css", code, false);
    assert_ne!(behind(&draw(&mut app), "#ff0000"), Color::Rgb(255, 0, 0));
}

#[test]
fn only_code_shows_colours() {
    let page =
        "<p>Issue #123456</p>\n<p style=\"color: #00ff00\">x</p>\n<a href=\"#facade\">y</a>\n";
    let (mut app, _rx) = start("a.html", page, true);
    let screen = draw(&mut app);
    assert_eq!(behind(&screen, "#00ff00"), Color::Rgb(0, 255, 0));
    assert_ne!(behind(&screen, "#123456"), Color::Rgb(0x12, 0x34, 0x56));
    assert_ne!(behind(&screen, "#facade"), Color::Rgb(0xfa, 0xca, 0xde));
    // Other languages are left alone.
    let (mut app, _rx) = start("a.rs", "// #00ff00\n", true);
    assert_ne!(behind(&draw(&mut app), "#00ff00"), Color::Rgb(0, 255, 0));
}

#[test]
fn colours_follow_the_edits_in_embedded_code() {
    let (mut app, rx) = start("a.html", "<script>\nx\n</script>\n", true);
    app.handle(Event::Key(KeyEvent::new(KeyCode::Down, M::NONE)));
    for c in "// ".chars() {
        app.handle(Event::Key(KeyEvent::new(KeyCode::Char(c), M::NONE)));
    }
    while app.parsing() {
        app.receive(rx.recv_timeout(Duration::from_secs(10)).unwrap());
    }
    let screen = draw(&mut app);
    let comment = app.theme().syntax("comment").fg.unwrap();
    let found = (0..12).any(|y| {
        (0..77).any(|x| {
            screen[(x, y)].symbol() == "/"
                && screen[(x + 1, y)].symbol() == "/"
                && screen[(x, y)].fg == comment
        })
    });
    assert!(found);
}

#[test]
fn a_page_leads_to_the_files_it_names() {
    let dir = std::env::temp_dir().join(format!("rcode-web-links-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("style.css"), "").unwrap();
    let line = "<link rel=\"stylesheet\" href=\"style.css\">";
    let column = line.find("style.css").unwrap() + 2;
    let found = rcode::project::linked_file(&dir.join("index.html"), &dir, line, column);
    assert!(found.is_some_and(|(_, path)| path.ends_with("style.css")));
}
