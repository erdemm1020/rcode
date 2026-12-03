//! Where a name is defined, read from the syntax of the project's files. Used
//! without a language server, or beside one that cannot tell.
use super::files::walk;
use crate::syntax::{Registry, tree_sitter_language};
use ropey::Rope;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tree_sitter::{Node, Parser};

/// Larger files are not read.
const MAX_BYTES: u64 = 1024 * 1024;
/// A folder larger than this is only searched in part.
const MAX_VISITED: usize = 20_000;
const MAX_PLACES: usize = 200;
/// Dependencies and builds, even when nothing says to ignore them.
const SKIPPED: [&str; 2] = ["node_modules", "target"];
/// Grammars whose files can refer to each other.
const FAMILIES: [&[&str]; 4] =
    [&["c", "cpp"], &["javascript", "typescript", "tsx"], &["rust"], &["python"]];
const ALONE: &str = "csharp";

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub path: PathBuf,
    /// Zero-based.
    pub line: usize,
    /// Byte column of the name.
    pub byte: usize,
    /// False for a mere declaration, such as a C prototype.
    pub body: bool,
}

/// The files worth reading: extensions and the grammar of each.
pub type Scope = Vec<(String, String)>;

/// What to search when asked from `file`; empty for languages without definitions.
pub fn scope(languages: &Registry, file: &Path) -> Scope {
    let Some(grammar) = languages.detect(file).and_then(|l| l.grammar.as_deref()) else {
        return Vec::new();
    };
    let family: &[&str] = match FAMILIES.iter().find(|f| f.contains(&grammar)) {
        Some(family) => family,
        None if grammar == ALONE => &[ALONE],
        None => return Vec::new(),
    };
    languages
        .languages()
        .iter()
        .filter_map(|l| Some((l.grammar.as_deref().filter(|g| family.contains(g))?, l)))
        .flat_map(|(g, l)| l.extensions.iter().map(|e| (e.to_lowercase(), g.to_string())))
        .collect()
}

/// Every definition of `name` in the files of `root` related to `from`: bodies
/// first, then the file asked from.
pub fn definitions(
    root: &Path,
    from: &Path,
    name: &str,
    languages: &Registry,
    open: &HashMap<PathBuf, Rope>,
    cancelled: &dyn Fn() -> bool,
) -> Vec<Place> {
    search(root, from, name, &scope(languages, from), open, cancelled)
}

pub(super) fn search(
    root: &Path,
    from: &Path,
    name: &str,
    scope: &Scope,
    open: &HashMap<PathBuf, Rope>,
    cancelled: &dyn Fn() -> bool,
) -> Vec<Place> {
    let mut found = Vec::new();
    if name.is_empty() || scope.is_empty() {
        return found;
    }
    let mut parsers: HashMap<&str, Parser> = HashMap::new();
    let entries = walk(root).flatten().take(MAX_VISITED);
    for entry in entries {
        if cancelled() || found.len() >= MAX_PLACES {
            break;
        }
        let path = entry.path();
        let extension = path.extension().and_then(|e| e.to_str()).map(str::to_lowercase);
        let Some((_, grammar)) = scope.iter().find(|s| Some(&s.0) == extension.as_ref()) else {
            continue;
        };
        let inside = path.strip_prefix(root).unwrap_or(path);
        if inside.components().any(|c| SKIPPED.iter().any(|s| c.as_os_str() == *s)) {
            continue;
        }
        let text = match open.get(path) {
            Some(rope) => rope.to_string(),
            None if entry.metadata().is_ok_and(|m| m.is_file() && m.len() <= MAX_BYTES) => {
                match std::fs::read_to_string(path) {
                    Ok(text) => text,
                    Err(_) => continue,
                }
            }
            None => continue,
        };
        // Parsing is only worth it where the name appears.
        if !text.contains(name) {
            continue;
        }
        let parser = parsers.entry(grammar.as_str()).or_insert_with(|| {
            let mut parser = Parser::new();
            if let Some(language) = tree_sitter_language(grammar) {
                // Without a language the parser finds nothing.
                let _ = parser.set_language(&language);
            }
            parser
        });
        if let Some(tree) = parser.parse(&text, None) {
            collect(tree.root_node(), text.as_bytes(), name, path, &mut found);
        }
    }
    found.sort_by(|a, b| {
        let key = |p: &Place| (!p.body, p.path != from, p.path.clone(), p.line, p.byte);
        key(a).cmp(&key(b))
    });
    found
}

/// The places to offer for a name met at `line` of `from`.
pub fn choose(mut places: Vec<Place>, from: &Path, line: usize) -> Vec<Place> {
    places.retain(|p| p.path != from || p.line != line);
    if places.iter().any(|p| p.body) {
        places.retain(|p| p.body);
    }
    if places.iter().any(|p| p.path == from) {
        places.retain(|p| p.path == from);
    }
    places
}

fn collect(root: Node, text: &[u8], name: &str, path: &Path, found: &mut Vec<Place>) {
    let mut cursor = root.walk();
    loop {
        let node = cursor.node();
        let named = node.child_count() == 0
            && node.kind().ends_with("identifier")
            && node.utf8_text(text).is_ok_and(|t| t == name);
        if named && let Some(body) = defines(node) {
            let at = node.start_position();
            found.push(Place { path: path.to_path_buf(), line: at.row, byte: at.column, body });
        }
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return;
            }
        }
    }
}

/// Whether this identifier is the name being defined, and if so with a body.
fn defines(node: Node) -> Option<bool> {
    let parent = node.parent()?;
    let is = |field: &str| parent.child_by_field_name(field) == Some(node);
    match parent.kind() {
        // `Type::name` in C++: judged as a whole.
        "qualified_identifier" if is("name") => defines(parent),
        "function_item"
        | "struct_item"
        | "enum_item"
        | "trait_item"
        | "type_item"
        | "const_item"
        | "static_item"
        | "union_item"
        | "macro_definition"
        | "enum_variant"
        | "function_definition"
        | "class_definition"
        | "function_declaration"
        | "generator_function_declaration"
        | "class_declaration"
        | "abstract_class_declaration"
        | "method_definition"
        | "interface_declaration"
        | "type_alias_declaration"
        | "enum_declaration"
        | "method_declaration"
        | "struct_declaration"
        | "record_declaration"
        | "property_declaration"
        | "delegate_declaration"
        | "enum_member_declaration"
        | "variable_declarator"
        | "preproc_def"
        | "preproc_function_def"
        | "enumerator"
        | "namespace_definition"
            if is("name") =>
        {
            Some(true)
        }
        "function_signature_item" | "function_signature" | "method_signature" if is("name") => {
            Some(false)
        }
        "mod_item" if is("name") => Some(parent.child_by_field_name("body").is_some()),
        // Without a body, C and C++ only mention the type.
        "struct_specifier" | "class_specifier" | "enum_specifier" | "union_specifier"
            if is("name") && parent.child_by_field_name("body").is_some() =>
        {
            Some(true)
        }
        "type_definition" if is("declarator") => Some(true),
        "function_declarator" if is("declarator") => {
            let mut above = parent.parent()?;
            while matches!(above.kind(), "pointer_declarator" | "reference_declarator") {
                above = above.parent()?;
            }
            match above.kind() {
                "function_definition" => Some(true),
                "declaration" | "field_declaration" => Some(false),
                _ => None,
            }
        }
        // A variable of a Python module, not of a function.
        "assignment" if is("left") => {
            let statement = parent.parent()?;
            (statement.parent()?.kind() == "module").then_some(true)
        }
        _ => None,
    }
}
