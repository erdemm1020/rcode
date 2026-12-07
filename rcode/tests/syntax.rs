use rcode::syntax::{self, Grammar, Registry};
use rcode::text::{Document, Motion};
use std::{fs, path::Path, path::PathBuf};

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rcode-syn-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn language(file: &str) -> Option<String> {
    Registry::builtin().detect(Path::new(file)).map(|l| l.name.clone())
}

fn grammar_of(file: &str) -> Grammar {
    let registry = Registry::builtin();
    let name = registry.detect(Path::new(file)).unwrap().grammar.clone().unwrap();
    Grammar::load(&name).unwrap()
}

#[test]
fn files_are_recognised_by_extension() {
    for (file, expected) in [
        ("src/main.rs", "Rust"),
        ("a.c", "C"),
        ("a.h", "C++"),
        ("A.CPP", "C++"),
        ("a.mjs", "JavaScript"),
        ("a.jsx", "JavaScript"),
        ("a.ts", "TypeScript"),
        ("a.tsx", "TSX"),
        ("a.py", "Python"),
        ("a.cs", "C#"),
        ("README.md", "Markdown"),
        ("ci.yml", "YAML"),
        ("ci.yaml", "YAML"),
        ("a.xml", "XML"),
        ("MainWindow.axaml", "XML"),
        ("App.XAML", "XML"),
        ("App.csproj", "XML"),
        ("icon.svg", "XML"),
        ("app.config", "XML"),
        ("programView.axaml.cs", "C#"),
    ] {
        assert_eq!(language(file).as_deref(), Some(expected), "{file}");
    }
    assert_eq!(language("notes.txt"), None);
    assert_eq!(language("Makefile"), None);
}

#[test]
fn every_builtin_language_has_a_server_and_a_grammar_that_loads() {
    let registry = Registry::builtin();
    assert_eq!(registry.languages().len(), 13);
    for language in registry.languages() {
        assert!(language.server.is_some(), "{}", language.name);
        let grammar = language.grammar.as_deref().unwrap();
        Grammar::load(grammar).unwrap_or_else(|e| panic!("{}: {e}", language.name));
    }
}

#[test]
fn user_files_override_field_by_field_and_add_languages() {
    let dir = tmp("user");
    fs::write(dir.join("rust.toml"), "tab_width = 2\n[server]\ncommand = \"mine\"").unwrap();
    fs::write(
        dir.join("jsonc.toml"),
        "name = \"JSONC\"\ngrammar = \"javascript\"\nextensions = [\"jsonc\"]",
    )
    .unwrap();
    let (registry, errors) = Registry::load(Some(&dir));
    assert!(errors.is_empty(), "{errors:?}");
    let rust = registry.detect(Path::new("x.rs")).unwrap();
    assert_eq!((rust.name.as_str(), rust.tab_width), ("Rust", Some(2)));
    assert_eq!(rust.server.as_ref().unwrap().command, "mine");
    assert_eq!(registry.detect(Path::new("x.jsonc")).unwrap().name, "JSONC");
}

#[test]
fn broken_language_files_are_reported_and_ignored() {
    let dir = tmp("broken");
    fs::write(dir.join("rust.toml"), "tab_widht = 2").unwrap();
    fs::write(dir.join("x.toml"), "name = \"X\"\ngrammar = \"cobol\"").unwrap();
    let (registry, errors) = Registry::load(Some(&dir));
    assert_eq!(errors.len(), 2, "{errors:?}");
    assert_eq!(registry.detect(Path::new("x.rs")).unwrap().tab_width, None);
}

/// Capture name painted at the first occurrence of `needle`.
fn capture(file: &str, code: &str, needle: &str) -> String {
    let grammar = grammar_of(file);
    let doc = Document::new(code);
    let tree = syntax::parse(&grammar, doc.rope(), None).unwrap();
    let painted = syntax::paint(&grammar, &tree, doc.rope(), 0..code.len());
    let at = code.find(needle).unwrap();
    painted[at].map_or(String::new(), |id| grammar.capture_name(id).to_string())
}

#[track_caller]
fn check(file: &str, code: &str, expected: &[(&str, &str)]) {
    for (needle, name) in expected {
        let found = capture(file, code, needle);
        assert!(found.starts_with(name), "{file}: {needle:?} is {found:?}, not {name:?}");
    }
}

#[test]
fn rust_highlighting() {
    let code = "// note\nfn go(n: u32) { println!(\"hi\"); other(n) }";
    check(
        "a.rs",
        code,
        &[
            ("// note", "comment"),
            ("fn", "keyword"),
            ("go", "function"),
            ("u32", "type"),
            ("\"hi\"", "string"),
            ("other", "function"),
        ],
    );
}

#[test]
fn c_and_cpp_highlighting() {
    check(
        "a.c",
        "int main(void) { return 42; }",
        &[("int", "type"), ("main", "function"), ("return", "keyword"), ("42", "number")],
    );
    // C++ builds on the C rules.
    check(
        "a.cpp",
        "class A { int f() { return 1; } };",
        &[("class", "keyword"), ("int", "type"), ("return", "keyword")],
    );
}

