//! What a Mac application has to do for itself. A program started from the Dock
//! gets none of the user's shell settings and starts at the root of the disk, and
//! "Quit" in the Dock would close it without asking.
use crate::system::Request;
use crate::view::Editor;
use futures::channel::mpsc::UnboundedSender;
use gpui::{Entity, Menu, MenuItem};
use rcode::action::Action;
use rcode::cli::{Cli, FileArg};
use std::ffi::{c_char, c_void};
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// Printed before the environment, to skip what the shell writes on its own.
const MARK: &[u8] = b"\0rcode-env\0";

/// Before the editor starts, and before any thread exists.
pub fn prepare(cli: &mut Cli) {
    let program = std::env::current_exe().unwrap_or_default();
    let bundled = program.to_string_lossy().contains(".app/Contents/MacOS/");
    if !bundled || std::io::stdin().is_terminal() {
        return;
    }
    take_environment();
    let last =
        rcode::config::default_path().and_then(|file| rcode::app::last_folder(file.parent()?));
    let cwd = std::env::current_dir().unwrap_or_default();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if let Some(folder) = start_folder(&mut cli.files, &cwd, last, home) {
        // Failing leaves the root of the disk, where nothing is written.
        let _ = std::env::set_current_dir(folder);
    }
}

/// The folder to move to, adding it to the files to open if it is a project.
fn start_folder(
    files: &mut Vec<FileArg>,
    cwd: &Path,
    last: Option<PathBuf>,
    home: Option<PathBuf>,
) -> Option<PathBuf> {
    if cwd != Path::new("/") || !files.is_empty() {
        return None;
    }
    if let Some(folder) = &last {
        files.push(FileArg { path: folder.clone(), line: None, column: None });
    }
    last.or(home)
}

/// Takes the environment of the login shell, where the tools are found: language
/// servers, `git`, `claude`.
fn take_environment() {
    let shell = std::env::var_os("SHELL").map_or_else(|| "/bin/zsh".into(), PathBuf::from);
    for (name, value) in shell_environment(&shell, Duration::from_secs(3)).unwrap_or_default() {
        if name == "PATH" || std::env::var_os(&name).is_none() {
            // SAFETY: called from `main` before any thread is started.
            unsafe { std::env::set_var(name, value) };
        }
    }
    if ["LANG", "LC_ALL", "LC_CTYPE"].iter().all(|n| std::env::var_os(n).is_none()) {
        // Without it the integrated terminal garbles accents.
        // SAFETY: as above.
        unsafe { std::env::set_var("LC_CTYPE", "UTF-8") };
    }
}

/// Runs the shell as a terminal would and reads what it exports. The answer goes
/// through a private file: a pipe nobody reads yet could block the shell.
fn shell_environment(shell: &Path, limit: Duration) -> Option<Vec<(String, String)>> {
    use std::os::unix::fs::OpenOptionsExt;
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let next = NEXT.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("rcode-env-{}-{next}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    // Secrets may be exported: nobody else may read the file.
    let file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path);
    let child = Command::new(shell)
        .args(["-ilc", "printf '\\0rcode-env\\0'; /usr/bin/env -0"])
        .stdin(Stdio::null())
        .stdout(file.ok()?)
        .stderr(Stdio::null())
        .spawn();
    let answered = child.ok().is_some_and(|mut child| {
        let start = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break true,
                Ok(None) if start.elapsed() < limit => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break false;
                }
            }
        }
    });
    let output = std::fs::read(&path);
    let _ = std::fs::remove_file(&path);
    let found = variables(&output.ok()?);
    (answered && !found.is_empty()).then_some(found)
}

/// The variables following the mark in the output of `env -0`.
fn variables(output: &[u8]) -> Vec<(String, String)> {
    let Some(start) = output.windows(MARK.len()).position(|w| w == MARK) else { return Vec::new() };
    output[start + MARK.len()..]
        .split(|&b| b == 0)
        .filter_map(|entry| std::str::from_utf8(entry).ok()?.split_once('='))
        .filter(|(name, _)| !name.is_empty())
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect()
}

/// Whether quitting would lose nothing.
static SAFE: AtomicBool = AtomicBool::new(true);
static ASK: OnceLock<UnboundedSender<Request>> = OnceLock::new();

pub fn set_safe(safe: bool) {
    SAFE.store(safe, Ordering::Relaxed);
}

#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> *mut c_void;
    fn sel_registerName(name: *const c_char) -> *mut c_void;
    fn class_addMethod(
        class: *mut c_void,
        selector: *mut c_void,
        method: extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> usize,
        types: *const c_char,
    ) -> i8;
}

