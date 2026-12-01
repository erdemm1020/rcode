use rcode::text::Document;
use std::{fs, path::PathBuf};

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rcode-test-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn missing_file_is_created_on_save_with_parents() {
    let path = tmp("new").join("a/b/new.rs");
    let mut d = Document::open(&path).unwrap();
    assert!(!path.exists() && !d.is_modified());
    d.insert_text("fn main() {}\n");
    d.save().unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "fn main() {}\n");
    assert!(!d.is_modified());
}

#[test]
fn crlf_and_bom_survive_a_round_trip() {
    let path = tmp("crlf").join("f.txt");
    fs::write(&path, "\u{feff}a\r\nb\r\n").unwrap();
    let mut d = Document::open(&path).unwrap();
    assert_eq!(d.text(), "a\r\nb\r\n");
    d.save().unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "\u{feff}a\r\nb\r\n");
}

#[test]
fn non_utf8_files_are_refused() {
    let path = tmp("bin").join("f.bin");
    fs::write(&path, [0xff, 0xfe, 0x00]).unwrap();
    assert!(Document::open(&path).is_err());
}

#[test]
fn external_changes_are_detected() {
    let path = tmp("ext").join("f.txt");
    fs::write(&path, "a").unwrap();
    let mut d = Document::open(&path).unwrap();
    assert!(!d.changed_on_disk());
    fs::write(&path, "bbbb").unwrap();
    assert!(d.changed_on_disk());
    d.save().unwrap();
    assert!(!d.changed_on_disk());
}

#[cfg(unix)]
#[test]
fn save_keeps_permissions_and_symlinks() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tmp("perm");
    let (target, link) = (dir.join("run.sh"), dir.join("link"));
    fs::write(&target, "a").unwrap();
    fs::set_permissions(&target, fs::Permissions::from_mode(0o750)).unwrap();
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let mut d = Document::open(&link).unwrap();
    d.insert_text("b");
    d.save().unwrap();
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(fs::read_to_string(&target).unwrap(), "ba");
    assert_eq!(fs::metadata(&target).unwrap().permissions().mode() & 0o777, 0o750);
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 2, "temp file left behind");
}

#[cfg(unix)]
#[test]
fn read_only_files_are_not_overwritten() {
    use std::os::unix::fs::PermissionsExt;
    let path = tmp("ro").join("f.txt");
    fs::write(&path, "a").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
    let mut d = Document::open(&path).unwrap();
    d.insert_text("b");
    assert!(d.save().is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "a");
}

#[test]
fn reloading_follows_the_disk_keeps_the_place_and_can_be_undone() {
    let path = tmp("reload").join("f.txt");
    fs::write(&path, "one\ntwo\nthree\n").unwrap();
    let mut d = Document::open(&path).unwrap();
    d.goto(3, 3);
    d.take_edits();
    fs::write(&path, "zero\none\ntwo\nthree\n").unwrap();
    assert!(d.reload().unwrap());
    assert_eq!(d.text(), "zero\none\ntwo\nthree\n");
    assert_eq!(d.line_col(d.cursor()), (3, 2), "still on the same text");
    assert!(!d.is_modified() && !d.changed_on_disk());
    assert_eq!(d.take_edits().unwrap()[0].text, "zero\n", "only the difference");
    d.undo();
    assert_eq!(d.text(), "one\ntwo\nthree\n");
    assert!(d.is_modified());
}

#[test]
fn reloading_inside_the_changed_part_keeps_line_and_column() {
    let path = tmp("reload-inside").join("f.txt");
    fs::write(&path, "aaa\nbbb\nccc\n").unwrap();
    let mut d = Document::open(&path).unwrap();
    d.goto(2, 3);
    fs::write(&path, "xx\nyyyy\nzz\n").unwrap();
    d.reload().unwrap();
    assert_eq!(d.line_col(d.cursor()), (1, 2));
    // Touched but identical: nothing changes.
    fs::write(&path, "xx\nyyyy\nzz\n").unwrap();
    assert!(!d.reload().unwrap() && !d.changed_on_disk());
    fs::write(&path, [0xff]).unwrap();
    assert!(d.reload().is_err());
    assert_eq!(d.text(), "xx\nyyyy\nzz\n");
}
