//! The syntax tree of every open document, kept up to date by the worker.
use super::worker::{self, Job, Parsed};
use super::{Grammar, Language, Layer, SyntaxError, Tree, input_edit};
use crate::text::TextEdit;
use ropey::Rope;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::Sender;
use tree_sitter::InputEdit;

/// Trees are large (about 35 times the source), so some files stay plain.
const MAX_BYTES: usize = 16 * 1024 * 1024;
/// Minified files are far worse: above this size, their lines must be reasonable.
const DENSE_BYTES: usize = 1024 * 1024;
const DENSE_LINE: usize = 1000;
/// A run of letters this long is data (base64, hexadecimal): one node however
/// long, so it does not make a file dense.
const DATA_RUN: usize = 200;

fn too_large(rope: &Rope) -> bool {
    let bytes = rope.len_bytes();
    let allowed = rope.len_lines().saturating_mul(DENSE_LINE).max(DENSE_BYTES);
    bytes > MAX_BYTES || (bytes > allowed && dense_bytes(rope, allowed) > allowed)
}

/// The bytes outside long runs of data, counted until they exceed `enough`.
fn dense_bytes(rope: &Rope, enough: usize) -> usize {
    let (mut counted, mut run) = (0, 0);
    for byte in rope.bytes() {
        if byte.is_ascii_alphanumeric() || b"+/=".contains(&byte) {
            run += 1;
            continue;
        }
        counted += if run < DATA_RUN { run + 1 } else { 1 };
        run = 0;
        if counted > enough {
            return counted;
        }
    }
    counted + if run < DATA_RUN { run } else { 0 }
}

/// A job being processed, and what happened to the text meanwhile.
struct Pending {
    ticket: u64,
    edits: Vec<InputEdit>,
    /// The result can no longer be adjusted.
    lost: bool,
}

#[derive(Default)]
struct State {
    language: Option<String>,
    show_errors: bool,
    tree: Option<(Arc<Grammar>, Tree)>,
    /// Blocks of other languages in that tree.
    layers: Vec<Layer>,
    errors: Vec<SyntaxError>,
    /// Left uncoloured because of its size or the time it takes.
    plain: bool,
    /// Too large to be parsed, as of the last change of the text.
    large: bool,
    /// The first parse took too long: not tried again.
    gave_up: bool,
    /// The text changed since the last job was sent.
    stale: bool,
    pending: Option<Pending>,
}

/// One job at a time per document; stale results are adjusted, then refreshed.
#[derive(Default)]
pub struct Highlighter {
    worker: Option<Sender<Job>>,
    documents: HashMap<usize, State>,
    last_ticket: u64,
}

impl Highlighter {
    /// Starts the parsing thread; without it, no document is ever parsed.
    pub fn start(&mut self, reply: impl Fn(Parsed) + Send + 'static) {
        self.worker = Some(worker::spawn(reply));
    }

    /// Brings a document up to date. True when its language was (re)determined.
    pub fn sync(
        &mut self,
        id: usize,
        language: Option<&Language>,
        rope: &Rope,
        edits: Option<&[TextEdit]>,
    ) -> bool {
        let name = language.map(|l| l.name.as_str());
        let changed = self.documents.get(&id).is_none_or(|s| s.language.as_deref() != name);
        let state = self.documents.entry(id).or_default();
        if changed {
            *state = State {
                language: name.map(str::to_string),
                show_errors: language.is_some_and(|l| l.syntax_errors),
                stale: true,
                ..State::default()
            };
        }
        match edits {
            Some(edits) => {
                for edit in edits.iter().map(input_edit) {
                    state.stale = true;
                    if let Some((_, tree)) = state.tree.as_mut() {
                        tree.edit(&edit);
                    }
                    state.layers.iter_mut().for_each(|l| l.edit(&edit));
                    if let Some(pending) = state.pending.as_mut() {
                        pending.edits.push(edit);
                    }
                }
            }
            None => {
                (state.stale, state.tree) = (true, None);
                state.errors.clear();
                state.layers.clear();
                if let Some(pending) = state.pending.as_mut() {
                    pending.lost = true;
                }
            }
        }
        let grammar = language.and_then(|l| l.grammar.as_ref());
        if changed || edits.is_none_or(|e| !e.is_empty()) {
            state.large = too_large(rope);
        }
        state.plain = grammar.is_some() && (state.gave_up || state.large);
        if let (Some(worker), Some(grammar)) = (&self.worker, grammar)
            && state.stale
            && state.pending.is_none()
            && !state.plain
        {
            self.last_ticket += 1;
            let job = Job {
                doc: id,
                ticket: self.last_ticket,
                grammar: grammar.clone(),
                rope: rope.clone(),
                old: state.tree.as_ref().map(|t| t.1.clone()),
            };
            if worker.send(job).is_ok() {
                state.stale = false;
                state.pending =
                    Some(Pending { ticket: self.last_ticket, edits: Vec::new(), lost: false });
            }
        }
        changed
    }

    /// Takes a result; returns the error message of a failed parse.
    pub fn receive(&mut self, parsed: Parsed) -> Option<String> {
        let state = self.documents.get_mut(&parsed.doc)?;
        let pending = state.pending.take_if(|p| p.ticket == parsed.ticket)?;
        if pending.lost {
            return None;
        }
        match parsed.result {
            // The previous tree stays, already adjusted to the edits; the next
            // edit tries again.
            Ok(None) => {
                state.gave_up = state.tree.is_none();
                None
            }
            Ok(Some(mut outcome)) => {
                for edit in &pending.edits {
                    outcome.tree.edit(edit);
                    outcome.layers.iter_mut().for_each(|l| l.edit(edit));
                }
                state.layers = outcome.layers;
                state.errors = if state.show_errors { outcome.errors } else { Vec::new() };
                state.tree = Some((outcome.grammar, outcome.tree));
                None
            }
            Err(e) => Some(e),
        }
    }

    /// Forgets the documents that were closed.
    pub fn retain(&mut self, open: impl Fn(usize) -> bool) {
        self.documents.retain(|&id, _| open(id));
    }

    pub fn parsing(&self) -> bool {
        self.documents.values().any(|s| s.pending.is_some())
    }

    pub fn tree(&self, id: usize) -> Option<(&Grammar, &Tree)> {
        self.documents.get(&id)?.tree.as_ref().map(|(g, t)| (g.as_ref(), t))
    }

    pub fn layers(&self, id: usize) -> &[Layer] {
        self.documents.get(&id).map_or(&[], |s| &s.layers)
    }

    pub fn errors(&self, id: usize) -> &[SyntaxError] {
        self.documents.get(&id).map_or(&[], |s| &s.errors)
    }

    /// True when the file is too large to be coloured.
    pub fn is_plain(&self, id: usize) -> bool {
        self.documents.get(&id).is_some_and(|s| s.plain)
    }

    pub fn language(&self, id: usize) -> Option<&str> {
        self.documents.get(&id)?.language.as_deref()
    }
}
