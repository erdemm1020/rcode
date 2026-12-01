use rcode::workspace::explorer::Explorer;
use rcode::workspace::fsops;
use std::{fs, path::PathBuf};

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rcode-tree-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    rcode::workspace::identity(&dir)
}

fn sample(name: &str) -> PathBuf {
    let dir = tmp(name);
    fs::create_dir_all(dir.join("src/deep")).unwrap();
    fs::create_dir_all(dir.join(".git")).unwrap();
    for f in ["b.txt", "A.txt", ".env", "src/main.rs", "src/deep/x.rs"] {
        fs::write(dir.join(f), "").unwrap();
    }
    dir
}

fn names(e: &Explorer) -> Vec<&str> {
    e.rows()[1..].iter().map(|r| r.name.as_str()).collect()
}

#[test]
fn folders_come_first_and_git_internals_are_hidden() {
    let mut e = Explorer::new(&sample("list"), true);
    assert_eq!(names(&e), ["src", ".env", "A.txt", "b.txt"]);
    e.toggle_hidden();
    assert_eq!(names(&e), ["src", "A.txt", "b.txt"]);
}

#[test]
fn opening_and_closing_folders() {
    let dir = sample("toggle");
    let mut e = Explorer::new(&dir, false);
    e.select(1);
    assert_eq!(e.toggle(), None);
    assert_eq!(names(&e), ["src", "deep", "main.rs", "A.txt", "b.txt"]);
    e.select(3);
    assert_eq!(e.toggle(), Some(dir.join("src/main.rs")));
    e.collapse(); // on a file: go to its folder
    assert_eq!(e.selected().name, "src");
    e.collapse();
    assert_eq!(names(&e), ["src", "A.txt", "b.txt"]);
    e.select(0);
    e.collapse();
    assert_eq!(e.rows().len(), 4, "the root stays open");
}

#[test]
fn refresh_keeps_the_selection_and_reveal_opens_parents() {
    let dir = sample("refresh");
    let mut e = Explorer::new(&dir, false);
    assert!(e.reveal(&dir.join("src/deep/x.rs")));
    assert_eq!(e.selected().name, "x.rs");
    fs::write(dir.join("0.txt"), "").unwrap();
    e.refresh();
    assert_eq!(e.selected().name, "x.rs");
    assert!(names(&e).contains(&"0.txt"));
    assert!(!e.reveal(&std::env::temp_dir()));
}

#[test]
fn new_entries_go_into_the_selected_folder() {
    let dir = sample("target");
    let mut e = Explorer::new(&dir, false);
    assert_eq!(e.target_dir(), dir);
    e.select(1);
    assert_eq!(e.target_dir(), dir.join("src"));
    e.reveal(&dir.join("A.txt"));
    assert_eq!(e.target_dir(), dir);
}

#[test]
fn the_long_form_windows_gives_to_paths_is_shortened() {
    let short = |p: &str| rcode::workspace::without_verbatim(PathBuf::from(p));
    assert_eq!(short(r"\\?\C:\dir\a.rs"), PathBuf::from(r"C:\dir\a.rs"));
    assert_eq!(short(r"\\?\UNC\server\share\a"), PathBuf::from(r"\\server\share\a"));
    // These have no shorter spelling.
    for kept in [r"\\?\Volume{1}\a", r"C:\dir", "/home/a"] {
        assert_eq!(short(kept), PathBuf::from(kept));
    }
}

#[cfg(windows)]
#[test]
fn an_identity_has_no_long_form_prefix() {
    let dir = tmp("identity");
    assert!(!dir.to_string_lossy().starts_with(r"\\?\"), "{dir:?}");
}

#[test]
fn creating_never_overwrites() {
    let dir = tmp("create");
    let file = fsops::create_file(&dir, "a/b/c.rs").unwrap();
    assert!(file.is_file());
    fs::write(&file, "keep").unwrap();
    assert!(fsops::create_file(&dir, "a/b/c.rs").is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), "keep");
    assert!(fsops::create_dir(&dir, "d/e").unwrap().is_dir());
    assert!(fsops::create_dir(&dir, "d/e").is_err());
    assert!(fsops::create_file(&dir, "").is_err());
    assert!(fsops::create_file(&dir, "trailing/").is_err());
}

#[test]
fn renaming_never_overwrites_but_may_change_case() {
    let dir = tmp("rename");
    let (a, b) = (dir.join("a.txt"), dir.join("b.txt"));
    fs::write(&a, "A").unwrap();
    fs::write(&b, "B").unwrap();
    assert!(fsops::rename(&a, "b.txt").is_err());
    assert_eq!(fs::read_to_string(&b).unwrap(), "B");
    let upper = fsops::rename(&a, "A.txt").unwrap();
    assert_eq!(fs::read_to_string(&upper).unwrap(), "A");
    let moved = fsops::rename(&upper, "sub/a.txt").unwrap();
    assert!(moved.is_file() && !upper.exists());
}

#[cfg(unix)]
#[test]
fn deleting_a_link_leaves_its_target() {
    let dir = tmp("delete");
    fs::create_dir(dir.join("real")).unwrap();
    fs::write(dir.join("real/f"), "").unwrap();
    std::os::unix::fs::symlink(dir.join("real"), dir.join("link")).unwrap();
    fsops::delete(&dir.join("link")).unwrap();
    assert!(dir.join("real/f").exists() && !dir.join("link").exists());
    fsops::delete(&dir.join("real")).unwrap();
    assert!(!dir.join("real").exists());
}
