//! The pictures on screen.
use super::{App, Screen};
use crate::images::{Picker, Reply, Request, draws_pixels};
use crate::workspace::{DocId, PaneId};
use ratatui::layout::Size;
use ratatui_image::protocol::Protocol;
use std::collections::HashMap;

/// A picture scaled for one place, or why it cannot be shown.
pub struct Picture {
    version: u64,
    pub result: Result<Protocol, String>,
    /// Size of the file's picture.
    pub pixels: Option<(u32, u32)>,
}

type Place = (DocId, u16, u16);

#[derive(Default)]
pub(super) struct Pictures {
    pub worker: crate::images::Worker,
    picker: Option<Picker>,
    /// A picture is waiting to know what the terminal can draw.
    wanted: bool,
    shown: HashMap<Place, Picture>,
    /// One request at a time per pane, so that resizing never piles them up.
    pending: HashMap<PaneId, Place>,
    /// What was last drawn, and whether a popup was over it; pixels left behind
    /// or erased need a full redraw.
    drawn: (Vec<(Place, u64)>, bool),
    redraw: bool,
}

impl App {
    pub(super) fn pictures_off(&self) -> bool {
        self.config.images.protocol == "off"
    }

    /// True when the terminal has to be asked what it can draw.
    pub fn needs_picker(&self) -> bool {
        self.pictures.wanted && self.pictures.picker.is_none()
    }

    pub fn set_picker(&mut self, picker: Picker) {
        self.pictures.picker = Some(picker);
        self.pictures.wanted = false;
        self.pictures.shown.clear();
        self.pictures.redraw = true;
    }

    /// The setting changed: the terminal is asked again.
    pub(super) fn forget_pictures(&mut self) {
        self.pictures.picker = None;
        self.pictures.shown.clear();
        self.pictures.redraw = true;
    }

    /// True once after pictures drawn as pixels moved or disappeared.
    pub fn take_redraw(&mut self) -> bool {
        std::mem::take(&mut self.pictures.redraw)
    }

    pub fn images_busy(&self) -> bool {
        !self.pictures.pending.is_empty()
    }

    /// The picture of `doc` for a place of this size, once ready.
    pub fn picture(&self, doc: DocId, width: u16, height: u16) -> Option<&Picture> {
        self.pictures.shown.get(&(doc, width, height))
    }

    /// Pixel size of a picture shown somewhere.
    pub fn picture_pixels(&self, doc: DocId) -> Option<(u32, u32)> {
        self.pictures.shown.iter().find(|(k, _)| k.0 == doc).and_then(|(_, p)| p.pixels)
    }

    /// Pictures drawn as pixels would stay on top of the palette.
    pub fn pictures_hidden(&self) -> bool {
        self.palette.is_some()
    }

    /// Asks for what the new screen needs and the cache lacks.
    pub(super) fn arrange_pictures(&mut self, screen: &Screen) {
        // A window loads and shows pictures by itself.
        if self.pictures_off() || self.windowed() {
            return;
        }
        let mut visible = Vec::new();
        for area in &screen.panes {
            let Some(pane) = self.workspace.pane_by_id(area.pane) else { continue };
            let Some(view) = pane.views.get(pane.active) else { continue };
            let doc = self.workspace.document(view.doc);
            let Some(path) = doc.path().filter(|_| doc.is_image()) else { continue };
            let Size { width, height } = area.text.as_size();
            if width == 0 || height == 0 {
                continue;
            }
            let place = (view.doc, width, height);
            visible.push((place, doc.revision()));
            let pictures = &mut self.pictures;
            let Some(picker) = pictures.picker.clone() else {
                pictures.wanted = pictures.worker.available();
                continue;
            };
            let current = pictures.shown.get(&place).is_some_and(|p| p.version == doc.revision());
            if !current && !pictures.pending.contains_key(&area.pane) {
                let request = Request {
                    pane: area.pane,
                    doc: view.doc,
                    version: doc.revision(),
                    path: path.to_path_buf(),
                    size: Size { width, height },
                    picker,
                };
                if pictures.worker.send(request) {
                    pictures.pending.insert(area.pane, place);
                }
            }
        }
        let pictures = &mut self.pictures;
        pictures.shown.retain(|place, _| visible.iter().any(|v| v.0 == *place));
        let drawn: Vec<(Place, u64)> = visible
            .into_iter()
            .filter(|_| self.palette.is_none())
            .filter_map(|(place, _)| Some((place, pictures.shown.get(&place)?.version)))
            .collect();
        let drawn = (drawn, self.popup.is_some());
        if drawn != pictures.drawn {
            pictures.redraw |= pictures.picker.as_ref().is_some_and(draws_pixels);
            pictures.drawn = drawn;
        }
    }

    pub(super) fn picture_reply(&mut self, reply: Reply) {
        self.pictures.pending.remove(&reply.pane);
        if !self.workspace.is_open(reply.doc) {
            return;
        }
        let place = (reply.doc, reply.size.width, reply.size.height);
        let (result, pixels) = match reply.result {
            Ok((protocol, width, height)) => (Ok(protocol), Some((width, height))),
            Err(e) => (Err(e), None),
        };
        let picture = Picture { version: reply.version, result, pixels };
        self.pictures.shown.insert(place, picture);
    }
}
