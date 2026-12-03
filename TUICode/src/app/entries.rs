//! Commands about the file of a tab or of the explorer's selection.
use super::{App, Focus};
use crate::workspace::{Axis, identity, slashed};
use std::path::PathBuf;

impl App {
    /// The selected entry when the explorer has the focus, else the active file.
    fn pointed_path(&self) -> Option<PathBuf> {
        match self.tree.as_ref().filter(|_| self.focus == Focus::Explorer) {
            Some(tree) => Some(tree.selected().path.clone()),
            None => self.doc().path().map(identity),
        }
    }

    pub(super) fn copy_path(&mut self, relative: bool) {
        let Some(path) = self.pointed_path() else {
            return self.notify("Ce document n'a pas de fichier");
        };
        let root = identity(&self.project_root());
        let text = match path.strip_prefix(&root) {
            Ok(inside) if relative => slashed(inside),
            _ => path.display().to_string(),
        };
        self.clipboard.set(&text);
        self.notify(&format!("Copié : {text}"));
    }

    /// Opens the selected file of the explorer in a pane of its own.
    pub(super) fn open_aside(&mut self) {
        let Some(path) = self.pointed_path().filter(|p| p.is_file()) else { return };
        self.split(Axis::Row);
        if self.open_path(&path) {
            self.workspace.keep_tab();
        }
    }

    pub(super) fn reveal_in_explorer(&mut self) {
        if self.focus != Focus::Explorer {
            self.toggle_explorer_focus();
        }
    }

    pub(super) fn close_others(&mut self) {
        let kept = self.workspace.close_others();
        self.view.follow = true;
        if kept > 0 {
            self.notify(&format!("{kept} onglet(s) modifié(s) gardé(s)"));
        }
    }
}
