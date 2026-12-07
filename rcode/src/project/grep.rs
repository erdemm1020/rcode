//! Plain text search through the files.
use super::files::walk;
use crate::text::search::Matcher;
use ropey::Rope;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Results after which the search stops.
pub const MAX_HITS: usize = 1000;
/// Larger files are not searched.
const MAX_BYTES: u64 = 16 * 1024 * 1024;
/// A zero byte in this much of a file marks it as binary.
const SNIFFED: usize = 8192;
const PREVIEW: usize = 200;

/// A line containing the text.
pub struct Hit {
    pub path: PathBuf,
    /// Zero-based.
    pub line: usize,
    /// Byte column of the first match.
    pub byte: usize,
    pub preview: String,
}

fn read(path: &Path) -> Option<String> {
    if std::fs::metadata(path).ok()?.len() > MAX_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    if bytes[..bytes.len().min(SNIFFED)].contains(&0) {
        return None;
    }
    String::from_utf8(bytes).ok()
}

/// What is shown of a line.
pub fn preview(line: &str) -> String {
    line.trim().chars().take(PREVIEW).collect()
}

/// Sends the hits file by file. `open` holds the unsaved text of some files.
/// True when stopped at `MAX_HITS`.
pub fn grep(
    root: &Path,
    text: &str,
    case_sensitive: bool,
    open: &HashMap<PathBuf, Rope>,
    cancelled: &dyn Fn() -> bool,
    emit: &mut dyn FnMut(Vec<Hit>),
) -> bool {
    if text.is_empty() {
        return false;
    }
    let matcher = Matcher::new(text, case_sensitive);
    let mut total = 0;
    for entry in walk(root).flatten() {
        if cancelled() {
            return false;
        }
        if !entry.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let path = entry.path();
        let content = match open.get(path) {
            Some(rope) => rope.to_string(),
            None => match read(path) {
                Some(content) => content,
                None => continue,
            },
        };
        // A quick refusal of whole files.
        if case_sensitive && !content.contains(text) {
            continue;
        }
        let mut hits = Vec::new();
        for (number, line) in content.lines().enumerate() {
            let Some(at) = matcher.matches(line.chars()).next() else { continue };
            if total == MAX_HITS {
                emit(hits);
                return true;
            }
            total += 1;
            hits.push(Hit {
                path: path.to_path_buf(),
                line: number,
                byte: line.char_indices().nth(at).map_or(0, |c| c.0),
                preview: preview(line),
            });
        }
        if !hits.is_empty() {
            emit(hits);
        }
    }
    false
}
