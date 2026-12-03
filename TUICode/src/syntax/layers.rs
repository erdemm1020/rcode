//! Trees for the code of other languages found in a document.
use super::{Grammar, Tree, parse_with};
use ropey::Rope;
use std::time::Duration;
use tree_sitter::{InputEdit, Parser, QueryCursor, StreamingIterator};

/// Larger blocks stay plain, and so do those beyond this number.
const MAX_BYTES: usize = 1024 * 1024;
const MAX_BLOCKS: usize = 200;
/// Time allowed for each block.
const BUDGET: Duration = Duration::from_millis(500);

/// One block, parsed with its own grammar. Positions are those of the document.
pub struct Layer {
    pub(super) injection: usize,
    pub(super) tree: Tree,
}

impl Layer {
    /// Follows a change of the text, until the next parse.
    pub(super) fn edit(&mut self, edit: &InputEdit) {
        self.tree.edit(edit);
    }
}

/// The blocks of a parsed document; empty for most languages.
pub fn layers(grammar: &Grammar, tree: &Tree, rope: &Rope) -> Vec<Layer> {
    let mut found = Vec::new();
    let text = |node: tree_sitter::Node| {
        let slice = rope.get_byte_slice(node.byte_range());
        slice.into_iter().flat_map(|s| s.chunks()).map(str::as_bytes)
    };
    for (injection, held) in grammar.injected.iter().enumerate() {
        let mut parser = Parser::new();
        if parser.set_language(&held.language).is_err() {
            continue;
        }
        let mut cursor = QueryCursor::new();
        let mut matches = cursor.matches(&held.find, tree.root_node(), text);
        while let Some(matched) = matches.next() {
            for capture in matched.captures() {
                let node = capture.node;
                if node.byte_range().len() > MAX_BYTES || found.len() >= MAX_BLOCKS {
                    continue;
                }
                parser.reset();
                if parser.set_included_ranges(&[node.range()]).is_ok()
                    && let Some(tree) = parse_with(&mut parser, rope, None, Some(BUDGET))
                {
                    found.push(Layer { injection, tree });
                }
            }
        }
    }
    found
}
