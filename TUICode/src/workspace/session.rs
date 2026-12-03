//! The layout of the panes and their tabs, as kept from one run to the next.
use super::layout::Node;
use super::{Axis, DocId, Pane, PaneId, View, Workspace};
use crate::text::Document;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize)]
pub struct Tab {
    pub path: PathBuf,
    /// Zero-based, the column in chars.
    pub line: usize,
    pub column: usize,
    /// First visible line.
    pub top: usize,
    #[serde(default)]
    pub preview: bool,
}

#[derive(Serialize, Deserialize)]
pub enum Shape {
    Pane {
        tabs: Vec<Tab>,
        active: usize,
        focused: bool,
    },
    Split {
        /// Panes on top of each other rather than side by side.
        stacked: bool,
        /// Each with its share of the space.
        parts: Vec<(u32, Shape)>,
    },
}

/// Opens a file for a tab; `None` leaves the tab out.
pub type Load<'a> = &'a mut dyn FnMut(&Path) -> Option<Document>;

impl Workspace {
    /// What is worth keeping: tabs of named files, and the splits around them.
    pub fn shape(&self) -> Option<Shape> {
        self.shape_of(&self.tree)
    }

    fn shape_of(&self, node: &Node) -> Option<Shape> {
        match node {
            Node::Leaf(id) => {
                let pane = self.panes.get(id)?;
                let (mut tabs, mut active) = (Vec::new(), 0);
                for (index, view) in pane.views.iter().enumerate() {
                    let doc = self.document(view.doc);
                    // A diff has no file to read again.
                    let named = doc.path().filter(|_| doc.title().is_none());
                    let Some(path) = named else { continue };
                    if index <= pane.active {
                        active = tabs.len();
                    }
                    let (line, column) = doc.line_col(doc.cursor_in(view.id));
                    let preview = self.is_preview(view);
                    let path = path.to_path_buf();
                    tabs.push(Tab { path, line, column, top: view.top, preview });
                }
                let focused = *id == self.active;
                (!tabs.is_empty()).then_some(Shape::Pane { tabs, active, focused })
            }
            Node::Split(axis, children) => {
                let parts: Vec<(u32, Shape)> = children
                    .iter()
                    .filter_map(|(weight, child)| Some((*weight, self.shape_of(child)?)))
                    .collect();
                let stacked = *axis == Axis::Column;
                match parts.len() {
                    0 => None,
                    1 => parts.into_iter().next().map(|p| p.1),
                    _ => Some(Shape::Split { stacked, parts }),
                }
            }
        }
    }

    /// Replaces the panes by those of `shape`. False when none of its files
    /// could be opened: nothing changes then.
    pub fn arrange(&mut self, shape: &Shape, load: Load) -> bool {
        let mut panes = Vec::new();
        let mut focused = None;
        let Some(tree) = self.build(shape, load, &mut panes, &mut focused) else { return false };
        self.panes = panes.into_iter().collect();
        self.tree = tree;
        self.active = focused.unwrap_or_else(|| self.pane_ids()[0]);
        let shown: Vec<DocId> = self.panes.values().flat_map(|p| &p.views).map(|v| v.doc).collect();
        self.docs.retain(|id, _| shown.contains(id));
        self.refocus();
        true
    }

    fn build(
        &mut self,
        shape: &Shape,
        load: Load,
        panes: &mut Vec<(PaneId, Pane)>,
        focus: &mut Option<PaneId>,
    ) -> Option<Node> {
        match shape {
            Shape::Pane { tabs, active, focused } => {
                let mut pane = Pane::default();
                for (index, tab) in tabs.iter().enumerate() {
                    let Some(view) = self.restore_tab(tab, load) else { continue };
                    if pane.position(view.doc).is_some() {
                        continue;
                    }
                    if index <= *active {
                        pane.active = pane.views.len();
                    }
                    pane.views.push(view);
                }
                if pane.views.is_empty() {
                    return None;
                }
                let id = self.next_id();
                if *focused {
                    *focus = Some(id);
                }
                panes.push((id, pane));
                Some(Node::Leaf(id))
            }
            Shape::Split { stacked, parts } => {
                let mut children = Vec::new();
                for (weight, part) in parts {
                    if let Some(node) = self.build(part, load, panes, focus) {
                        children.push(((*weight).max(1), node));
                    }
                }
                let axis = if *stacked { Axis::Column } else { Axis::Row };
                match children.len() {
                    0 => None,
                    1 => children.pop().map(|c| c.1),
                    _ => Some(Node::Split(axis, children)),
                }
            }
        }
    }

    fn restore_tab(&mut self, tab: &Tab, load: Load) -> Option<View> {
        let doc = match self.find(&tab.path) {
            Some(doc) => doc,
            None => {
                let loaded = load(&tab.path)?;
                self.add(loaded)
            }
        };
        let id = self.next_id();
        let document = self.document_mut(doc);
        document.focus_view(id);
        document.goto(tab.line + 1, tab.column + 1);
        let top = tab.top.min(document.rope().len_lines() - 1);
        let preview = tab.preview.then(|| document.revision());
        Some(View { id, doc, top, left: 0, skip: 0, preview })
    }
}
