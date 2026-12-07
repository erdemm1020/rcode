//! `file:` URIs.
use std::path::{Path, PathBuf};

fn has_drive(text: &str) -> bool {
    let b = text.as_bytes();
    b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
}

pub fn path_to_uri(path: &Path) -> String {
    let text = path.to_string_lossy();
    // Windows adds this prefix to canonical paths.
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
    let text = match has_drive(text) {
        true => format!("/{}", text.replace('\\', "/")),
        false => text.to_string(),
    };
    let mut uri = String::from("file://");
    for byte in text.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' | b':' => {
                uri.push(char::from(byte));
            }
            _ => uri.push_str(&format!("%{byte:02X}")),
        }
    }
    uri
}

pub fn uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    if !rest.starts_with('/') {
        return None;
    }
    let mut bytes = Vec::with_capacity(rest.len());
    let mut input = rest.bytes();
    while let Some(byte) = input.next() {
        if byte != b'%' {
            bytes.push(byte);
            continue;
        }
        let digits = [input.next()?, input.next()?];
        let digits = std::str::from_utf8(&digits).ok()?;
        bytes.push(u8::from_str_radix(digits, 16).ok()?);
    }
    let text = String::from_utf8(bytes).ok()?;
    Some(match text.strip_prefix('/').filter(|t| has_drive(t)) {
        Some(windows) => PathBuf::from(windows[..1].to_uppercase() + &windows[1..]),
        None => PathBuf::from(text),
    })
}
