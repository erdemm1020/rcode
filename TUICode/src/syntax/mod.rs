//! Tree-sitter: languages, parsing, colouring and syntax errors.
mod color_names;
mod colors;
mod grammar;
mod highlight;
mod language;
mod layers;
mod state;
mod worker;

pub use colors::{ColorHit, colors};
pub use grammar::{Grammar, tree_sitter_language};
pub use highlight::{paint, paint_layers};
pub use language::{Language, Registry, Server};
pub use layers::{Layer, layers};
pub use state::Highlighter;
pub use tree_sitter::Tree;
pub use worker::Parsed;

use crate::text::TextEdit;
use ropey::Rope;
use std::ops::ControlFlow;
use std::time::{Duration, Instant};
use tree_sitter::{InputEdit, Node, ParseOptions, ParseState, Parser, Point};

/// Errors kept per file.
const MAX_ERRORS: usize = 500;

#[derive(Clone)]
pub struct SyntaxError {
    /// Bytes.
    pub start: usize,
    pub end: usize,
    pub row: usize,
    pub message: String,
}

/// The rope's text from `byte` to the end of its chunk.
fn chunk_from(rope: &Rope, byte: usize) -> &[u8] {
    if byte >= rope.len_bytes() {
        return &[];
    }
    let (chunk, start, ..) = rope.chunk_at_byte(byte);
    &chunk.as_bytes()[byte - start..]
}

/// `None` when the parse failed or took longer than `budget`.
fn parse_with(
    parser: &mut Parser,
    rope: &Rope,
    old: Option<&Tree>,
    budget: Option<Duration>,
) -> Option<Tree> {
    let started = Instant::now();
    let mut watch = |_: &ParseState| match budget.is_some_and(|b| started.elapsed() > b) {
        true => ControlFlow::Break(()),
        false => ControlFlow::Continue(()),
    };
    let options = ParseOptions::new().progress_callback(&mut watch);
    parser.parse_with_options(&mut |byte, _| chunk_from(rope, byte), old, Some(options))
}

/// Parses the text, reusing what `old` (already edited) still describes.
pub fn parse(grammar: &Grammar, rope: &Rope, old: Option<&Tree>) -> Option<Tree> {
    parse_within(grammar, rope, old, None)
}

/// Like `parse`, giving up after `budget`: recovering from a syntax error in a
/// large file can take seconds.
fn parse_within(
    grammar: &Grammar,
    rope: &Rope,
    old: Option<&Tree>,
    budget: Option<Duration>,
) -> Option<Tree> {
    let mut parser = Parser::new();
    parser.set_language(&grammar.language).ok()?;
    parse_with(&mut parser, rope, old, budget)
}

pub fn input_edit(edit: &TextEdit) -> InputEdit {
    let point = |(row, column)| Point { row, column };
    InputEdit {
        start_byte: edit.start_byte,
        old_end_byte: edit.old_end_byte,
        new_end_byte: edit.new_end_byte,
        start_position: point(edit.start),
        old_end_position: point(edit.old_end),
        new_end_position: point(edit.new_end),
    }
}

fn describe(node: Node) -> SyntaxError {
    let mut found = SyntaxError {
        start: node.start_byte(),
        end: node.end_byte(),
        row: node.start_position().row,
        message: "Erreur de syntaxe".into(),
    };
    if node.is_missing() {
        found.message = format!("« {} » manquant", node.kind());
        // The parser may place it after comments: point just after the code.
        let mut before = node.prev_sibling();
        while let Some(extra) = before.filter(Node::is_extra) {
            before = extra.prev_sibling();
        }
        if let Some(code) = before {
            (found.start, found.end) = (code.end_byte(), code.end_byte());
            found.row = code.end_position().row;
        }
    }
    found
}

/// Unparsable and missing parts, in document order.
pub fn errors(tree: &Tree) -> Vec<SyntaxError> {
    let mut found = Vec::new();
    let mut cursor = tree.walk();
    // Depth first, entering only the branches that contain an error.
    while found.len() < MAX_ERRORS {
        let node = cursor.node();
        let bad = node.is_error() || node.is_missing();
        if bad {
            found.push(describe(node));
        }
        if !bad && node.has_error() && cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return found;
            }
        }
    }
    found
}
