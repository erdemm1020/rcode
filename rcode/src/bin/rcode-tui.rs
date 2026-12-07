//! The same program as `rcode`, under the name that tells it from `rcode-gui`.
fn main() -> std::process::ExitCode {
    rcode::launch::terminal("rcode-tui")
}