/// `applicationShouldTerminate:`, asked by the Dock, the application switcher and
/// the end of the session. 1 is `NSTerminateNow`, 0 `NSTerminateCancel`.
extern "C" fn should_terminate(_: *mut c_void, _: *mut c_void, _: *mut c_void) -> usize {
    if SAFE.load(Ordering::Relaxed) {
        return 1;
    }
    if let Some(ask) = ASK.get() {
        // The window asks, as for its own quit command.
        let _ = ask.unbounded_send(Request::Quit);
    }
    0
}

/// GPUI lets the application be terminated without a word: adds the question to
/// its delegate. Before the application runs.
pub fn guard_quit(ask: UnboundedSender<Request>) {
    let _ = ASK.set(ask);
    // SAFETY: the names are C strings, the method has the signature its type
    // string says (NSUInteger, self, selector, sender).
    unsafe {
        let class = objc_getClass(c"GPUIApplicationDelegate".as_ptr());
        if !class.is_null() {
            let selector = sel_registerName(c"applicationShouldTerminate:".as_ptr());
            class_addMethod(class, selector, should_terminate, c"Q@:@".as_ptr());
        }
    }
}

gpui::actions!(rcode, [Settings, Quit, New, Open, Save, Close, Commands]);

/// A short menu bar: shortcuts stay with the editor, whose meaning of a key
/// depends on where the focus is.
pub fn menus(editor: &Entity<Editor>, cx: &mut gpui::App) {
    macro_rules! entry {
        ($item:ident, $action:expr) => {
            let target = editor.clone();
            cx.on_action(move |_: &$item, cx| {
                target.update(cx, |editor, cx| {
                    editor.app.dispatch($action);
                    editor.after(cx);
                });
            });
        };
    }
    entry!(Settings, Action::Settings);
    entry!(Quit, Action::Quit);
    entry!(New, Action::New);
    entry!(Open, Action::Open);
    entry!(Save, Action::Save);
    entry!(Close, Action::Close);
    entry!(Commands, Action::Palette);
    let menu = |name: &'static str, items| Menu { name: name.into(), items, disabled: false };
    cx.set_menus([
        menu(
            "rcode",
            vec![
                MenuItem::action("Réglages…", Settings),
                MenuItem::separator(),
                MenuItem::action("Quitter rcode", Quit),
            ],
        ),
        menu(
            "Fichier",
            vec![
                MenuItem::action("Nouveau", New),
                MenuItem::action("Ouvrir…", Open),
                MenuItem::action("Enregistrer", Save),
                MenuItem::action("Fermer l'onglet", Close),
                MenuItem::separator(),
                MenuItem::action("Toutes les commandes…", Commands),
            ],
        ),
    ]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_shell_writes_on_its_own_is_skipped() {
        let output = b"bonjour\n\0rcode-env\0PATH=/a:/b\0EMPTY=\0TWO=x\ny=z\0";
        let found = variables(output);
        let pair = |k: &str, v: &str| (k.to_string(), v.to_string());
        assert_eq!(found, [pair("PATH", "/a:/b"), pair("EMPTY", ""), pair("TWO", "x\ny=z")]);
        assert!(variables(b"PATH=/a\0").is_empty(), "without the mark, nothing is trusted");
    }

    #[test]
    fn the_environment_of_a_shell_is_read() {
        let found = shell_environment(Path::new("/bin/sh"), Duration::from_secs(10)).unwrap();
        assert!(found.iter().any(|(k, v)| k == "PATH" && v.contains("/bin")), "{found:?}");
    }

    #[test]
    fn a_shell_that_does_not_answer_is_abandoned() {
        use std::os::unix::fs::PermissionsExt;
        let shell = std::env::temp_dir().join(format!("rcode-slow-{}", std::process::id()));
        std::fs::write(&shell, "#!/bin/sh\nsleep 30\n").unwrap();
        std::fs::set_permissions(&shell, std::fs::Permissions::from_mode(0o700)).unwrap();
        let start = Instant::now();
        assert!(shell_environment(&shell, Duration::from_millis(300)).is_none());
        assert!(start.elapsed() < Duration::from_secs(5));
        let _ = std::fs::remove_file(shell);
    }

    #[test]
    fn started_from_the_dock_the_last_folder_comes_back() {
        let (last, home) = (PathBuf::from("/p"), PathBuf::from("/home/me"));
        let mut files = Vec::new();
        let at = start_folder(&mut files, Path::new("/"), Some(last.clone()), Some(home.clone()));
        assert_eq!((at, files[0].path.clone()), (Some(last.clone()), last.clone()));
        // Without one, nothing is opened, but "." is not the root of the disk.
        files.clear();
        let at = start_folder(&mut files, Path::new("/"), None, Some(home.clone()));
        assert_eq!((at, files.len()), (Some(home.clone()), 0));
        // Started from a folder, it stays there.
        let at = start_folder(&mut files, Path::new("/tmp"), Some(last), Some(home));
        assert_eq!((at, files.len()), (None, 0));
    }
}
