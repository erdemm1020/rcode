//! Following changes made to the files by other programs.
use super::App;

impl App {
    /// Called about once a second. Reloads the documents changed on disk, unless
    /// they hold unsaved work, and refreshes the explorer. True when something
    /// has to be redrawn.
    pub fn tick(&mut self) -> bool {
        let formatted = self.formatting_tick();
        self.save_session();
        let (mut reloaded, mut warnings) = (Vec::new(), Vec::new());
        let current = self.view().doc;
        let mut stale_popup = false;
        for (id, doc) in self.workspace.documents_mut() {
            if !doc.changed_on_disk() {
                self.warned.remove(&id);
                continue;
            }
            let stamp = doc.disk_stamp();
            if self.warned.get(&id) == Some(&stamp) {
                continue;
            }
            let name = doc.path().and_then(|p| p.file_name()).unwrap_or_default();
            let name = name.to_string_lossy().into_owned();
            let warning = if stamp.is_none() {
                format!("{name} a été supprimé du disque")
            } else if doc.is_modified() {
                format!("{name} a changé sur le disque : vos modifications sont conservées")
            } else {
                match doc.reload() {
                    Ok(changed) => {
                        if changed {
                            stale_popup |= id == current;
                            reloaded.push(name);
                        }
                        continue;
                    }
                    Err(e) => format!("{name} : rechargement impossible : {e}"),
                }
            };
            self.warned.insert(id, stamp);
            warnings.push(warning);
        }
        if stale_popup {
            self.close_completion();
        }
        let tree = self.explorer().is_some_and(|t| t.is_stale());
        if tree {
            self.refresh_tree();
        }
        let saved = self.autosave();
        self.tick_git();
        let changed = formatted || tree || saved || !reloaded.is_empty() || !warnings.is_empty();
        if !reloaded.is_empty() {
            self.notify(&format!("Rechargé : {}", reloaded.join(", ")));
            self.view.follow = true;
        }
        warnings.iter().for_each(|w| self.notify(w));
        if self.view.follow {
            self.reveal();
        }
        self.sync_documents();
        changed
    }
}
