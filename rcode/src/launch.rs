//! Starting the editor, shared by the terminal programs and the window.
use crate::app::{App, tui};
use crate::cli::{self, Cli};
use crate::clipboard::Clipboard;
use crate::config::{self, Config};
use std::io::IsTerminal;
use std::path::Path;
use std::process::ExitCode;

/// An application with everything it needs plugged in, the files of the command
/// line open.
pub fn app(cli: &Cli, config_path: Option<&Path>) -> App {
    let (config, error) = config_path.map_or_else(Default::default, Config::load);
    let mut app = App::new(config, Clipboard::system());
    app.set_connector(Box::new(crate::lsp::spawn));
    app.set_ai_backend(Box::new(crate::ai::claude::complete));
    app.set_theme_source(crate::market::online());
    app.set_trash(crate::recycle::system());
    if let Some(folder) = config_path.and_then(Path::parent) {
        app.load_user_files(folder);
    }
    if let Some(e) = error {
        app.notify(&e);
    }
    app.open_args(&cli.files);
    app
}

/// Reads the command line and does what asks for no editor. `Err` is the way
/// out of the program.
pub fn arguments(name: &str) -> Result<Cli, ExitCode> {
    let cli = match cli::parse(std::env::args_os().skip(1), |p| p.exists()) {
        Ok(cli) => cli,
        Err(e) => {
            eprintln!("{name} : {e}\n\n{}", cli::HELP);
            return Err(ExitCode::from(2));
        }
    };
    if cli.help {
        println!("{}", cli::HELP);
        if let Some(path) = config::default_path() {
            println!("\nConfiguration : {}", path.display());
        }
        return Err(ExitCode::SUCCESS);
    }
    if cli.version {
        println!("{name} {}", env!("CARGO_PKG_VERSION"));
        return Err(ExitCode::SUCCESS);
    }
    if cli.update {
        return Err(match crate::update::run() {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{name} : {e}");
                ExitCode::FAILURE
            }
        });
    }
    if cli.install_font {
        return Err(match crate::fonts::install() {
            Ok(report) => {
                println!("{report}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("{name} : installation de la police impossible : {e}");
                ExitCode::FAILURE
            }
        });
    }
    Ok(cli)
}

/// The whole of `rcode` and `rcode-tui`.
pub fn terminal(name: &str) -> ExitCode {
    let cli = match arguments(name) {
        Ok(cli) => cli,
        Err(code) => return code,
    };
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        eprintln!("{name} : un terminal interactif est nécessaire");
        return ExitCode::FAILURE;
    }
    match tui::run(app(&cli, config::default_path().as_deref())) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{name} : {e}");
            ExitCode::FAILURE
        }
    }
}
