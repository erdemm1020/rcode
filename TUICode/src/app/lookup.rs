//! Going to a definition without the help of a server: files named in the code,
//! then definitions read from the project's syntax trees.
use super::{App, Message};
use crate::lsp::position::{Encoding, Position, from_position};
use crate::lsp::{Ask, Location, root_for};
use crate::project::{Finder, Found, Lookup, Place, Purpose, choose, linked_file, scope};
use crate::workspace::{DocId, identity};
use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

const HEADERS: [&str; 4] = ["h", "hpp", "hh", "hxx"];

/// What to do with the answer of the latest jump.
enum Wanted {
    /// Go to what is found, or report why nothing was.
    Jump { failure: String },
    /// A server only found a declaration in a header: look for the body.
    Body { declared: Location, encoding: Encoding },
}

struct Jump {
    ticket: u64,
    doc: DocId,
    /// Where the name was met.
    from: PathBuf,
    line: usize,
    wanted: Wanted,
}

#[derive(Default)]
pub(super) struct Lookups {
    finder: Finder,
    jump: Option<Jump>,
}

impl App {
    pub(super) fn start_lookups(&mut self, messages: Sender<Message>) {
        self.lookups.finder.start(move |found| {
            let _ = messages.send(Message::Definitions(found));
        });
    }

    /// The file named at char `pos` of a document, and the chars naming it.
    pub(super) fn file_named_at(&self, doc: DocId, pos: usize) -> Option<(Range<usize>, PathBuf)> {
        let target = self.workspace.document(doc);
        let path = identity(target.path()?);
        let rope = target.rope();
        let line = target.line_of(pos);
        let start = rope.line_to_char(line);
        let text = target.line_prefix(line, 8192);
        let (range, file) = linked_file(&path, &self.root_of(&path), &text, pos - start)?;
        Some((start + range.start..start + range.end, file))
    }

    fn root_of(&self, file: &Path) -> PathBuf {
        let markers = self.languages.detect(file).map_or(&[][..], |l| &l.roots);
        root_for(file, markers, self.tree.as_ref().map(|t| t.root()))
    }

    /// Starts looking for the definitions of the name at char `pos` of a document.
    pub(super) fn look_up(&mut self, purpose: Purpose, doc: DocId, pos: usize) -> Option<u64> {
        let target = self.workspace.document(doc);
        let word = target.word_at(pos)?;
        let from = identity(target.path()?);
        let name = target.rope().slice(word).to_string();
        let scope = scope(&self.languages, &from);
        if scope.is_empty() {
            return None;
        }
        let root = self.root_of(&from);
        let open: HashMap<_, _> = self
            .workspace
            .documents_mut()
            .filter(|(_, d)| d.is_modified())
            .filter_map(|(_, d)| Some((identity(d.path()?), d.rope().clone())))
            .collect();
        self.lookups.finder.send(purpose, Lookup { root, from, name, scope, open })
    }

    /// The char of the name the cursor is on or just after.
    fn name_at_cursor(&self) -> Option<usize> {
        let (doc, cursor) = (self.doc(), self.doc().cursor());
        let on = |pos: usize| doc.word_at(pos).map(|_| pos);
        on(cursor).or_else(|| on(cursor.checked_sub(1)?))
    }

    fn start_jump(&mut self, pos: usize, wanted: Wanted) -> Result<(), Wanted> {
        let doc = self.view().doc;
        let line = self.doc().line_of(pos);
        let Some(from) = self.doc().path().map(identity) else { return Err(wanted) };
        let Some(ticket) = self.look_up(Purpose::Jump, doc, pos) else { return Err(wanted) };
        self.lookups.jump = Some(Jump { ticket, doc, from, line, wanted });
        Ok(())
    }

