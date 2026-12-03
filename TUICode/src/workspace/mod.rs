//! Open documents, the panes showing them, and the project folder.
mod close;
pub mod explorer;
pub mod fsops;
mod layout;
pub mod palette;
mod paths;
mod preview;
mod session;

pub use layout::{Axis, Border};
pub use paths::{identity, slashed, without_verbatim};
pub use session::Shape;

use crate::text::Document;
use layout::Node;
use ratatui::layout::Rect;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub type DocId = usize;
pub type PaneId = usize;

/// One tab: a document and where it is scrolled to.
#[derive(Clone)]
pub struct View {
    id: usize,
    pub doc: DocId,
    /// First visible line.
    pub top: usize,
    /// First visible column.
    pub left: usize,
    /// Rows of the first line scrolled out, when long lines are folded.
    pub skip: usize,
    /// The revision of the document when shown in a temporary tab.
    preview: Option<u64>,
}

#[derive(Default)]
pub struct Pane {
    pub views: Vec<View>,
    pub active: usize,
}

impl Pane {
    fn position(&self, doc: DocId) -> Option<usize> {
        self.views.iter().position(|v| v.doc == doc)
    }
}

/// Invariants: every pane has a view, every document is shown somewhere.
pub struct Workspace {
    docs: BTreeMap<DocId, Document>,
    panes: BTreeMap<PaneId, Pane>,
    tree: Node,
    active: PaneId,
    last_id: usize,
    tab_width: usize,
    insert_spaces: bool,
}

impl Workspace {
    pub fn new(tab_width: usize, insert_spaces: bool) -> Self {
        let mut ws = Self {
            docs: BTreeMap::new(),
            panes: BTreeMap::from([(0, Pane::default())]),
            tree: Node::Leaf(0),
            active: 0,
            last_id: 0,
            tab_width,
            insert_spaces,
        };
        ws.open_new();
        ws
    }

    fn next_id(&mut self) -> usize {
        self.last_id += 1;
        self.last_id
    }

    pub fn active_pane(&self) -> PaneId {
        self.active
    }

    /// In screen order.
    pub fn pane_ids(&self) -> Vec<PaneId> {
        let mut ids = Vec::new();
        self.tree.leaves(&mut ids);
        ids
    }

    /// The focused pane.
    pub fn pane(&self) -> &Pane {
        &self.panes[&self.active]
    }

    pub fn pane_by_id(&self, id: PaneId) -> Option<&Pane> {
        self.panes.get(&id)
    }

    pub fn view(&self) -> &View {
        let pane = self.pane();
        &pane.views[pane.active]
    }

    pub fn documents_mut(&mut self) -> impl Iterator<Item = (DocId, &mut Document)> {
        self.docs.iter_mut().map(|(&id, doc)| (id, doc))
    }

    pub fn is_open(&self, id: DocId) -> bool {
        self.docs.contains_key(&id)
    }

    pub fn document(&self, id: DocId) -> &Document {
        &self.docs[&id]
    }

    pub fn doc(&self) -> &Document {
        self.document(self.view().doc)
    }

    pub fn doc_mut(&mut self) -> &mut Document {
        self.active_parts().0
    }

    /// The focused document together with its view.
    pub fn active_parts(&mut self) -> (&mut Document, &mut View) {
        self.parts(self.active).expect("the active pane exists")
    }

    fn parts(&mut self, pane: PaneId) -> Option<(&mut Document, &mut View)> {
        let pane = self.panes.get_mut(&pane)?;
        let view = &mut pane.views[pane.active];
        Some((self.docs.get_mut(&view.doc)?, view))
    }

    /// Hands the document's cursor to the focused view.
    fn refocus(&mut self) {
        let (doc, view) = self.active_parts();
        doc.focus_view(view.id);
        // Text may have been deleted through another view.
        view.top = view.top.min(doc.rope().len_lines() - 1);
    }

    /// Shows an already open document in the focused pane.
    pub fn show(&mut self, doc: DocId) {
        if let Some(index) = self.pane().position(doc) {
            return self.activate_tab(index);
        }
        let id = self.next_id();
        if let Some(pane) = self.panes.get_mut(&self.active) {
            pane.views.push(View { id, doc, top: 0, left: 0, skip: 0, preview: None });
            pane.active = pane.views.len() - 1;
        }
        self.refocus();
    }

    fn add(&mut self, mut doc: Document) -> DocId {
        (doc.tab_width, doc.insert_spaces) = (self.tab_width, self.insert_spaces);
        let id = self.next_id();
        self.docs.insert(id, doc);
        id
    }

    /// The indentation of documents to come.
    pub fn set_indent(&mut self, tab_width: usize, insert_spaces: bool) {
        (self.tab_width, self.insert_spaces) = (tab_width, insert_spaces);
    }

    pub fn open_new(&mut self) {
        let id = self.add(Document::new(""));
        self.show(id);
    }

    /// Adds a document; the initial empty one gives way to the first real file.
    pub fn open(&mut self, doc: Document) {
        let pristine = self.docs.len() == 1
            && self.panes.len() == 1
            && self.pane().views.len() == 1
            && self.doc().path().is_none()
            && !self.doc().is_modified()
            && self.doc().rope().len_chars() == 0;
        let id = self.add(doc);
        if pristine {
            self.docs.retain(|&other, _| other == id);
            self.panes.values_mut().for_each(|p| p.views.clear());
        }
        self.show(id);
    }

