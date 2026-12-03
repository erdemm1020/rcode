//! An app whose `claude` is a script of ours.
#![allow(dead_code)]
use ratatui::{Terminal, backend::TestBackend};
use rcode::action::Action;
use rcode::app::{App, Message};
use rcode::cli::FileArg;
use rcode::clipboard::Clipboard;
use rcode::config::Config;
use std::os::unix::fs::PermissionsExt;
use std::sync::mpsc::{Receiver, channel};
use std::{fs, path::PathBuf, time::Duration, time::Instant};

pub struct Setup {
    pub app: App,
    messages: Receiver<Message>,
    dir: PathBuf,
}

pub fn start(name: &str, script: &str, mut config: Config) -> Setup {
    let dir = folder(name);
    // Beside the project, so that it is not listed in it.
    let program = dir.with_extension("claude");
    fs::write(&program, format!("#!/bin/sh\n{script}\n")).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    let _ = fs::remove_file(dir.with_extension("claude.in"));
    config.terminal.claude = program.to_string_lossy().into_owned();
    open(dir, config)
}

pub fn start_with(name: &str, config: Config) -> Setup {
    open(folder(name), config)
}

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rcode-claude-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    rcode::workspace::identity(&dir)
}

fn open(dir: PathBuf, config: Config) -> Setup {
    let mut app = App::new(config, Clipboard::internal());
    let (sender, messages) = channel();
    app.attach(sender);
    app.open_args(&[FileArg { path: dir.clone(), line: None, column: None }]);
    app.dispatch(Action::FocusEditor);
    let mut s = Setup { app, messages, dir };
    s.screen();
    s
}

impl Setup {
    pub fn screen(&mut self) -> String {
        let mut terminal = Terminal::new(TestBackend::new(100, 24)).unwrap();
        terminal.draw(|f| rcode::ui::draw(f, &mut self.app)).unwrap();
        let buffer = terminal.backend().buffer().clone();
        (0..24)
            .map(|y| (0..100).map(|x| buffer[(x, y)].symbol()).collect::<String>() + "\n")
            .collect()
    }

    /// Where the screen of the terminal panel starts.
    pub fn terminal_corner(&mut self) -> (u16, u16) {
        let area = self.app.terminal_area();
        (area.x, area.y)
    }

    /// What the program was given on its input.
    pub fn received(&self) -> String {
        fs::read_to_string(self.dir.with_extension("claude.in")).unwrap_or_default()
    }

    /// Opens a file of the project holding `text`.
    pub fn file(&mut self, name: &str, text: &str) {
        let path = self.dir.join(name);
        fs::write(&path, text).unwrap();
        self.app.open_args(&[FileArg { path, line: None, column: None }]);
        self.screen();
    }

    #[track_caller]
    pub fn until(&mut self, mut done: impl FnMut(&mut Setup) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !done(self) {
            assert!(Instant::now() < deadline, "timeout:\n{}", self.screen());
            if let Ok(message) = self.messages.recv_timeout(Duration::from_millis(20)) {
                self.app.receive(message);
                self.screen();
            }
        }
    }
}
