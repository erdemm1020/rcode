use rcode::app::{App, tui};
use rcode::clipboard::Clipboard;
use rcode::config::{self, Config};
use std::io::IsTerminal;
use std::process::ExitCode;

fn main() -> ExitCode {
    let cli = match rcode::cli::parse(std::env::args_os().skip(1), |p| p.exists()) {
        Ok(cli) => cli,
        Err(e) => {
            eprintln!("rcode : {e}\n\n{}", rcode::cli::HELP);
            return ExitCode::from(2);
        }
    };
    let config_path = config::default_path();
    if cli.help {
        println!("{}", rcode::cli::HELP);
        if let Some(path) = &config_path {
            println!("\nConfiguration : {}", path.display());
        }
        return ExitCode::SUCCESS;
    }
    if cli.version {
        println!("rcode {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    if cli.update {
        return match rcode::update::run() {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("rcode : {e}");
                ExitCode::FAILURE
            }
        };
    }
    if cli.install_font {
        return match rcode::fonts::install() {
            Ok(report) => {
                println!("{report}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("rcode : installation de la police impossible : {e}");
                ExitCode::FAILURE
            }
        };
    }
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        eprintln!("rcode : un terminal interactif est nécessaire");
        return ExitCode::FAILURE;
    }

    let (config, error) = config_path.as_deref().map_or_else(Default::default, Config::load);
    let mut app = App::new(config, Clipboard::system());
    app.set_connector(Box::new(rcode::lsp::spawn));
    app.set_ai_backend(Box::new(rcode::ai::claude::complete));
    app.set_theme_source(rcode::market::online());
    app.set_trash(rcode::recycle::system());
    if let Some(folder) = config_path.as_deref().and_then(|p| p.parent()) {
        app.load_user_files(folder);
    }
    if let Some(e) = error {
        app.notify(&e);
    }
    app.open_args(&cli.files);

    match tui::run(app) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("rcode : {e}");
            ExitCode::FAILURE
        }
    }
}
