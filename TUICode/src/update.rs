//! `rcode --update`: the program is replaced by whatever installed it.
use std::io;
use std::path::Path;
use std::process::Command;

const FORMULA: &str = "erdemm1020/tap/rcode";
const REPOSITORY: &str = "https://github.com/erdemm1020/rcode";

#[derive(Debug, PartialEq)]
pub enum Origin {
    Homebrew,
    Cargo,
    Other,
}

/// Tells how the program was installed from where it really is.
pub fn origin(exe: &Path) -> Origin {
    let parts: Vec<_> = exe.iter().collect();
    if parts.windows(2).any(|p| p[0] == "Cellar" && p[1] == "rcode") {
        Origin::Homebrew
    } else if exe.parent().is_some_and(|p| p.ends_with(".cargo/bin")) {
        Origin::Cargo
    } else {
        Origin::Other
    }
}

/// `run` starts a program and says whether it succeeded. The error is the
/// message to show, including what to do when rcode cannot update itself.
pub fn update(
    exe: &Path,
    mut run: impl FnMut(&str, &[&str]) -> io::Result<bool>,
) -> Result<(), String> {
    match origin(exe) {
        Origin::Homebrew => {}
        Origin::Cargo => {
            return Err(format!(
                "installé avec cargo ; pour mettre à jour :\n  \
                 cargo install --locked --git {REPOSITORY} rcode"
            ));
        }
        Origin::Other => {
            return Err(format!(
                "installé à la main ; dernière version :\n  {REPOSITORY}/releases/latest"
            ));
        }
    }
    // Without `update`, Homebrew may not know about the new version yet.
    for args in [&["update"][..], &["upgrade", FORMULA]] {
        let step = format!("brew {}", args.join(" "));
        match run("brew", args) {
            Ok(true) => {}
            Ok(false) => return Err(format!("échec de « {step} »")),
            Err(e) => return Err(format!("impossible de lancer « {step} » : {e}")),
        }
    }
    Ok(())
}

/// Updates the running program, showing Homebrew's own output.
pub fn run() -> Result<(), String> {
    // Homebrew starts the program through a link into its Cellar.
    let exe = std::env::current_exe()
        .and_then(|p| p.canonicalize())
        .map_err(|e| format!("programme introuvable : {e}"))?;
    update(&exe, |program, args| Ok(Command::new(program).args(args).status()?.success()))
}
