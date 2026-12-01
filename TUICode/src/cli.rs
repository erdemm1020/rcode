//! Command line arguments.
use std::ffi::OsString;
use std::path::{Path, PathBuf};

pub const HELP: &str = "\
rcode [options] [dossier] [fichier[:ligne[:colonne]]]...

  --install-font   installe JetBrainsMono Nerd Font
  --update         met rcode à jour (installation Homebrew)
  -h, --help       affiche cette aide
  -V, --version    affiche la version
  --               les arguments suivants sont des fichiers";

#[derive(Debug, PartialEq)]
pub struct FileArg {
    pub path: PathBuf,
    pub line: Option<usize>,
    pub column: Option<usize>,
}

#[derive(Debug, Default)]
pub struct Cli {
    pub files: Vec<FileArg>,
    pub help: bool,
    pub version: bool,
    pub install_font: bool,
    pub update: bool,
}

pub fn parse(
    args: impl IntoIterator<Item = OsString>,
    exists: impl Fn(&Path) -> bool,
) -> Result<Cli, String> {
    let mut cli = Cli::default();
    let mut options = true;
    for arg in args {
        match arg.to_str() {
            Some("--") if options => options = false,
            Some("-h" | "--help") if options => cli.help = true,
            Some("-V" | "--version") if options => cli.version = true,
            Some("--install-font") if options => cli.install_font = true,
            Some("--update") if options => cli.update = true,
            Some(s) if options && s.len() > 1 && s.starts_with('-') => {
                return Err(format!("option inconnue : {s}"));
            }
            _ => cli.files.push(file_arg(arg, &exists)),
        }
    }
    Ok(cli)
}

/// Splits a trailing `:number` off `s`.
fn split_number(s: &str) -> Option<(&str, usize)> {
    let (head, tail) = s.rsplit_once(':')?;
    if head.is_empty() || !tail.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((head, tail.parse().ok()?))
}

fn file_arg(arg: OsString, exists: &impl Fn(&Path) -> bool) -> FileArg {
    let literal = FileArg { path: PathBuf::from(&arg), line: None, column: None };
    if exists(&literal.path) {
        return literal;
    }
    let Some((head, last)) = arg.to_str().and_then(split_number) else { return literal };
    match split_number(head) {
        Some((path, line)) if !exists(Path::new(head)) => {
            FileArg { path: path.into(), line: Some(line), column: Some(last) }
        }
        _ => FileArg { path: head.into(), line: Some(last), column: None },
    }
}
