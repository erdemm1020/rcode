//! Finding definitions and linked files without a language server.
use rcode::project::{Place, choose, definitions, linked_file};
use rcode::syntax::Registry;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

fn folder(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rcode-def-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    for (file, text) in files {
        let path = dir.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    rcode::workspace::identity(&dir)
}

/// `file:line` of every definition of `name`, looked for from `from`.
fn found(dir: &Path, from: &str, name: &str) -> Vec<String> {
    let languages = Registry::builtin();
    let places = definitions(dir, &dir.join(from), name, &languages, &HashMap::new(), &|| false);
    places.iter().map(|p| shown(dir, p)).collect()
}

fn shown(dir: &Path, place: &Place) -> String {
    let path = place.path.strip_prefix(dir).unwrap();
    let mark = if place.body { "" } else { "?" };
    format!("{}:{}{mark}", rcode::workspace::slashed(path), place.line + 1)
}

#[test]
fn typescript_definitions_are_found_across_files() {
    let dir = folder(
        "ts",
        &[
            ("main.ts", "import { helper, Shape } from \"./lib/util\";\nhelper();\n"),
            (
                "lib/util.ts",
                "export function helper() {}\nexport interface Shape {}\n\
                 export const limit = 3;\nclass Box { grow() {} }\n",
            ),
            ("notes.md", "function helper\n"),
        ],
    );
    assert_eq!(found(&dir, "main.ts", "helper"), ["lib/util.ts:1"]);
    assert_eq!(found(&dir, "main.ts", "Shape"), ["lib/util.ts:2"]);
    assert_eq!(found(&dir, "main.ts", "limit"), ["lib/util.ts:3"]);
    assert_eq!(found(&dir, "main.ts", "Box"), ["lib/util.ts:4"]);
    assert_eq!(found(&dir, "main.ts", "grow"), ["lib/util.ts:4"]);
    assert!(found(&dir, "main.ts", "missing").is_empty());
}

#[test]
fn python_rust_and_c_sharp_definitions_are_found() {
    let dir = folder(
        "many",
        &[
            ("app.py", "from tools import run\nrun()\n"),
            ("tools.py", "LIMIT = 2\n\ndef run():\n    local = 1\n\nclass Job:\n    pass\n"),
            ("src/main.rs", "fn main() { util::helper(); }\n"),
            ("src/util.rs", "pub struct Thing;\npub fn helper() {}\npub const MAX: u8 = 1;\n"),
            ("A.cs", "class Start { void Go() { new Tool().Use(); } }\n"),
            ("B.cs", "class Tool {\n    public void Use() {}\n}\n"),
        ],
    );
    assert_eq!(found(&dir, "app.py", "run"), ["tools.py:3"]);
    assert_eq!(found(&dir, "app.py", "Job"), ["tools.py:6"]);
    assert_eq!(found(&dir, "app.py", "LIMIT"), ["tools.py:1"]);
    assert!(found(&dir, "app.py", "local").is_empty(), "a local of a function");
    assert_eq!(found(&dir, "src/main.rs", "helper"), ["src/util.rs:2"]);
    assert_eq!(found(&dir, "src/main.rs", "Thing"), ["src/util.rs:1"]);
    assert_eq!(found(&dir, "src/main.rs", "MAX"), ["src/util.rs:3"]);
    assert_eq!(found(&dir, "A.cs", "Tool"), ["B.cs:1"]);
    assert_eq!(found(&dir, "A.cs", "Use"), ["B.cs:2"]);
}

#[test]
fn c_prototypes_are_told_apart_from_definitions() {
    let dir = folder(
        "c",
        &[
            ("main.c", "#include \"util.h\"\nint main(void) { return helper(1); }\n"),
            ("util.h", "int helper(int x);\n#define SIZE 4\ntypedef struct { int a; } Pair;\n"),
            ("util.c", "#include \"util.h\"\nint helper(int x) { return x; }\n"),
        ],
    );
    assert_eq!(found(&dir, "main.c", "helper"), ["util.c:2", "util.h:1?"]);
    assert_eq!(found(&dir, "main.c", "SIZE"), ["util.h:2"]);
    assert_eq!(found(&dir, "main.c", "Pair"), ["util.h:3"]);
}

#[test]
fn the_best_places_are_chosen() {
    let dir = folder(
        "choose",
        &[
            ("main.c", "static int twice(int x) { return 2 * x; }\nint a(void);\n"),
            ("other.c", "static int twice(int x) { return x + x; }\nint a(void) { return 1; }\n"),
        ],
    );
    let languages = Registry::builtin();
    let pick = |name: &str, line: usize| {
        let from = dir.join("main.c");
        let all = definitions(&dir, &from, name, &languages, &HashMap::new(), &|| false);
        let best = choose(all, &from, line);
        best.iter().map(|p| shown(&dir, p)).collect::<Vec<_>>()
    };
    // The file at hand comes first.
    assert_eq!(pick("twice", 9), ["main.c:1"]);
    // Standing on a definition: the others.
    assert_eq!(pick("twice", 0), ["other.c:1"]);
    // A definition with a body beats a prototype.
    assert_eq!(pick("a", 9), ["other.c:2"]);
}

#[test]
fn paths_written_in_the_code_lead_to_their_file() {
    let dir = folder(
        "paths",
        &[
            ("main.ts", ""),
            ("lib/util.ts", ""),
            ("lib/dir/index.ts", ""),
            ("style.css", ""),
            ("main.c", ""),
            ("inc/util.h", ""),
            ("src/main.rs", ""),
            ("src/util.rs", ""),
            ("src/net/mod.rs", ""),
            ("app.py", ""),
            ("pkg/tools.py", ""),
            ("README.md", ""),
            ("docs/guide.md", ""),
        ],
    );
    // The linked file and the underlined text, for a pointer on `on`.
    let link = |file: &str, line: &str, on: &str| {
        let column = line[..line.find(on).unwrap()].chars().count();
        linked_file(&dir.join(file), &dir, line, column).map(|(range, path)| {
            let text: String =
                line.chars().skip(range.start).take(range.end - range.start).collect();
            (text, rcode::workspace::slashed(path.strip_prefix(&dir).unwrap()))
        })
    };
    let to = |text: &str, path: &str| Some((text.to_string(), path.to_string()));
    assert_eq!(
        link("main.ts", "import a from \"./lib/util\";", "util"),
        to("./lib/util", "lib/util.ts")
    );
    assert_eq!(
        link("main.ts", "import a from './lib/util.js'", "lib"),
        to("./lib/util.js", "lib/util.ts")
    );
    assert_eq!(
        link("main.ts", "require(\"./lib/dir\")", "dir"),
        to("./lib/dir", "lib/dir/index.ts")
    );
    assert_eq!(link("main.ts", "load(\"style.css\")", "style"), to("style.css", "style.css"));
    assert_eq!(link("main.ts", "say(\"main\")", "main"), None, "a plain string");
    assert_eq!(link("main.ts", "import a from \"./lib/util\";", "import"), None);
    assert_eq!(link("main.c", "#include \"inc/util.h\"", "util"), to("inc/util.h", "inc/util.h"));
    assert_eq!(link("src/main.rs", "mod util;", "util"), to("util", "src/util.rs"));
    assert_eq!(link("src/main.rs", "pub mod net;", "net"), to("net", "src/net/mod.rs"));
    assert_eq!(
        link("app.py", "from pkg.tools import run", "tools"),
        to("pkg.tools", "pkg/tools.py")
    );
    assert_eq!(link("app.py", "import pkg.tools", "pkg"), to("pkg.tools", "pkg/tools.py"));
    assert_eq!(link("app.py", "from pkg.tools import run", "run"), None);
    assert_eq!(
        link("README.md", "Voir [le guide](docs/guide.md#debut).", "docs"),
        to("docs/guide.md#debut", "docs/guide.md")
    );
}
