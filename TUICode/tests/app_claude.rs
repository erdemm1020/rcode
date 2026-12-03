//! Claude Code in a panel of its own, on the right.
#![cfg(unix)]
#[path = "support/claude.rs"]
mod claude;

use claude::*;
use rcode::action::Action;
use rcode::config::Config;
use rcode::text::Motion;

#[test]
fn it_opens_beside_the_editor_and_a_shell_stays_below() {
    let mut s = start("side", "printf 'claude ready'; exec cat", Config::default());
    s.app.dispatch(Action::ClaudeCode);
    s.until(|s| s.screen().contains("claude ready"));
    assert!(s.app.terminal_focused());
    let (x, y) = s.terminal_corner();
    assert!(x > 40 && y < 4, "on the right: {x},{y}\n{}", s.screen());
    // The usual key brings a shell, under the editors as before.
    s.app.dispatch(Action::FocusEditor);
    s.app.dispatch(Action::ToggleTerminal);
    s.screen();
    let (x, y) = s.terminal_corner();
    assert!(x < 40 && y > 4, "below: {x},{y}\n{}", s.screen());
    assert_eq!(s.app.terminals().len(), 2);
    // Claude is still there.
    s.app.dispatch(Action::ClaudeCode);
    assert_eq!(s.app.terminals().len(), 2);
    assert!(s.screen().contains("claude ready"));
    s.app.dispatch(Action::ClaudeCode);
    assert!(!s.app.terminals().visible);
}

#[test]
fn a_selection_is_pasted_and_not_sent() {
    // Not ready at once: nothing may arrive as typed lines before it is.
    let script = "stty raw -echo; sleep 0.4; printf '\\033[?2004h'; exec cat > \"$0.in\"";
    let mut s = start("send", script, Config::default());
    s.file("code.txt", "alpha\nbeta\ngamma\n");
    s.app.dispatch(Action::PlaceCursor { pos: 0, extend: false });
    s.app.dispatch(Action::Select(Motion::Down));
    s.app.dispatch(Action::Select(Motion::Down));
    s.app.dispatch(Action::SendToClaude);
    s.until(|s| s.received().ends_with("\x1b[201~"));
    assert_eq!(s.received(), "\x1b[200~@code.txt (lignes 1-2) :\r```\ralpha\rbeta\r```\r\x1b[201~");
    assert!(s.app.terminal_focused());
}

#[test]
fn without_a_selection_the_file_is_named() {
    let script = "stty raw -echo; printf '\\033[?2004h'; exec cat > \"$0.in\"";
    let mut s = start("name", script, Config::default());
    s.file("notes.md", "text");
    s.app.dispatch(Action::SendToClaude);
    s.until(|s| s.received().ends_with("\x1b[201~"));
    assert_eq!(s.received(), "\x1b[200~@notes.md \x1b[201~");
}

#[test]
fn nothing_to_send_and_nothing_installed_are_said() {
    let mut s = start("none", "exec cat", Config::default());
    s.app.dispatch(Action::SendToClaude);
    assert!(s.app.status().contains("Rien à envoyer"), "{}", s.app.status());
    assert!(s.app.terminals().is_empty());
    let mut config = Config::default();
    config.terminal.claude = "/no/such/claude".into();
    let mut s = start_with("missing", config);
    s.app.dispatch(Action::ClaudeCode);
    assert!(s.app.status().contains("introuvable"), "{}", s.app.status());
    assert!(s.app.terminals().is_empty());
}
