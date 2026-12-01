//! The files of a folder, as Git would see them, and their fuzzy ranking.
use crate::workspace::palette::{fold, score};
use crate::workspace::slashed;
use ignore::{Walk, WalkBuilder};
use std::path::{Path, PathBuf};

/// Beyond this, a folder is not a project.
const MAX_FILES: usize = 100_000;
/// Matches listed at once.
const MAX_SHOWN: usize = 200;

/// Walks `root`, hidden files included, ignored and internal ones excluded.
pub(super) fn walk(root: &Path) -> Walk {
    WalkBuilder::new(root)
        .hidden(false)
        .require_git(false)
        .sort_by_file_name(|a, b| a.cmp(b))
        .filter_entry(|e| e.file_name() != ".git" && e.file_name() != ".DS_Store")
        .build()
}

/// Paths relative to `root`. Empty if cancelled.
pub fn list_files(root: &Path, cancelled: &dyn Fn() -> bool) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in walk(root).flatten() {
        if cancelled() {
            return Vec::new();
        }
        if entry.file_type().is_some_and(|t| t.is_file())
            && let Ok(path) = entry.path().strip_prefix(root)
        {
            files.push(path.to_path_buf());
            if files.len() == MAX_FILES {
                break;
            }
        }
    }
    files
}

/// Indices of the best matches: those found in the file name come first.
pub fn rank_files(query: &str, files: &[PathBuf]) -> Vec<usize> {
    // Either separator may be typed.
    let query = fold(&slashed(Path::new(query)));
    if query.is_empty() {
        return (0..files.len().min(MAX_SHOWN)).collect();
    }
    let mut found: Vec<(i64, usize, usize)> = files
        .iter()
        .enumerate()
        .filter_map(|(i, path)| {
            let full = slashed(path);
            let name = path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
            let points = score(&query, &fold(&name))
                .map(|s| s + 1_000_000)
                .or_else(|| score(&query, &fold(&full)))?;
            Some((-points, full.len(), i))
        })
        .collect();
    found.sort_unstable();
    found.into_iter().take(MAX_SHOWN).map(|f| f.2).collect()
}
