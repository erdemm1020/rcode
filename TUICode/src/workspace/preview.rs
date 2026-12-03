//! Temporary tabs: at most one per pane, replaced by the next file looked at.
use super::{DocId, View, Workspace};
use crate::text::Document;

impl Workspace {
    /// A tab stays temporary until it is kept or its text changes.
    pub fn is_preview(&self, view: &View) -> bool {
        view.preview == Some(self.document(view.doc).revision())
    }

    /// Keeps the focused tab.
    pub fn keep_tab(&mut self) {
        self.active_parts().1.preview = None;
    }

    pub fn keep_all_tabs(&mut self) {
        self.panes.values_mut().flat_map(|p| &mut p.views).for_each(|v| v.preview = None);
    }

    /// The temporary tab of the focused pane.
    fn preview_index(&self) -> Option<usize> {
        self.pane().views.iter().position(|v| self.is_preview(v))
    }

    /// Like `open`, in a temporary tab.
    pub fn open_preview(&mut self, doc: Document) {
        let old = self.preview_index();
        self.open(doc);
        self.make_preview(old);
    }

    /// Like `show`, in a temporary tab unless the pane already has the document.
    pub fn show_preview(&mut self, doc: DocId) {
        if self.pane().position(doc).is_some() {
            return self.show(doc);
        }
        let old = self.preview_index();
        self.show(doc);
        self.make_preview(old);
    }

    /// Marks the tab just added, last of its pane, and moves it where the
    /// previous temporary one was.
    fn make_preview(&mut self, old: Option<usize>) {
        let revision = self.doc().revision();
        self.active_parts().1.preview = Some(revision);
        let Some(old) = old else { return };
        let pane = self.active;
        if let Some(shown) = self.panes.get_mut(&pane)
            && let Some(new) = shown.views.pop()
        {
            shown.views.insert(old + 1, new);
            shown.active = old + 1;
        }
        self.remove_view(pane, old);
        self.refocus();
    }
}