#[test]
fn javascript_family_highlighting() {
    check(
        "a.js",
        "const x = go('s');",
        &[("const", "keyword"), ("go", "function"), ("'s'", "string")],
    );
    check(
        "a.ts",
        "interface P { n: number }\nfunction f(p: P) {}",
        &[
            ("interface", "keyword"),
            ("number", "type"),
            ("function", "keyword"),
            ("f(", "function"),
        ],
    );
    check(
        "a.tsx",
        "const a = <div id=\"x\">hi</div>;",
        &[("const", "keyword"), ("div", "tag"), ("id", "attribute"), ("\"x\"", "string")],
    );
}

#[test]
fn python_csharp_and_yaml_highlighting() {
    check(
        "a.py",
        "def go():\n    return 'x'  # c",
        &[("def", "keyword"), ("go", "function"), ("'x'", "string"), ("# c", "comment")],
    );
    check(
        "a.cs",
        "class A { void Go() { var s = \"x\"; } }",
        &[("class", "keyword"), ("Go", "function"), ("\"x\"", "string")],
    );
    check(
        "a.yml",
        "name: value\nn: 3 # c",
        &[("name", "property"), ("value", "string"), ("3", "number"), ("# c", "comment")],
    );
}

#[test]
fn markdown_highlights_blocks_and_inline_text() {
    let code = "# Title\n\nSome `code` and **bold** [link](http://x)\n";
    check(
        "a.md",
        code,
        &[
            ("Title", "text.title"),
            ("code", "text.literal"),
            ("bold", "text.strong"),
            ("link", "text.reference"),
            ("http", "text.uri"),
        ],
    );
}

#[test]
fn painting_part_of_a_file_matches_painting_it_all() {
    let grammar = grammar_of("a.rs");
    let doc = Document::new("fn a() {}\n/* long\ncomment */\nfn b() {}\n");
    let tree = syntax::parse(&grammar, doc.rope(), None).unwrap();
    let all = syntax::paint(&grammar, &tree, doc.rope(), 0..doc.rope().len_bytes());
    let part = syntax::paint(&grammar, &tree, doc.rope(), 18..30);
    assert_eq!(part, all[18..30]);
}

#[test]
fn syntax_errors_are_located() {
    let grammar = grammar_of("a.c");
    let find = |code: &str| {
        let doc = Document::new(code);
        syntax::errors(&syntax::parse(&grammar, doc.rope(), None).unwrap())
    };
    assert!(find("int x = 1;\n").is_empty());
    let missing = find("int a;\nint x = 1\n");
    assert_eq!(missing.len(), 1);
    assert_eq!((missing[0].row, missing[0].message.as_str()), (1, "« ; » manquant"));
    let broken = find("int a;\n)))(\n");
    assert!(!broken.is_empty() && broken[0].message == "Erreur de syntaxe");
    assert_eq!(broken[0].row, 1);
}

/// Edits the tree as the editor does, then compares with a parse from scratch.
fn assert_incremental(doc: &mut Document, grammar: &Grammar, tree: &mut syntax::Tree) {
    for edit in doc.take_edits().expect("few edits") {
        tree.edit(&syntax::input_edit(&edit));
    }
    *tree = syntax::parse(grammar, doc.rope(), Some(tree)).unwrap();
    let fresh = syntax::parse(grammar, doc.rope(), None).unwrap();
    assert_eq!(tree.root_node().to_sexp(), fresh.root_node().to_sexp(), "{:?}", doc.text());
    assert_eq!(tree.root_node().end_byte(), fresh.root_node().end_byte());
}

#[test]
fn incremental_parsing_follows_every_kind_of_edit() {
    let grammar = grammar_of("a.rs");
    let mut doc = Document::new("fn a() {\r\n    let é = \"ü\";\r\n}\r\n");
    let mut tree = syntax::parse(&grammar, doc.rope(), None).unwrap();
    doc.goto(2, 5);
    doc.insert_text("// 日本\n\t");
    assert_incremental(&mut doc, &grammar, &mut tree);
    doc.move_cursor(Motion::DocEnd, false);
    doc.insert_text("struct S;\n\nfn b() {}");
    doc.goto(1, 4);
    doc.delete_forward();
    assert_incremental(&mut doc, &grammar, &mut tree);
    doc.select_all();
    doc.indent();
    assert_incremental(&mut doc, &grammar, &mut tree);
    doc.replace_all("fn", "pub fn", true);
    assert_incremental(&mut doc, &grammar, &mut tree);
    while doc.undo() {
        assert_incremental(&mut doc, &grammar, &mut tree);
    }
    assert!(!tree.root_node().has_error());
}

#[test]
fn a_flood_of_edits_asks_for_a_full_parse() {
    let mut doc = Document::new(&"a\n".repeat(2000));
    doc.replace_all("a", "b", true);
    assert!(doc.take_edits().is_none());
    doc.insert_text("x");
    assert_eq!(doc.take_edits().map(|e| e.len()), Some(1));
}

#[test]
fn a_missing_token_is_reported_after_the_code_not_after_a_comment() {
    let code = "int a;\nint x = 1 // one\n// two\n";
    let grammar = grammar_of("a.c");
    let doc = Document::new(code);
    let errors = syntax::errors(&syntax::parse(&grammar, doc.rope(), None).unwrap());
    assert_eq!(errors.len(), 1);
    assert_eq!((errors[0].row, errors[0].start), (1, code.find(" //").unwrap()));
}
