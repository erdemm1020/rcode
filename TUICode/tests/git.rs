//! Line differences and what Git says about a repository.
#[path = "support/repo.rs"]
mod repo;

use rcode::git::{Change, FileState, base_content, diff_lines, markers, parse_status};
use rcode::git::{project_diff, status, unified};

fn lines(text: &str) -> Vec<&str> {
    text.split_whitespace().collect()
}

#[test]
fn differences_between_lines() {
    let hunks = |a: &str, b: &str| -> Vec<(usize, usize, usize, usize)> {
        diff_lines(&lines(a), &lines(b))
            .iter()
            .map(|h| (h.old.start, h.old.end, h.new.start, h.new.end))
            .collect()
    };
    assert!(hunks("a b c", "a b c").is_empty());
    assert_eq!(hunks("a b c", "a x c"), [(1, 2, 1, 2)]);
    assert_eq!(hunks("a c", "a b c"), [(1, 1, 1, 2)]);
    assert_eq!(hunks("a b c", "a c"), [(1, 2, 1, 1)]);
    assert_eq!(hunks("", "a"), [(0, 0, 0, 1)]);
    assert_eq!(hunks("a b c d e", "x b c d y"), [(0, 1, 0, 1), (4, 5, 4, 5)]);
}

/// Applying the hunks to the old lines must give the new ones, whatever they are.
#[test]
fn hunks_always_rebuild_the_new_text() {
    let mut seed = 7u64;
    let mut random = move |n: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        (seed >> 33) % n
    };
    let words = ["a", "b", "c", "d"];
    for round in 0..300 {
        // The last rounds exceed the limit of the exact algorithm.
        let size = if round < 297 { 30 } else { 3000 };
        let mut make =
            |_| -> Vec<&str> { (0..random(size)).map(|_| words[random(4) as usize]).collect() };
        let (old, new) = (make(0), make(1));
        let (mut built, mut at) = (Vec::new(), 0);
        for h in diff_lines(&old, &new) {
            assert!(h.old.start >= at, "hunks are ordered");
            built.extend_from_slice(&old[at..h.old.start]);
            assert_eq!(built.len(), h.new.start);
            built.extend_from_slice(&new[h.new.clone()]);
            at = h.old.end;
        }
        built.extend_from_slice(&old[at..]);
        assert_eq!(built, new, "round {round}");
    }
}

#[test]
fn gutter_marks() {
    let marks = |a: &str, b: &str| markers(&diff_lines(&lines(a), &lines(b)), lines(b).len());
    assert_eq!(marks("a c", "a b c"), [(1, Change::Added)]);
    assert_eq!(marks("a b c", "a x y c"), [(1, Change::Modified), (2, Change::Modified)]);
    assert_eq!(marks("a b c", "a c"), [(1, Change::Removed)]);
    assert_eq!(marks("a b", "a"), [(0, Change::Removed)], "removed at the end");
}

#[test]
fn unified_output_with_context() {
    let old = "1 2 3 4 5 6 7 8 9 10 11 12";
    let new = "1 2 3 4 X 6 7 8 9 10 11 12 13";
    let text = unified("f.txt", &lines(old), &lines(new));
    assert_eq!(
        text,
        "--- a/f.txt\n+++ b/f.txt\n@@ -2,7 +2,7 @@\n 2\n 3\n 4\n-5\n+X\n 6\n 7\n 8\n\
         @@ -10,3 +10,4 @@\n 10\n 11\n 12\n+13\n"
    );
    assert_eq!(unified("f", &lines("a"), &lines("a")), "");
}

#[test]
fn porcelain_status_is_read() {
    let (branch, files) = parse_status(
        "## main...origin/main [ahead 1]\0 M a.txt\0?? new dir/\0A  s.rs\0R  to\0from\0UU c\0 D g\0",
    );
    assert_eq!(branch, "main");
    let expected = [
        ("a.txt", FileState::Modified),
        ("new dir/", FileState::Untracked),
        ("s.rs", FileState::Added),
        ("to", FileState::Modified),
        ("c", FileState::Conflict),
        ("g", FileState::Deleted),
    ];
    assert_eq!(files, expected.map(|(p, s)| (p.to_string(), s)));
    assert_eq!(parse_status("## No commits yet on trunk\0").0, "trunk");
    assert_eq!(parse_status("## HEAD (no branch)\0").0, "HEAD détachée");
}

#[test]
fn a_real_repository() {
    let dir = repo::repository("real");
    let clean = status(&dir.join("src")).unwrap();
    assert_eq!((clean.branch.as_str(), clean.root.as_path()), ("main", dir.as_path()));
    assert!(clean.files.is_empty() && !clean.head.is_empty());
    repo::write(&dir, "a.txt", "one\nTWO\n");
    repo::write(&dir, "new/c.txt", "c\n");
    repo::write(&dir, "x.log", "ignored\n");
    let now = status(&dir).unwrap();
    assert_eq!(now.state(&dir.join("a.txt")), Some(FileState::Modified));
    assert_eq!(now.state(&dir.join("new/c.txt")), Some(FileState::Untracked));
    assert_eq!(now.state(&dir.join("x.log")), None);
    assert!(now.contains_changes(&dir.join("new")) && !now.contains_changes(&dir.join("src")));
    assert_eq!(base_content(&dir.join("a.txt")).as_deref(), Some("one\ntwo\nthree\nfour\n"));
    assert_eq!(base_content(&dir.join("new/c.txt")).as_deref(), Some(""), "all new");
    assert_eq!(base_content(&dir.join("x.log")), None, "ignored files show no change");
    let diff = project_diff(&dir).unwrap();
    assert!(diff.contains("-two") && diff.contains("+TWO"), "{diff}");
}

#[test]
fn outside_a_repository_there_is_nothing() {
    let dir = repo::folder("outside");
    repo::write(&dir, "a.txt", "a\n");
    assert!(status(&dir).is_none());
    assert_eq!(base_content(&dir.join("a.txt")), None);
    assert!(project_diff(&dir).is_err());
}

#[test]
fn a_repository_without_commits() {
    let dir = repo::folder("empty");
    repo::git(&dir, &["init", "-q"]);
    repo::write(&dir, "a.txt", "a\n");
    let s = status(&dir).unwrap();
    assert_eq!((s.branch.as_str(), s.head.as_str()), ("main", ""));
    assert_eq!(base_content(&dir.join("a.txt")).as_deref(), Some(""));
}