    /// The definition of what the cursor is on, when no server can tell.
    pub(super) fn find_elsewhere(&mut self, failure: &str) {
        let (doc, cursor) = (self.view().doc, self.doc().cursor());
        if let Some((_, file)) = self.file_named_at(doc, cursor) {
            return self.jump(&file, Position { line: 0, character: 0 }, Encoding::Utf8);
        }
        let nothing = "Aucune définition trouvée";
        let wanted = Wanted::Jump { failure: nothing.to_string() };
        let started = self.name_at_cursor().map(|pos| self.start_jump(pos, wanted));
        // Why the server could not help is worth knowing while searching.
        if failure != nothing || !matches!(started, Some(Ok(()))) {
            self.notify(failure);
        }
    }

    /// A server answered with one place. In C and C++ a header often only
    /// declares: without a compilation database the server knows no better.
    pub(super) fn follow(&mut self, place: Location, encoding: Encoding) {
        let extension = |path: Option<&Path>| {
            path.and_then(Path::extension).and_then(|e| e.to_str()).map(str::to_lowercase)
        };
        let header = extension(Some(&place.path)).is_some_and(|e| HEADERS.contains(&e.as_str()));
        let c_family = self
            .doc()
            .path()
            .and_then(|p| self.languages.detect(p))
            .and_then(|l| l.grammar.as_deref())
            .is_some_and(|g| g == "c" || g == "cpp");
        let wanted = Wanted::Body { declared: place, encoding };
        let wanted = match self.name_at_cursor().filter(|_| header && c_family) {
            Some(pos) => match self.start_jump(pos, wanted) {
                Ok(()) => return,
                Err(wanted) => wanted,
            },
            None => wanted,
        };
        if let Wanted::Body { declared, encoding } = wanted {
            self.arrive(declared, encoding);
        }
    }

    /// Goes where a server said; already there, shows who uses the name instead.
    fn arrive(&mut self, place: Location, encoding: Encoding) {
        match self.is_at(&place, encoding) {
            true => self.ask_server(Ask::References),
            false => self.jump(&place.path, place.position, encoding),
        }
    }

    pub(super) fn definitions_found(&mut self, found: Found) {
        if self.link_found(&found) {
            return;
        }
        let Some(jump) = self.lookups.jump.take_if(|j| j.ticket == found.ticket) else { return };
        // The user has moved on to another file: do not pull them away.
        if jump.doc != self.view().doc {
            return;
        }
        match jump.wanted {
            Wanted::Jump { failure } => {
                let mut places = choose(found.places, &jump.from, jump.line);
                match places.len() {
                    0 => self.notify(&failure),
                    1 => {
                        self.status.clear();
                        self.go_to(places.remove(0));
                    }
                    _ => {
                        self.status.clear();
                        let places = places.into_iter().map(location).collect();
                        self.list_places(places, Encoding::Utf8);
                    }
                }
            }
            Wanted::Body { declared, encoding } => {
                let there = identity(&declared.path);
                let line = declared.position.line;
                let known = |p: &Place| p.path == there && p.line == line;
                if found.places.iter().any(|p| p.body && known(p)) {
                    return self.arrive(declared, encoding);
                }
                let mut bodies = found.places;
                bodies.retain(|p| p.body && (p.path != jump.from || p.line != jump.line));
                match bodies.len() {
                    1 => self.go_to(bodies.remove(0)),
                    _ => self.arrive(declared, encoding),
                }
            }
        }
    }

    fn go_to(&mut self, place: Place) {
        let Location { path, position } = location(place);
        self.jump(&path, position, Encoding::Utf8);
    }

    /// True when `place` is the name the cursor is on.
    fn is_at(&self, place: &Location, encoding: Encoding) -> bool {
        let doc = self.doc();
        if doc.path().is_none_or(|p| identity(p) != identity(&place.path)) {
            return false;
        }
        let word = self.name_at_cursor().and_then(|pos| doc.word_at(pos));
        let there = from_position(doc.rope(), place.position, encoding);
        word.is_some_and(|w| w.contains(&there))
    }
}

fn location(place: Place) -> Location {
    let position = Position { line: place.line, character: place.byte };
    Location { path: place.path, position }
}
