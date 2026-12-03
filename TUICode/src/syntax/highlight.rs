//! Colour classes for a range of the text.
use super::{Grammar, Layer, layers, parse_with};
use ropey::Rope;
use std::cmp::Reverse;
use std::ops::Range;
use tree_sitter::{Node, Parser, Query, QueryCursor, StreamingIterator, Tree, TreeCursor};

/// Markdown paragraphs larger than this keep only their block colours.
const MAX_INLINE: usize = 20_000;

/// For each byte of `range`, its capture (see `Grammar::capture_name`).
pub fn paint(grammar: &Grammar, tree: &Tree, rope: &Rope, range: Range<usize>) -> Vec<Option<u16>> {
    paint_layers(grammar, tree, &layers(grammar, tree, rope), rope, range)
}

/// Like `paint`, with the blocks of other languages already parsed.
pub fn paint_layers(
    grammar: &Grammar,
    tree: &Tree,
    layers: &[Layer],
    rope: &Rope,
    range: Range<usize>,
) -> Vec<Option<u16>> {
    let mut out = vec![None; range.len()];
    apply(&grammar.query, 0, tree.root_node(), rope, &range, &mut out);
    for layer in layers {
        let root = layer.tree.root_node();
        if root.start_byte() < range.end && root.end_byte() > range.start {
            let query = &grammar.injected[layer.injection].query;
            apply(query, grammar.offset_of(layer.injection), root, rope, &range, &mut out);
        }
    }
    if let Some((language, query)) = &grammar.inline {
        let mut parser = Parser::new();
        if parser.set_language(language).is_err() {
            return out;
        }
        let offset = grammar.query.capture_names().len() as u16;
        let mut blocks = Vec::new();
        inline_nodes(&mut tree.walk(), &range, &mut blocks);
        for node in blocks {
            if parser.set_included_ranges(&[node.range()]).is_ok()
                && let Some(inner) = parse_with(&mut parser, rope, None, None)
            {
                apply(query, offset, inner.root_node(), rope, &range, &mut out);
            }
        }
    }
    out
}

fn inline_nodes<'a>(cursor: &mut TreeCursor<'a>, range: &Range<usize>, out: &mut Vec<Node<'a>>) {
    let node = cursor.node();
    if node.kind() == "inline" {
        if node.byte_range().len() <= MAX_INLINE {
            out.push(node);
        }
        return;
    }
    // Jump over the children that end before the range.
    if cursor.goto_first_child_for_byte(range.start).is_some() {
        while cursor.node().start_byte() < range.end {
            inline_nodes(cursor, range, out);
            if !cursor.goto_next_sibling() {
                break;
            }
        }
        cursor.goto_parent();
    }
}

/// Paints the matches of `query`: inner nodes over outer ones, later rules over earlier.
fn apply(
    query: &Query,
    offset: u16,
    root: Node,
    rope: &Rope,
    range: &Range<usize>,
    out: &mut [Option<u16>],
) {
    let names = query.capture_names();
    // A tree edited but not yet reparsed may point inside a character.
    let text = |node: Node| {
        let slice = rope.get_byte_slice(node.byte_range());
        slice.into_iter().flat_map(|s| s.chunks()).map(str::as_bytes)
    };
    let mut cursor = QueryCursor::new();
    cursor.set_byte_range(range.clone());
    let mut captures = cursor.captures(query, root, text);
    let mut found = Vec::new();
    while let Some((matched, index)) = captures.next() {
        let capture = matched.captures()[*index];
        let name = names[capture.index as usize];
        if name.starts_with('_') || name == "spell" {
            continue;
        }
        // These two give back the default colour.
        let class = (name != "none" && name != "embedded").then(|| offset + capture.index as u16);
        let node = capture.node.byte_range();
        found.push((Reverse(node.len()), matched.pattern_index, node, class));
    }
    found.sort_by_key(|f| (f.0, f.1));
    for (_, _, node, class) in found {
        let from = node.start.clamp(range.start, range.end) - range.start;
        let to = node.end.clamp(range.start, range.end) - range.start;
        out[from..to].fill(class);
    }
}
