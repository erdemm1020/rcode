//! A program running in a pseudo-terminal, read and written by threads.
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

/// Output waiting for the editor; beyond this the program has to wait.
const BACKLOG: usize = 64 * 1024;
/// Time left to collect the last output of a program that exited.
const LAST_WORDS: Duration = Duration::from_millis(200);

pub struct Shell {
    /// Empty: the user's own shell.
    pub program: String,
    pub args: Vec<String>,
    /// Variables of the environment the program does not get.
    pub without: &'static [&'static str],
}

pub enum Signal {
    /// New output can be taken.
    Output,
    Exited(u32),
}

#[derive(Default)]
struct Buffer {
    data: Vec<u8>,
    /// The editor lost interest.
    closed: bool,
    /// Nothing more will come.
    ended: bool,
}

#[derive(Default)]
struct Shared {
    buffer: Mutex<Buffer>,
    changed: Condvar,
}

pub struct Pty {
    master: Box<dyn MasterPty + Send>,
    input: Sender<Vec<u8>>,
    killer: Box<dyn ChildKiller + Send + Sync>,
    shared: Arc<Shared>,
    process: Option<u32>,
}

fn failed(error: impl std::fmt::Display) -> io::Error {
    io::Error::other(error.to_string())
}

fn terminal_size(rows: u16, cols: u16) -> PtySize {
    PtySize { rows: rows.max(2), cols: cols.max(2), pixel_width: 0, pixel_height: 0 }
}

fn read_output(mut reader: Box<dyn Read + Send>, shared: &Shared, notify: &dyn Fn(Signal)) {
    let mut chunk = [0; 8192];
    // Errors mean the same as the end: Linux reports one when the program leaves.
    while let Ok(count @ 1..) = reader.read(&mut chunk) {
        let Ok(mut buffer) = shared.buffer.lock() else { return };
        while buffer.data.len() >= BACKLOG && !buffer.closed {
            let Ok(next) = shared.changed.wait(buffer) else { return };
            buffer = next;
        }
        if buffer.closed {
            break;
        }
        // One signal per backlog, so that messages never pile up.
        let first = buffer.data.is_empty();
        buffer.data.extend_from_slice(&chunk[..count]);
        drop(buffer);
        if first {
            notify(Signal::Output);
        }
    }
    if let Ok(mut buffer) = shared.buffer.lock() {
        buffer.ended = true;
        shared.changed.notify_all();
    }
}

impl Pty {
    pub fn spawn(
        shell: &Shell,
        folder: &Path,
        rows: u16,
        cols: u16,
        notify: impl Fn(Signal) + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let pair = native_pty_system().openpty(terminal_size(rows, cols)).map_err(failed)?;
        let mut command = match shell.program.is_empty() {
            true => CommandBuilder::new_default_prog(),
            false => {
                let mut command = CommandBuilder::new(&shell.program);
                command.args(&shell.args);
                command
            }
        };
        command.cwd(folder);
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        for variable in shell.without {
            command.env_remove(variable);
        }
        let mut child = pair.slave.spawn_command(command).map_err(failed)?;
        // Keeping our end of the slave would hide the end of the output.
        drop(pair.slave);
        let reader = pair.master.try_clone_reader().map_err(failed)?;
        let mut writer = pair.master.take_writer().map_err(failed)?;
        let (input, typed) = channel::<Vec<u8>>();
        // A thread writes, so that a busy program never blocks the editor.
        thread::spawn(move || {
            for bytes in typed {
                if writer.write_all(&bytes).and_then(|()| writer.flush()).is_err() {
                    break;
                }
            }
        });
        let shared = Arc::new(Shared::default());
        let notify = Arc::new(notify);
        let (output, signal) = (shared.clone(), notify.clone());
        thread::spawn(move || read_output(reader, &output, &*signal));
        let killer = child.clone_killer();
        let process = child.process_id();
        let output = shared.clone();
        thread::spawn(move || {
            let code = child.wait().map_or(1, |status| status.exit_code());
            if let Ok(buffer) = output.buffer.lock() {
                let _ = output.changed.wait_timeout_while(buffer, LAST_WORDS, |b| !b.ended);
            }
            notify(Signal::Exited(code));
        });
        Ok(Self { master: pair.master, input, killer, shared, process })
    }

    /// The output received since the last call.
    pub fn take_output(&self) -> Vec<u8> {
        let Ok(mut buffer) = self.shared.buffer.lock() else { return Vec::new() };
        self.shared.changed.notify_all();
        std::mem::take(&mut buffer.data)
    }

    pub fn write(&self, bytes: &[u8]) {
        // Fails only once the program is gone.
        let _ = self.input.send(bytes.to_vec());
    }

    pub fn resize(&self, rows: u16, cols: u16) {
        let _ = self.master.resize(terminal_size(rows, cols));
    }

    /// True when a command runs in the foreground of the shell (Unix only).
    pub fn busy(&self) -> bool {
        #[cfg(unix)]
        {
            let front = self.master.process_group_leader();
            front.zip(self.process).is_some_and(|(front, shell)| front as u32 != shell)
        }
        #[cfg(not(unix))]
        {
            let _ = self.process;
            false
        }
    }
}

impl Drop for Pty {
    fn drop(&mut self) {
        if let Ok(mut buffer) = self.shared.buffer.lock() {
            buffer.closed = true;
            self.shared.changed.notify_all();
        }
        let _ = self.killer.kill();
    }
}
