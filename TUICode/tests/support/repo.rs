//! A throwaway Git repository, isolated from the user's configuration.
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{fs, path};

pub fn git(dir: &Path, args: &[&str]) {
    let done = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
        .args(["-c", "commit.gpgsign=false", "-c", "init.defaultBranch=main"])
        .args(args)
        .env("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" })
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .expect("git runs");
    assert!(done.status.success(), "{args:?}: {}", String::from_utf8_lossy(&done.stderr));
}

pub fn write(dir: &Path, file: &str, content: &str) {
    let path = dir.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

pub fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rcode-git-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    path::Path::canonicalize(&dir).unwrap()
}

/// One commit with `a.txt` and `src/b.txt`, ignoring `*.log`.
pub fn repository(name: &str) -> PathBuf {
    let dir = folder(name);
    git(&dir, &["init", "-q"]);
    write(&dir, "a.txt", "one\ntwo\nthree\nfour\n");
    write(&dir, "src/b.txt", "b\n");
    write(&dir, ".gitignore", "*.log\n");
    git(&dir, &["add", "."]);
    git(&dir, &["commit", "-qm", "first"]);
    dir
}
