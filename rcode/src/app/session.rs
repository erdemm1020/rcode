//! Opening a folder again the way it was left.
use super::{App, Focus};
use crate::images::is_image;
use crate::text::Document;
use crate::workspace::{Shape, identity};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize)]
struct Session {
    root: PathBuf,
    explorer: bool,
    explorer_width: u16,
    terminal_height: u16,
    layout: Option<Shape>,
}

#[derive(Default)]
pub(super) struct State {
    /// The folder given at startup, whose session is kept.
    root: Option<PathBuf>,
    /// What was last written.
    saved: String,
}

/// A name for the file that stays the same from one version to the next.
fn file_name(root: &Path) -> String {
    let hash = root.to_string_lossy().bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    let name = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let name: String = name.chars().filter(|c| c.is_ascii_alphanumeric()).take(32).collect();
    format!("{name}-{hash:016x}.json")
}

/// Where the last folder opened is written, next to the sessions.
const LAST: &str = "sessions/last";

/// The folder opened last, if it is still there. `config` is the configuration
/// folder. A window started by the system has no folder of its own.
pub fn last_folder(config: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(config.join(LAST)).ok()?;
    Some(PathBuf::from(text)).filter(|folder| folder.is_dir())
}

fn read(path: &Path) -> Option<Document> {
    if !path.is_file() {
        return None;
    }
    match is_image(path) {
        true => Some(Document::picture(path)),
        false => Document::open(path).ok(),
    }
}

impl App {
    fn session_file(&self) -> Option<PathBuf> {
        let root = self.session.root.as_ref()?;
        Some(self.folder.as_ref()?.join("sessions").join(file_name(root)))
    }

    /// Takes up the session of `folder`, and keeps it from now on.
    pub(super) fn restore_session(&mut self, folder: &Path) {
        let root = identity(folder);
        self.session.root = Some(root.clone());
        if !self.config.editor.restore_session {
            return;
        }
        self.remember_folder(&root);
        let Some(text) = self.session_file().and_then(|f| std::fs::read_to_string(f).ok()) else {
            return;
        };
        let Ok(session) = serde_json::from_str::<Session>(&text) else {
            return self.notify("Session illisible : ignorée");
        };
        if session.root != root {
            return;
        }
        self.explorer_width = session.explorer_width.clamp(10, 100);
        self.terminal_height = session.terminal_height.clamp(3, 100);
        self.tree_visible = session.explorer;
        let Some(layout) = session.layout else { return };
        if self.workspace.arrange(&layout, &mut read) {
            self.focus = Focus::Editor;
        }
        self.session.saved = text;
    }

    /// A failure only costs reopening the folder by hand.
    fn remember_folder(&self, root: &Path) {
        let Some(file) = self.folder.as_ref().map(|f| f.join(LAST)) else { return };
        let Some(text) = root.to_str() else { return };
        let _ = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, text));
    }

    /// Writes the session if it changed. A failure is not worth interrupting for.
    pub(super) fn save_session(&mut self) {
        if !self.config.editor.restore_session {
            return;
        }
        let (Some(file), Some(root)) = (self.session_file(), self.session.root.clone()) else {
            return;
        };
        let session = Session {
            root,
            explorer: self.tree_visible,
            explorer_width: self.explorer_width,
            terminal_height: self.terminal_height,
            layout: self.workspace.shape(),
        };
        let Ok(text) = serde_json::to_string(&session) else { return };
        if text == self.session.saved {
            return;
        }
        // Written whole, then renamed over the previous one.
        let temporary = file.with_extension("json.tmp");
        let written = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&temporary, &text))
            .and_then(|()| std::fs::rename(&temporary, &file));
        if written.is_ok() {
            self.session.saved = text;
        }
    }
}
