use rcode::cli::{FileArg, parse};
use std::path::Path;

fn run(args: &[&str], existing: &[&str]) -> Result<rcode::cli::Cli, String> {
    parse(args.iter().map(Into::into), |p| existing.iter().any(|e| Path::new(e) == p))
}

fn file(path: &str, line: Option<usize>, column: Option<usize>) -> FileArg {
    FileArg { path: path.into(), line, column }
}

#[test]
fn no_argument_and_several_files() {
    assert!(run(&[], &[]).unwrap().files.is_empty());
    let files = run(&["a.rs", "b.rs"], &[]).unwrap().files;
    assert_eq!(files, [file("a.rs", None, None), file("b.rs", None, None)]);
}

#[test]
fn line_and_column_suffixes() {
    let files = run(&["a.rs:42", "b.rs:3:7"], &[]).unwrap().files;
    assert_eq!(files, [file("a.rs", Some(42), None), file("b.rs", Some(3), Some(7))]);
}

#[test]
fn existing_file_with_a_colon_is_taken_literally() {
    let files = run(&["log:12"], &["log:12"]).unwrap().files;
    assert_eq!(files, [file("log:12", None, None)]);
}

#[test]
fn colons_that_are_not_positions_stay_in_the_path() {
    let files = run(&[r"C:\x.rs", ":5", "a:", r"C:\y.rs:9"], &[]).unwrap().files;
    assert_eq!(files[0], file(r"C:\x.rs", None, None));
    assert_eq!(files[1], file(":5", None, None));
    assert_eq!(files[2], file("a:", None, None));
    assert_eq!(files[3], file(r"C:\y.rs", Some(9), None));
}

#[test]
fn flags_and_double_dash() {
    assert!(run(&["-h"], &[]).unwrap().help);
    assert!(run(&["--version"], &[]).unwrap().version);
    assert!(run(&["--nope"], &[]).is_err());
    let files = run(&["--", "-h"], &[]).unwrap().files;
    assert_eq!(files, [file("-h", None, None)]);
}

#[test]
fn install_font_flag() {
    assert!(run(&["--install-font"], &[]).unwrap().install_font);
}

#[test]
fn update_is_an_option() {
    assert!(run(&["--update"], &[]).unwrap().update);
    assert!(!run(&["--", "--update"], &[]).unwrap().update);
}
