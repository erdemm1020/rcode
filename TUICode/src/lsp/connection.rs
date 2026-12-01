//! Starting a server and finding the folder it should work in.
use crate::config::home_dir;
use crate::syntax::Server;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

/// The two directions of the protocol, and the process behind them if any.
pub struct Connection {
    pub(super) reader: Box<dyn Read + Send>,
    pub(super) writer: Box<dyn Write + Send>,
    /// The server's error output, shown if it stops.
    pub(super) errors: Option<Box<dyn Read + Send>>,
    pub(super) child: Option<Child>,
}

impl Connection {
    pub fn new(reader: impl Read + Send + 'static, writer: impl Write + Send + 'static) -> Self {
        Self { reader: Box::new(reader), writer: Box::new(writer), errors: None, child: None }
    }
}

pub type Connector = Box<dyn Fn(&Server, &Path) -> io::Result<Connection> + Send>;

/// Runs the server of a language file in `root`.
pub fn spawn(server: &Server, root: &Path) -> io::Result<Connection> {
    let run = |program: &str| {
        Command::new(program)
            .args(&server.args)
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
    };
    let mut child = match run(&server.command) {
        // Servers installed by npm are scripts on Windows.
        Err(e) if cfg!(windows) && e.kind() == io::ErrorKind::NotFound => {
            run(&format!("{}.cmd", server.command))
        }
        other => other,
    }?;
    let (Some(reader), Some(writer)) = (child.stdout.take(), child.stdin.take()) else {
        return Err(io::Error::other("flux du serveur indisponibles"));
    };
    let errors = child.stderr.take().map(|e| Box::new(e) as Box<dyn Read + Send>);
    Ok(Connection { errors, child: Some(child), ..Connection::new(reader, writer) })
}

/// The outermost folder holding a marker, without leaving the repository or the
/// home folder; else the repository, the opened folder, or the file's folder.
pub fn root_for(file: &Path, markers: &[String], opened: Option<&Path>) -> PathBuf {
    let parent = file.parent().unwrap_or(file);
    let home = home_dir();
    let (mut marked, mut repository) = (None, None);
    for folder in parent.ancestors() {
        if Some(folder) == home.as_deref() || folder.parent().is_none() {
            break;
        }
        if markers.iter().any(|m| folder.join(m).exists()) {
            marked = Some(folder);
        }
        if folder.join(".git").exists() {
            repository = Some(folder);
            break;
        }
    }
    let opened = || opened.filter(|o| file.starts_with(o));
    marked.or(repository).or_else(opened).unwrap_or(parent).to_path_buf()
}
