//! Claude Code is paid by the subscription: the API key meant for suggestions is
//! kept from it. Alone in its file, because it changes the environment.
#![cfg(unix)]
#[path = "support/claude.rs"]
mod claude;

use claude::*;
use rcode::action::Action;
use rcode::config::Config;

#[test]
fn the_api_key_is_not_handed_over() {
    // SAFETY: no other test, hence no other thread reading the environment.
    unsafe {
        std::env::set_var("ANTHROPIC_API_KEY", "not-a-real-key");
        std::env::set_var("ANTHROPIC_AUTH_TOKEN", "not-a-real-token");
    }
    let script = "echo \"seen:$ANTHROPIC_API_KEY$ANTHROPIC_AUTH_TOKEN:\"; exec cat";
    let mut s = start("env", script, Config::default());
    s.app.dispatch(Action::ClaudeCode);
    s.until(|s| s.screen().contains("seen:"));
    assert!(s.screen().contains("seen::"), "{}", s.screen());
}
