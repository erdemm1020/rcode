//! Saving by itself after a pause in typing.
use super::App;
use crate::workspace::identity;
use std::path::Path;

/// What the last ticks saw of a document.
#[derive(Default)]
pub(super) struct Idle {
    revision: u64,
    /// Ticks without a change.
    quiet: u32,
    /// Saving failed for this text: not tried again until it changes.
    failed: bool,
}

impl App {
    /// Called by `tick`: saves the documents left alone long enough. True when
    /// one was saved.
    pub(super) fn autosave(&mut self) -> bool {
        if !self.config.editor.autosave {
            self.idle.clear();
            return false;
        }
        let delay = self.config.editor.autosave_delay;
        // Saving it half-typed would apply a half-written configuration.
        let settings = self.folder.as_ref().map(|f| identity(&f.join("config.toml")));
        let (mut saved, mut problems) = (0, Vec::new());
        for (id, doc) in self.workspace.documents_mut() {
            let idle = self.idle.entry(id).or_default();
            if doc.revision() != idle.revision {
                *idle = Idle { revision: doc.revision(), ..Idle::default() };
                continue;
            }
            idle.quiet = idle.quiet.saturating_add(1);
            let Some(path) = doc.path().map(Path::to_path_buf) else { continue };
            let wanted = idle.quiet >= delay && !idle.failed && doc.is_modified();
            // Someone else's version of the file is never replaced silently.
            if !wanted || doc.is_read_only() || doc.changed_on_disk() {
                continue;
            }
            if Some(identity(&path)) == settings {
                continue;
            }
            match doc.save() {
                Ok(()) => saved += 1,
                Err(e) => {
                    idle.failed = true;
                    problems.push(format!("{} : {e}", path.display()));
                }
            }
        }
        let workspace = &self.workspace;
        self.idle.retain(|&id, _| workspace.is_open(id));
        for problem in problems {
            self.notify(&format!("Enregistrement automatique impossible : {problem}"));
        }
        if saved > 0 {
            self.refresh_tree();
            self.refresh_git();
        }
        saved > 0
    }
}
