//! Closing tabs and panes.
use super::{DocId, PaneId, Workspace};

impl Workspace {
    /// True when closing the focused tab would discard modifications.
    pub fn closing_loses_changes(&self) -> bool {
        let doc = self.view().doc;
        let shown = self.panes.values().flat_map(|p| &p.views).filter(|v| v.doc == doc).count();
        self.doc().is_modified() && shown == 1
    }

    pub fn pane_loses_changes(&self) -> bool {
        self.pane().views.iter().any(|view| {
            let elsewhere = self
                .panes
                .iter()
                .any(|(&id, p)| id != self.active && p.position(view.doc).is_some());
            self.document(view.doc).is_modified() && !elsewhere
        })
    }

    pub(super) fn remove_view(&mut self, pane_id: PaneId, index: usize) {
        let Some(pane) = self.panes.get_mut(&pane_id) else { return };
        let view = pane.views.remove(index);
        if index < pane.active {
            pane.active -= 1;
        }
        pane.active = pane.active.min(pane.views.len().saturating_sub(1));
        let emptied = pane.views.is_empty();
        if self.panes.values().all(|p| p.position(view.doc).is_none()) {
            self.docs.remove(&view.doc);
        } else if let Some(doc) = self.docs.get_mut(&view.doc) {
            doc.forget_view(view.id);
        }
        if emptied && self.panes.len() > 1 {
            let ids = self.pane_ids();
            let here = ids.iter().position(|&id| id == pane_id).unwrap_or(0);
            self.tree.remove(pane_id);
            self.panes.remove(&pane_id);
            if self.active == pane_id {
                let rest = self.pane_ids();
                self.active = rest[here.min(rest.len() - 1)];
            }
        }
    }

    /// Restores the invariants after views were removed.
    fn settle(&mut self) {
        if self.pane().views.is_empty() {
            self.open_new();
        }
        self.refocus();
    }

    pub fn close_tab(&mut self) {
        self.remove_view(self.active, self.pane().active);
        self.settle();
    }

    pub fn close_pane(&mut self) {
        let pane = self.active;
        for index in (0..self.pane().views.len()).rev() {
            self.remove_view(pane, index);
        }
        self.settle();
    }

    /// Closes the other tabs of the focused pane, keeping those whose
    /// modifications would be lost. Returns how many were kept.
    pub fn close_others(&mut self) -> usize {
        let (pane, keep) = (self.active, self.view().id);
        let others: Vec<(usize, DocId)> =
            self.pane().views.iter().filter(|v| v.id != keep).map(|v| (v.id, v.doc)).collect();
        let mut kept = 0;
        for (id, doc) in others {
            let shown = self.panes.values().flat_map(|p| &p.views).filter(|v| v.doc == doc).count();
            if self.document(doc).is_modified() && shown == 1 {
                kept += 1;
            } else if let Some(index) = self.pane().views.iter().position(|v| v.id == id) {
                self.remove_view(pane, index);
            }
        }
        self.settle();
        kept
    }

    /// Takes the focused tab to `index` of `pane`, which gets the focus. A pane
    /// already showing the document only needs to show that tab.
    pub fn move_tab(&mut self, pane: PaneId, index: usize) {
        self.keep_tab();
        let (from, here) = (self.active, self.pane().active);
        if pane == from {
            let Some(own) = self.panes.get_mut(&pane) else { return };
            let to = index.min(own.views.len() - 1);
            let view = own.views.remove(here);
            own.views.insert(to, view);
            own.active = to;
            return;
        }
        let view = self.view().clone();
        let Some(target) = self.panes.get_mut(&pane) else { return };
        match target.position(view.doc) {
            Some(existing) => target.active = existing,
            None => {
                let to = index.min(target.views.len());
                // Its own number: the source view is forgotten below.
                self.last_id += 1;
                target.views.insert(to, super::View { id: self.last_id, ..view });
                target.active = to;
            }
        }
        self.active = pane;
        self.remove_view(from, here);
        self.settle();
    }

    /// Closes every tab showing `doc`.
    pub fn remove_document(&mut self, doc: DocId) {
        for pane in self.pane_ids() {
            if let Some(index) = self.panes.get(&pane).and_then(|p| p.position(doc)) {
                self.remove_view(pane, index);
            }
        }
        self.settle();
    }
}
