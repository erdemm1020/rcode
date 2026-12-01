//! Protocol helpers: framing, URIs, positions, project roots.
use rcode::lsp::position::{Encoding, Position, from_position, to_position};
use rcode::lsp::transport::{read_message, write_message};
use rcode::lsp::uri::{path_to_uri, uri_to_path};
use rcode::lsp::{root_for, spawn};
use rcode::syntax::Server;
use ropey::Rope;
use serde_json::json;
use std::{fs, io::BufReader, path::Path, path::PathBuf};

#[test]
fn messages_are_framed_by_their_length_in_bytes() {
    let mut wire = Vec::new();
    write_message(&mut wire, &json!({"é": 1})).unwrap();
    write_message(&mut wire, &json!([2])).unwrap();
    assert!(wire.starts_with(b"Content-Length: 8\r\n\r\n"));
    let mut reader = BufReader::new(&wire[..]);
    assert_eq!(read_message(&mut reader).unwrap(), Some(json!({"é": 1})));
    assert_eq!(read_message(&mut reader).unwrap(), Some(json!([2])));
    assert_eq!(read_message(&mut reader).unwrap(), None);
}

#[test]
fn broken_frames_are_errors() {
    for wire in [
        "Content-Length: x\r\n\r\n",
        "Content-Length: 9\r\n\r\n{}",
        "A: 1\r\n\r\n{}",
        "Content-Length: 999999999999\r\n\r\n",
    ] {
        assert!(read_message(&mut BufReader::new(wire.as_bytes())).is_err(), "{wire:?}");
    }
}

#[test]
fn paths_become_uris_and_back() {
    let uri = path_to_uri(Path::new("/tmp/a b/é#.rs"));
    assert_eq!(uri, "file:///tmp/a%20b/%C3%A9%23.rs");
    assert_eq!(uri_to_path(&uri), Some(PathBuf::from("/tmp/a b/é#.rs")));
    assert_eq!(path_to_uri(Path::new(r"\\?\C:\x y\z.cs")), "file:///C:/x%20y/z.cs");
    assert_eq!(uri_to_path("file:///c%3A/z.cs"), Some(PathBuf::from("C:/z.cs")));
    assert_eq!(uri_to_path("untitled:1"), None);
}

#[test]
fn positions_count_in_the_negotiated_unit() {
    let rope = Rope::from_str("a\né😀x\r\n");
    let x = 4; // chars: a \n é 😀 x
    for (encoding, character) in [(Encoding::Utf8, 6), (Encoding::Utf16, 3)] {
        let position = Position { line: 1, character };
        assert_eq!(to_position(&rope, x, encoding), position);
        assert_eq!(from_position(&rope, position, encoding), x);
    }
    // Out of range positions are clamped to the line or the text.
    let far = Position { line: 1, character: 99 };
    assert_eq!(from_position(&rope, far, Encoding::Utf16), 5);
    let after = Position { line: 99, character: 0 };
    assert_eq!(from_position(&rope, after, Encoding::Utf16), rope.len_chars());
}

#[test]
fn the_project_root_is_the_outermost_marker_inside_the_repository() {
    let dir = std::env::temp_dir().join(format!("rcode-root-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("repo/.git")).unwrap();
    fs::create_dir_all(dir.join("repo/crates/a/src")).unwrap();
    fs::write(dir.join("Cargo.toml"), "").unwrap(); // above the repository: ignored
    fs::write(dir.join("repo/Cargo.toml"), "").unwrap();
    fs::write(dir.join("repo/crates/a/Cargo.toml"), "").unwrap();
    let file = dir.join("repo/crates/a/src/lib.rs");
    let markers = ["Cargo.toml".to_string()];
    assert_eq!(root_for(&file, &markers, None), dir.join("repo"));
    // Without a marker: the repository, else the opened folder, else the file's.
    assert_eq!(root_for(&file, &[], None), dir.join("repo"));
    let loose = dir.join("loose/x/y.py");
    fs::create_dir_all(loose.parent().unwrap()).unwrap();
    assert_eq!(root_for(&loose, &[], Some(&dir.join("loose"))), dir.join("loose"));
    assert_eq!(root_for(&loose, &[], None), dir.join("loose/x"));
}

#[test]
fn a_missing_server_is_a_plain_not_found_error() {
    let server = Server { command: "rcode-no-such-server".into(), args: vec![] };
    let error = spawn(&server, Path::new(".")).err().unwrap();
    assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
}
