//! The `:` command line.
use std::path::PathBuf;

#[derive(PartialEq, Debug)]
pub enum Command {
    Write(Option<PathBuf>),
    WriteAll,
    WriteQuit,
    Quit {
        force: bool,
    },
    QuitAll {
        force: bool,
    },
    Edit(PathBuf),
    /// One-based; `usize::MAX` for the last line.
    Goto(usize),
    /// Plain text, not a pattern.
    Substitute {
        whole: bool,
        from: String,
        to: String,
        global: bool,
        ignore_case: bool,
    },
    Split {
        stacked: bool,
    },
    NextTab,
    PrevTab,
    ClearSearch,
    Unknown(String),
}

/// `s/from/to/flags`, with any punctuation as separator.
fn substitute(text: &str) -> Option<Command> {
    let (whole, text) = match text.strip_prefix('%') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let mut chars = text.strip_prefix('s')?.chars();
    let separator = chars.next().filter(|c| c.is_ascii_punctuation() && *c != '\\')?;
    let mut parts = vec![String::new()];
    while let Some(c) = chars.next() {
        if c == '\\' {
            // Only the separator needs escaping.
            let next = chars.next()?;
            let last = parts.last_mut()?;
            if next != separator {
                last.push('\\');
            }
            last.push(next);
        } else if c == separator {
            parts.push(String::new());
        } else {
            parts.last_mut()?.push(c);
        }
    }
    let mut parts = parts.into_iter();
    let (from, to) = (parts.next()?, parts.next()?);
    let flags = parts.next().unwrap_or_default();
    if from.is_empty() || !flags.chars().all(|f| f == 'g' || f == 'i') {
        return None;
    }
    let (global, ignore_case) = (flags.contains('g'), flags.contains('i'));
    Some(Command::Substitute { whole, from, to, global, ignore_case })
}

pub fn parse_command(line: &str) -> Command {
    let line = line.trim_start();
    if let Some(command) = substitute(line) {
        return command;
    }
    let line = line.trim_end();
    let (name, argument) = match line.split_once(char::is_whitespace) {
        Some((name, argument)) => (name, Some(argument.trim())),
        None => (line, None),
    };
    let path = argument.map(PathBuf::from);
    match (name, path) {
        ("w" | "write", path) => Command::Write(path),
        ("e" | "edit", Some(path)) => Command::Edit(path),
        ("wa" | "wall", None) => Command::WriteAll,
        ("wq" | "x", None) => Command::WriteQuit,
        ("q" | "quit" | "bd" | "close", None) => Command::Quit { force: false },
        ("q!" | "quit!" | "bd!", None) => Command::Quit { force: true },
        ("qa" | "qall", None) => Command::QuitAll { force: false },
        ("qa!" | "qall!", None) => Command::QuitAll { force: true },
        ("sp" | "split", None) => Command::Split { stacked: true },
        ("vs" | "vsplit", None) => Command::Split { stacked: false },
        ("bn" | "tabn" | "bnext", None) => Command::NextTab,
        ("bp" | "tabp" | "bprevious", None) => Command::PrevTab,
        ("noh" | "nohlsearch", None) => Command::ClearSearch,
        ("$", None) => Command::Goto(usize::MAX),
        (number, None) if number.parse::<usize>().is_ok() => {
            Command::Goto(number.parse().unwrap_or(1))
        }
        _ => Command::Unknown(line.to_string()),
    }
}
