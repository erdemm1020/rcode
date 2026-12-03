//! The explorer and file management.
use super::Focus;
use super::{App, Field, Pending, PromptKind};
use crate::action::Action;
use crate::text::Motion;
use crate::workspace::explorer::Explorer;
use crate::workspace::{fsops, identity};
use std::path::{Path, PathBuf};

impl App {
    /// `path` relative to the explorer root when it is inside it.
    pub fn display_path(&self, path: &Path) -> String {
        let root = self.tree.as_ref().map(Explorer::root);
        match root.and_then(|root| path.strip_prefix(root).ok()) {
            Some(inside) => inside.display().to_string(),
            None => path.display().to_string(),
        }
    }

    fn set_tree_visible(&mut self) {
        let show_hidden = self.config.explorer.show_hidden;
        self.tree.get_or_insert_with(|| Explorer::new(Path::new("."), show_hidden));
        self.tree_visible = true;
        self.view.follow_list = true;
    }

    pub(super) fn show_folder(&mut self, path: &Path) {
        self.tree = Some(Explorer::new(path, self.config.explorer.show_hidden));
        self.set_tree_visible();
        self.focus = Focus::Explorer;
        self.refresh_git();
    }

    pub(super) fn reveal_in_tree(&mut self, path: &Path) {
        if let Some(tree) = self.tree.as_mut() {
            tree.reveal(path);
            self.view.follow_list = true;
        }
    }

    fn reveal_current_file(&mut self) {
        if let Some(path) = self.doc().path().map(Path::to_path_buf) {
            self.reveal_in_tree(&path);
        }
    }

    pub(super) fn toggle_explorer(&mut self) {
        if self.tree_visible {
            self.tree_visible = false;
            self.focus = Focus::Editor;
        } else {
            self.set_tree_visible();
            self.refresh_tree();
            self.reveal_current_file();
            self.focus = Focus::Explorer;
        }
    }

    pub(super) fn toggle_explorer_focus(&mut self) {
        if self.focus == Focus::Explorer {
            self.focus = Focus::Editor;
        } else {
            self.set_tree_visible();
            self.refresh_tree();
            self.reveal_current_file();
            self.focus = Focus::Explorer;
        }
    }

    pub(super) fn refresh_tree(&mut self) {
        if let Some(tree) = self.tree.as_mut() {
            tree.refresh();
        }
    }

    pub(super) fn toggle_hidden(&mut self) {
        if let Some(tree) = self.tree.as_mut() {
            tree.toggle_hidden();
            self.view.follow_list = true;
        }
    }

    /// Keys while the explorer has the focus; text editing is ignored.
    pub(super) fn tree_action(&mut self, action: Action) {
        let page = self.tree_page() as isize;
        let Some(tree) = self.tree.as_mut() else { return };
        self.view.follow_list = true;
        match action {
            Action::Move(motion) => match motion {
                Motion::Up => tree.move_by(-1),
                Motion::Down => tree.move_by(1),
                Motion::PageUp => tree.move_by(-page),
                Motion::PageDown => tree.move_by(page),
                Motion::Home | Motion::DocStart => tree.select(0),
                Motion::End | Motion::DocEnd => tree.select(usize::MAX),
                Motion::Left => tree.collapse(),
                Motion::Right => tree.expand(),
                Motion::WordLeft | Motion::WordRight => {}
            },
            Action::Confirm | Action::Newline => self.open_selected(),
            Action::Cancel => self.focus = Focus::Editor,
            _ => {}
        }
    }

    /// Opens the selected file for good, or toggles the selected folder.
    fn open_selected(&mut self) {
        if let Some(file) = self.tree.as_mut().and_then(Explorer::toggle)
            && self.open_path(&file)
        {
            self.workspace.keep_tab();
        }
    }

    /// Selects a row of the explorer; false past the last one.
    fn select_row(&mut self, row: usize) -> bool {
        let Some(tree) = self.tree.as_mut() else { return false };
        self.focus = Focus::Explorer;
        let found = row < tree.rows().len();
        if found {
            tree.select(row);
        }
        found
    }

    pub(super) fn click_tree(&mut self, row: usize) {
        if self.select_row(row)
            && let Some(file) = self.tree.as_mut().and_then(Explorer::toggle)
        {
            match self.config.editor.preview_tabs {
                true => self.preview_path(&file),
                false => _ = self.open_path(&file),
            }
        }
    }

    pub(super) fn keep_from_tree(&mut self, row: usize) {
        if self.select_row(row) {
            self.open_selected();
        }
    }

