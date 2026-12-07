//! Nerd Font icons, with plain text fallbacks.
use ratatui::style::Color;

const BLUE: Color = Color::Rgb(97, 175, 239);
const GREY: Color = Color::Rgb(150, 156, 168);
const YELLOW: Color = Color::Rgb(229, 192, 123);
const ORANGE: Color = Color::Rgb(209, 154, 102);
const GREEN: Color = Color::Rgb(152, 195, 121);
const RED: Color = Color::Rgb(224, 108, 117);
const PURPLE: Color = Color::Rgb(198, 120, 221);

/// Icon of an explorer entry or a tab, and its colour.
pub fn entry(name: &str, is_dir: bool, expanded: bool, enabled: bool) -> (&'static str, Color) {
    match (is_dir, enabled) {
        (true, true) if expanded => ("\u{f07c}", BLUE),
        (true, true) => ("\u{f07b}", BLUE),
        (true, false) if expanded => ("▾", BLUE),
        (true, false) => ("▸", BLUE),
        (false, false) => (" ", GREY),
        (false, true) => file(&name.to_lowercase()),
    }
}

fn file(name: &str) -> (&'static str, Color) {
    match name {
        "cargo.lock" | "package-lock.json" | "yarn.lock" => return ("\u{f023}", GREY),
        ".gitignore" | ".gitattributes" | ".gitmodules" => return ("\u{e702}", ORANGE),
        "dockerfile" => return ("\u{f308}", BLUE),
        _ => {}
    }
    match name.rsplit_once('.').map_or("", |(_, extension)| extension) {
        "rs" => ("\u{e7a8}", ORANGE),
        "c" => ("\u{e61e}", BLUE),
        "h" | "hpp" | "hh" => ("\u{f0fd}", PURPLE),
        "cpp" | "cc" | "cxx" => ("\u{e61d}", BLUE),
        "cs" => ("\u{f031b}", PURPLE),
        "js" | "mjs" | "cjs" => ("\u{e74e}", YELLOW),
        "ts" | "mts" | "cts" => ("\u{e628}", BLUE),
        "jsx" | "tsx" => ("\u{e7ba}", BLUE),
        "py" => ("\u{e73c}", YELLOW),
        "md" | "markdown" => ("\u{e73e}", BLUE),
        "json" => ("\u{e60b}", YELLOW),
        "yaml" | "yml" | "toml" | "ini" | "cfg" | "conf" => ("\u{e615}", GREY),
        "html" | "htm" => ("\u{e736}", ORANGE),
        "xml" | "xaml" | "axaml" | "csproj" | "slnx" => ("\u{f05c0}", ORANGE),
        "css" | "scss" => ("\u{e749}", BLUE),
        "sh" | "bash" | "zsh" | "ps1" => ("\u{f489}", GREEN),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" => ("\u{f1c5}", PURPLE),
        "zip" | "tar" | "gz" | "xz" | "7z" => ("\u{f1c6}", YELLOW),
        "pdf" => ("\u{f1c1}", RED),
        "txt" | "log" => ("\u{f15c}", GREY),
        _ => ("\u{f15b}", GREY),
    }
}

/// Gutter sign of a diagnostic: 1 error, 2 warning, 3 information, 4 hint.
pub fn severity(level: u8, enabled: bool) -> &'static str {
    match (level, enabled) {
        (1, true) => "\u{f057}",
        (2, true) => "\u{f071}",
        (3, true) => "\u{f05a}",
        (_, true) => "\u{f0eb}",
        (1, false) => "E",
        (2, false) => "W",
        (_, false) => "I",
    }
}

/// Icon of a completion item, from its protocol kind.
pub fn symbol(kind: u8, enabled: bool) -> (&'static str, Color) {
    let (icon, letter, color) = match kind {
        2..=4 => ("\u{ea8c}", "f", PURPLE),
        5 | 10 => ("\u{eb5f}", "p", RED),
        6 => ("\u{ea88}", "v", BLUE),
        7 => ("\u{eb5b}", "C", YELLOW),
        8 => ("\u{eb61}", "I", YELLOW),
        9 => ("\u{ea8b}", "M", ORANGE),
        13 | 20 => ("\u{ea95}", "E", YELLOW),
        14 => ("\u{eb62}", "k", PURPLE),
        15 => ("\u{eb66}", "s", GREEN),
        17 => ("\u{ea7b}", "F", GREY),
        19 => ("\u{ea83}", "D", BLUE),
        21 => ("\u{eb5d}", "c", ORANGE),
        22 => ("\u{ea91}", "S", YELLOW),
        25 => ("\u{ea92}", "T", YELLOW),
        _ => ("\u{ea93}", "t", GREY),
    };
    (if enabled { icon } else { letter }, color)
}
