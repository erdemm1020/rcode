//! Finding files and text in a folder.
use rcode::project::{Hit, MAX_HITS, grep, list_files, rank_files};
use ropey::Rope;
use std::collections::HashMap;
use std::{fs, path::Path, path::PathBuf};

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rcode-find-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    rcode::workspace::identity(&dir)
}

fn write(dir: &Path, file: &str, content: &[u8]) {
    let path = dir.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn search(dir: &Path, text: &str, case: bool, open: HashMap<PathBuf, Rope>) -> (Vec<Hit>, bool) {
    let mut found = Vec::new();
    let cut = grep(dir, text, case, &open, &|| false, &mut |hits| found.extend(hits));
    (found, cut)
}

#[test]
fn ignored_and_internal_files_are_left_out() {
    let dir = tmp("ignore");
    for file in ["src/a.rs", ".env", "target/x.o", ".git/config", "b.log", "sub/keep.log"] {
        write(&dir, file, b"");
    }
    write(&dir, ".gitignore", b"target/\n*.log\n!sub/keep.log\n");
    let files: Vec<String> = list_files(&dir, &|| false)
        .iter()
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .collect();
    assert_eq!(files, [".env", ".gitignore", "src/a.rs", "sub/keep.log"]);
    assert!(list_files(&dir, &|| true).is_empty(), "cancelled at once");
}

#[test]
fn file_names_weigh_more_than_folders() {
    let files: Vec<PathBuf> = ["main/other.rs", "src/main.rs", "src/domain.rs", "docs/m-a-i-n.md"]
        .iter()
        .map(PathBuf::from)
        .collect();
    let ranked = |q: &str| -> Vec<String> {
        rank_files(q, &files).iter().map(|&i| files[i].display().to_string()).collect()
    };
    assert_eq!(ranked("main")[..2], ["src/main.rs", "src/domain.rs"]);
    assert_eq!(ranked("srcmr")[0], "src/main.rs");
    assert_eq!(ranked("").len(), 4);
    assert!(ranked("zzz").is_empty());
}

#[test]
fn text_is_found_with_its_place() {
    let dir = tmp("grep");
    write(&dir, "a.txt", "premier\r\néé Needle needle\n".as_bytes());
    write(&dir, "b/c.txt", b"nothing\n  needle here\n");
    let (hits, cut) = search(&dir, "needle", false, HashMap::new());
    assert!(!cut);
    let places: Vec<_> = hits.iter().map(|h| (h.path.clone(), h.line, h.byte)).collect();
    // One result per line, at its first match; the column is in bytes.
    assert_eq!(places, [(dir.join("a.txt"), 1, 5), (dir.join("b/c.txt"), 1, 2)]);
    assert_eq!(hits[1].preview, "needle here");
    let (hits, _) = search(&dir, "needle", true, HashMap::new());
    assert_eq!(hits[0].byte, 12);
    assert!(search(&dir, "", false, HashMap::new()).0.is_empty());
}

#[test]
fn binary_files_are_skipped_and_unsaved_text_is_searched() {
    let dir = tmp("grep-open");
    write(&dir, "bin", b"needle\0needle");
    write(&dir, "latin1", b"needle \xe9");
    write(&dir, "a.txt", b"old\n");
    let open = HashMap::from([(dir.join("a.txt"), Rope::from_str("unsaved needle\n"))]);
    let (hits, _) = search(&dir, "needle", false, open);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].preview, "unsaved needle");
}

#[test]
fn results_are_limited() {
    let dir = tmp("grep-limit");
    write(&dir, "a.txt", "x\n".repeat(MAX_HITS + 50).as_bytes());
    let (hits, cut) = search(&dir, "x", false, HashMap::new());
    assert!(cut);
    assert_eq!(hits.len(), MAX_HITS);
}

#[cfg(windows)]
#[test]
fn both_separators_find_a_file() {
    let files = [PathBuf::from(r"src\main.rs"), PathBuf::from("notes.md")];
    assert_eq!(rank_files("src/main", &files), [0]);
    assert_eq!(rank_files(r"src\main", &files), [0]);
}