    pub(super) fn scroll_tree(&mut self, lines: isize) {
        if let Some(tree) = self.tree.as_mut() {
            let last = tree.rows().len() - 1;
            tree.top = tree.top.saturating_add_signed(lines).min(last);
        }
    }

    /// The entry a file command applies to: the explorer's selection when it
    /// has the focus, else the active file.
    fn command_target(&mut self) -> Option<PathBuf> {
        let target = match self.tree.as_ref().filter(|_| self.focus == Focus::Explorer) {
            Some(tree) if tree.selected_index() == 0 => {
                self.notify("Le dossier racine ne peut pas être modifié ici");
                return None;
            }
            Some(tree) => Some(tree.selected().path.clone()),
            None => self.doc().path().filter(|p| p.exists()).map(Path::to_path_buf),
        };
        if target.is_none() {
            self.notify("Aucun fichier sur le disque");
        }
        target
    }

    pub(super) fn ask_new_entry(&mut self, folder: bool) {
        let base = match &self.tree {
            Some(tree) if self.focus == Focus::Explorer => tree.target_dir(),
            Some(tree) => tree.root().to_path_buf(),
            None => identity(Path::new(".")),
        };
        self.ask(match folder {
            true => PromptKind::NewFolder(base),
            false => PromptKind::NewFile(base),
        });
    }

    pub(super) fn ask_rename(&mut self) {
        let Some(path) = self.command_target() else { return };
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.ask(PromptKind::Rename(path));
        if let Some(prompt) = self.prompt.as_mut() {
            prompt.fields[0] = Field::new(name);
        }
    }

    pub(super) fn ask_delete(&mut self) {
        if let Some(path) = self.command_target() {
            self.ask(PromptKind::Confirm(Pending::Delete(path)));
        }
    }

    fn report(&mut self, what: &str, error: std::io::Error) {
        self.notify(&format!("Échec : {what} : {error}"));
    }

    pub(super) fn create_entry(&mut self, base: &Path, name: &str, folder: bool) {
        let created = match folder {
            true => fsops::create_dir(base, name),
            false => fsops::create_file(base, name),
        };
        match created {
            Ok(path) => {
                self.refresh_tree();
                self.reveal_in_tree(&path);
                if !folder {
                    self.open_path(&path);
                }
            }
            Err(e) => self.report(name, e),
        }
    }

    pub(super) fn rename_entry(&mut self, from: &Path, name: &str) {
        // Where each open file sits inside `from`, computed while it still exists.
        let link = from.is_symlink();
        let form = |p: &Path| match link {
            true => std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf()),
            false => identity(p),
        };
        let base = form(from);
        let open: Vec<_> = self
            .workspace
            .documents_under(from)
            .into_iter()
            .filter_map(|id| {
                let path = form(self.workspace.document(id).path()?);
                Some((id, path.strip_prefix(&base).ok()?.to_path_buf()))
            })
            .collect();
        match fsops::rename(from, name) {
            Ok(to) => {
                for (id, inside) in open {
                    // Joining an empty path would add a trailing separator.
                    let path = match inside.as_os_str().is_empty() {
                        true => to.clone(),
                        false => to.join(inside),
                    };
                    self.workspace.relocate(id, path);
                }
                self.refresh_tree();
                self.reveal_in_tree(&to);
            }
            Err(e) => self.report(name, e),
        }
    }

    /// The trash to use for a deletion, unless there is none or it is turned off.
    pub fn trash_in_use(&self) -> Option<&crate::recycle::Trash> {
        self.trash.as_ref().filter(|_| self.config.explorer.use_trash)
    }

    /// Deletes after confirmation. Tabs with unsaved text stay open.
    pub(super) fn delete(&mut self, path: &Path) {
        let open = self.workspace.documents_under(path);
        let (done, result) = match self.trash_in_use() {
            // A trash that fails removes nothing: no silent loss.
            Some(trash) => {
                ("Mis à la corbeille", trash(path).map_err(|e| format!("corbeille : {e}")))
            }
            None => ("Supprimé", fsops::delete(path).map_err(|e| e.to_string())),
        };
        match result {
            Ok(()) => {
                for id in open {
                    if !self.workspace.document(id).is_modified() {
                        self.workspace.remove_document(id);
                    }
                }
                let name = self.display_path(path);
                self.notify(&format!("{done} : {name}"));
                self.refresh_tree();
                self.view.follow_list = true;
            }
            Err(e) => {
                let name = self.display_path(path);
                self.notify(&format!("Échec : {name} : {e}"));
            }
        }
    }
}
