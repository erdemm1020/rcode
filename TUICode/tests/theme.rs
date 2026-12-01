use ratatui::style::{Color, Modifier};
use rcode::theme::{BUILTIN, Theme};
use std::{fs, path::PathBuf};

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rcode-theme-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn builtin_themes_load_and_colour_the_main_captures() {
    let names: Vec<&str> = BUILTIN.iter().map(|b| b.0).collect();
    assert_eq!(names, ["one-dark", "one-light", "terminal"]);
    for name in names {
        let (theme, error) = Theme::load(name, None);
        assert_eq!(error, None, "{name}");
        for capture in ["keyword", "string", "comment", "function", "type", "number", "property"] {
            assert!(theme.syntax(capture).fg.is_some(), "{name}: {capture}");
        }
        assert!(theme.error.add_modifier.contains(Modifier::UNDERLINED), "{name}");
    }
}

#[test]
fn the_terminal_theme_only_uses_the_terminal_palette() {
    let text = BUILTIN.iter().find(|b| b.0 == "terminal").unwrap().1;
    assert!(!text.contains("\"#"), "no RGB colour");
}

#[test]
fn unknown_captures_fall_back_to_their_prefix() {
    let (theme, _) = Theme::load("one-dark", None);
    assert_eq!(theme.syntax("function.method.call"), theme.syntax("function"));
    assert_eq!(theme.syntax("nonsense"), Default::default());
}

#[test]
fn user_themes_inherit_and_override() {
    let dir = tmp("user");
    fs::write(
        dir.join("mine.toml"),
        "inherits = \"one-light\"\n[syntax]\nkeyword = { fg = \"#010203\", bold = true }\n\
         [ui]\nselection = { bg = \"red\" }",
    )
    .unwrap();
    let (mine, error) = Theme::load("mine", Some(&dir));
    assert_eq!(error, None);
    let (light, _) = Theme::load("one-light", None);
    assert_eq!(mine.syntax("keyword").fg, Some(Color::Rgb(1, 2, 3)));
    assert!(mine.syntax("keyword").add_modifier.contains(Modifier::BOLD));
    assert_eq!(mine.selection.bg, Some(Color::Red));
    assert_eq!(mine.text, light.text);
}

#[test]
fn a_user_file_can_adjust_a_builtin_theme() {
    let dir = tmp("adjust");
    fs::write(dir.join("one-dark.toml"), "[syntax]\ncomment = \"#ff0000\"").unwrap();
    let (theme, error) = Theme::load("one-dark", Some(&dir));
    assert_eq!(error, None);
    assert_eq!(theme.syntax("comment").fg, Some(Color::Rgb(255, 0, 0)));
    assert!(theme.syntax("keyword").fg.is_some());
}

#[test]
fn bad_themes_are_reported_and_replaced_by_the_default() {
    let dir = tmp("bad");
    fs::write(dir.join("a.toml"), "[syntax]\nkeyword = \"purpel\"").unwrap();
    fs::write(dir.join("b.toml"), "[ui]\nselektion = \"red\"").unwrap();
    for name in ["a", "b", "missing", "../escape"] {
        let (theme, error) = Theme::load(name, Some(&dir));
        assert!(error.is_some(), "{name}");
        assert_eq!(theme.text, Theme::load("one-dark", None).0.text);
    }
}
