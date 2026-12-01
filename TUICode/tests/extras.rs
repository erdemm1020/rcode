//! Palette search, icons and font installation helpers.
use rcode::fonts::{self, Os};
use rcode::icons;
use rcode::workspace::palette;
use std::path::PathBuf;

fn labels(query: &str) -> Vec<&'static str> {
    let all = palette::commands();
    palette::filter(query).into_iter().map(|i| all[i].label).collect()
}

#[test]
fn the_palette_matches_loosely_and_ignores_accents() {
    assert_eq!(labels("").len(), palette::commands().len());
    assert_eq!(labels("enreg")[0], "Fichier : enregistrer");
    assert!(labels("retab")[0].contains("rétablir"));
    assert!(labels("divdr").iter().any(|l| l.contains("diviser à droite")));
    assert!(labels("qqqq").is_empty());
}

#[test]
fn every_palette_command_has_an_action() {
    // `commands()` silently drops unknown names; the count catches that.
    assert_eq!(palette::commands().len(), palette::COMMAND_COUNT);
}

#[test]
fn icons_depend_on_the_type_and_can_be_disabled() {
    let rust = icons::entry("main.rs", false, false, true).0;
    assert_ne!(rust, icons::entry("main.py", false, false, true).0);
    assert_ne!(icons::entry("src", true, false, true).0, icons::entry("src", true, true, true).0);
    assert_eq!(icons::entry("src", true, false, false).0, "▸");
    assert_eq!(icons::entry("src", true, true, false).0, "▾");
    assert_eq!(icons::entry("main.rs", false, false, false).0, " ");
}

#[test]
fn only_the_useful_font_files_are_installed() {
    assert!(fonts::wanted("JetBrainsMonoNerdFont-Regular.ttf"));
    assert!(fonts::wanted("JetBrainsMonoNerdFontMono-Bold.ttf"));
    assert!(!fonts::wanted("JetBrainsMonoNerdFontPropo-Bold.ttf"));
    assert!(!fonts::wanted("JetBrainsMonoNLNerdFont-Bold.ttf"));
    assert!(!fonts::wanted("README.md"));
}

#[test]
fn font_archive_and_folder_depend_on_the_system() {
    assert!(fonts::url(Os::Linux).ends_with("/JetBrainsMono.tar.xz"));
    assert!(fonts::url(Os::Windows).ends_with("/JetBrainsMono.zip"));
    let var = |name: &str| match name {
        "HOME" => Some(PathBuf::from("/h")),
        "LOCALAPPDATA" => Some(PathBuf::from("/local")),
        _ => None,
    };
    assert_eq!(fonts::folder(Os::MacOs, var), Some("/h/Library/Fonts".into()));
    let linux = fonts::folder(Os::Linux, var).unwrap();
    assert_eq!(linux, PathBuf::from("/h/.local/share/fonts/JetBrainsMonoNerdFont"));
    let windows = fonts::folder(Os::Windows, var).unwrap();
    assert_eq!(windows, PathBuf::from("/local/Microsoft/Windows/Fonts"));
}