    /// Shows a diff, replacing the text of the tab with the same title.
    pub fn show_diff(&mut self, title: &str, text: &str) {
        let same = |d: &Document| d.title() == Some(title);
        let old = self.docs.iter().find(|(_, d)| same(d)).map(|(&id, _)| id);
        match old {
            Some(id) => {
                self.docs.insert(id, Document::diff(title, text));
                for view in self.panes.values_mut().flat_map(|p| &mut p.views) {
                    if view.doc == id {
                        (view.top, view.left, view.skip) = (0, 0, 0);
                    }
                }
                self.show(id);
                self.refocus();
            }
            None => self.open(Document::diff(title, text)),
        }
    }

    /// Adds a tab to the focused pane without leaving the current one.
    pub fn add_background(&mut self, doc: Document) -> DocId {
        let doc = self.add(doc);
        let id = self.next_id();
        if let Some(pane) = self.panes.get_mut(&self.active) {
            pane.views.push(View { id, doc, top: 0, left: 0, skip: 0, preview: None });
        }
        doc
    }

    pub fn document_mut(&mut self, id: DocId) -> &mut Document {
        self.docs.get_mut(&id).expect("the document is open")
    }

    pub fn find(&self, path: &Path) -> Option<DocId> {
        let wanted = identity(path);
        let same = |d: &Document| d.path().is_some_and(|p| identity(p) == wanted);
        self.docs.iter().find(|(_, d)| same(d)).map(|(&id, _)| id)
    }

    /// Documents whose file is `path` or inside it. A link only covers the
    /// files opened through it.
    pub fn documents_under(&self, path: &Path) -> Vec<DocId> {
        let link = path.is_symlink();
        let form = |p: &Path| match link {
            true => std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf()),
            false => identity(p),
        };
        let root = form(path);
        let inside = |d: &Document| d.path().is_some_and(|p| form(p).starts_with(&root));
        self.docs.iter().filter(|(_, d)| inside(d)).map(|(&id, _)| id).collect()
    }

    pub fn relocate(&mut self, doc: DocId, path: PathBuf) {
        if let Some(doc) = self.docs.get_mut(&doc) {
            doc.relocate(path);
        }
    }

    pub fn unsaved(&self) -> usize {
        self.docs.values().filter(|d| d.is_modified()).count()
    }

    pub fn activate_tab(&mut self, index: usize) {
        if let Some(pane) = self.panes.get_mut(&self.active) {
            pane.active = index.min(pane.views.len().saturating_sub(1));
        }
        self.refocus();
    }

    pub fn cycle_tab(&mut self, delta: isize) {
        let pane = self.pane();
        let next = (pane.active as isize + delta).rem_euclid(pane.views.len() as isize);
        self.activate_tab(next as usize);
    }

    pub fn focus_pane(&mut self, id: PaneId) {
        if self.panes.contains_key(&id) {
            self.active = id;
            self.refocus();
        }
    }

    pub fn cycle_pane(&mut self, delta: isize) {
        let ids = self.pane_ids();
        let here = ids.iter().position(|&id| id == self.active).unwrap_or(0);
        let next = (here as isize + delta).rem_euclid(ids.len() as isize);
        self.focus_pane(ids[next as usize]);
    }

    /// Opens a second pane on the same document and focuses it.
    pub fn split(&mut self, axis: Axis) {
        let mut view = self.view().clone();
        (view.id, view.preview) = (self.next_id(), None);
        let pane = self.next_id();
        self.tree.split(self.active, pane, axis);
        self.panes.insert(pane, Pane { views: vec![view], active: 0 });
        self.focus_pane(pane);
    }

    /// `room` is the width of the rows when long lines are folded.
    pub fn scroll(&mut self, pane: PaneId, lines: isize, cols: isize, room: Option<usize>) {
        if let Some((doc, view)) = self.parts(pane) {
            if let Some(room) = room {
                (view.top, view.skip) = doc.step_rows((view.top, view.skip), lines, room);
                return;
            }
            let last = doc.rope().len_lines() - 1;
            view.top = view.top.saturating_add_signed(lines).min(last);
            view.left = view.left.saturating_add_signed(cols);
        }
    }

    /// Screen area of every pane, and the borders between them.
    pub fn areas(&self, area: Rect) -> (Vec<(PaneId, Rect)>, Vec<Border>) {
        let (mut panes, mut borders) = (Vec::new(), Vec::new());
        self.tree.areas(area, &mut Vec::new(), &mut panes, &mut borders);
        (panes, borders)
    }

    /// Moves a border, found in the same `area`, to a column or row.
    pub fn resize_border(&mut self, area: Rect, border: &Border, position: u16) {
        self.tree.resize(area, border, position);
    }

    /// Gives the focused pane `delta` cells more along `axis`, if it has a neighbour.
    pub fn resize_pane(&mut self, area: Rect, axis: Axis, delta: i16) {
        let Some(path) = self.tree.path_to(self.active) else { return };
        if let Some((border, position)) = self.tree.growth(area, &path, axis, delta) {
            self.tree.resize(area, &border, position);
        }
    }
}
