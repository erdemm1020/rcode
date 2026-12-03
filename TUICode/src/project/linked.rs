//! Files named in the code: includes, imports, modules and Markdown links.
use std::ops::Range;
use std::path::{Path, PathBuf};

/// Longer lines are not read for links.
const MAX_LINE: usize = 2000;
const SCRIPTS: [&str; 6] = ["ts", "tsx", "js", "jsx", "mjs", "cjs"];

/// The file named at `column` (in chars) of a line of `file`, and the chars
/// naming it. `root` is the project folder.
pub fn linked_file(
    file: &Path,
    root: &Path,
    line: &str,
    column: usize,
) -> Option<(Range<usize>, PathBuf)> {
    let chars: Vec<char> = line.trim_end_matches(['\n', '\r']).chars().take(MAX_LINE).collect();
    let line: String = chars.iter().collect();
    let extension = file.extension()?.to_str()?.to_lowercase();
    let folder = file.parent()?;
    let found = match extension.as_str() {
        "rs" => module(file, &line, column),
        "py" | "pyi" => python(folder, root, &line, column),
        _ => None,
    };
    if found.is_some() {
        return found;
    }
    let markdown = matches!(extension.as_str(), "md" | "markdown");
    let range = match markdown {
        true => target(&chars, column)?,
        false => quoted(&chars, column)?,
    };
    let written: String = chars[range.clone()].iter().collect();
    let name = written.split(['#', '?']).next().unwrap_or("");
    if name.is_empty() || name.contains("://") {
        return None;
    }
    let importing = ["import", "require", "from", "include"].iter().any(|w| line.contains(w));
    let guess = importing || name.starts_with("./") || name.starts_with("../");
    let mut candidates = vec![folder.join(name)];
    if markdown || line.trim_start().starts_with('#') {
        let bare = name.trim_start_matches('/');
        candidates.extend([root.join(bare), root.join("include").join(bare)]);
    }
    if guess && SCRIPTS.contains(&extension.as_str()) {
        let base = folder.join(name);
        // TypeScript projects often write the name of the compiled file.
        if let Some(stem) = name.strip_suffix(".js").or_else(|| name.strip_suffix(".jsx")) {
            candidates.extend(["ts", "tsx"].map(|e| folder.join(format!("{stem}.{e}"))));
        }
        candidates.extend(SCRIPTS.map(|e| folder.join(format!("{name}.{e}"))));
        candidates.extend(SCRIPTS.map(|e| base.join(format!("index.{e}"))));
    }
    existing(candidates).map(|path| (range, path))
}

fn existing(candidates: Vec<PathBuf>) -> Option<PathBuf> {
    candidates.into_iter().find(|p| p.is_file()).map(|p| crate::workspace::identity(&p))
}

/// The inside of the quotes (or `<>` of an include) around `column`.
fn quoted(chars: &[char], column: usize) -> Option<Range<usize>> {
    let include = chars.iter().find(|c| !c.is_whitespace()) == Some(&'#');
    let mut at = 0;
    while at < chars.len() {
        let close = match chars[at] {
            quote @ ('"' | '\'' | '`') => quote,
            '<' if include => '>',
            _ => {
                at += 1;
                continue;
            }
        };
        let end = at + 1 + chars[at + 1..].iter().position(|&c| c == close)?;
        if (at..=end).contains(&column) {
            return Some(at + 1..end);
        }
        at = end + 1;
    }
    None
}

/// The address of a Markdown link `](address)` around `column`.
fn target(chars: &[char], column: usize) -> Option<Range<usize>> {
    (1..chars.len()).filter(|&i| chars[i] == '(' && chars[i - 1] == ']').find_map(|open| {
        let end = open + chars[open..].iter().position(|&c| c == ')')?;
        (open..=end).contains(&column).then_some(open + 1..end)
    })
}

/// Runs of the chars accepted by `inside`, as ranges.
fn words(line: &str, inside: impl Fn(char) -> bool) -> Vec<(Range<usize>, String)> {
    let mut found: Vec<(Range<usize>, String)> = Vec::new();
    for (i, c) in line.chars().enumerate() {
        if !inside(c) {
            continue;
        }
        match found.last_mut().filter(|w| w.0.end == i) {
            Some((range, word)) => {
                range.end += 1;
                word.push(c);
            }
            None => found.push((i..i + 1, c.to_string())),
        }
    }
    found
}

/// Rust: `mod name;`.
fn module(file: &Path, line: &str, column: usize) -> Option<(Range<usize>, PathBuf)> {
    let all = words(line, |c| c.is_alphanumeric() || c == '_');
    let keyword = all.iter().position(|w| w.1 == "mod")?;
    let (range, name) = all.get(keyword + 1)?;
    if !range.contains(&column) || !line.trim_end().ends_with(';') {
        return None;
    }
    let stem = file.file_stem()?.to_str()?;
    let mut folder = file.parent()?.to_path_buf();
    if !matches!(stem, "main" | "lib" | "mod") {
        folder.push(stem);
    }
    let candidates = vec![folder.join(format!("{name}.rs")), folder.join(name).join("mod.rs")];
    existing(candidates).map(|path| (range.clone(), path))
}

/// Python: the modules of `import a.b` and `from .a import b`.
fn python(
    folder: &Path,
    root: &Path,
    line: &str,
    column: usize,
) -> Option<(Range<usize>, PathBuf)> {
    let all = words(line, |c| c.is_alphanumeric() || c == '_' || c == '.');
    let first = all.first()?.1.as_str();
    let modules = match first {
        "from" => all.get(1..2)?,
        "import" => all.get(1..)?,
        _ => return None,
    };
    let (range, name) = modules.iter().find(|w| w.0.contains(&column))?;
    let dots = name.chars().take_while(|&c| c == '.').count();
    let parts: PathBuf = name[dots..].split('.').filter(|p| !p.is_empty()).collect();
    let bases = match dots {
        0 => vec![folder.to_path_buf(), root.to_path_buf()],
        _ => vec![folder.ancestors().nth(dots - 1)?.to_path_buf()],
    };
    let candidates = bases.iter().flat_map(|base| {
        let path = base.join(&parts);
        [path.with_extension("py"), path.join("__init__.py")]
    });
    existing(candidates.collect()).map(|path| (range.clone(), path))
}
