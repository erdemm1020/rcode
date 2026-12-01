//! `rcode --update`.
use rcode::update::{Origin, origin, update};
use std::io;
use std::path::Path;

const BREWED: &str = "/opt/homebrew/Cellar/rcode/0.1.0/bin/rcode";

#[test]
fn the_installation_is_recognised_from_the_program_path() {
    let of = |p: &str| origin(Path::new(p));
    assert_eq!(of(BREWED), Origin::Homebrew);
    assert_eq!(of("/home/linuxbrew/.linuxbrew/Cellar/rcode/1.2.0/bin/rcode"), Origin::Homebrew);
    assert_eq!(of("/home/ana/.cargo/bin/rcode"), Origin::Cargo);
    assert_eq!(of("/usr/local/bin/rcode"), Origin::Other);
    // A folder that merely has this name is not Homebrew's.
    assert_eq!(of("/home/ana/Cellar/tools/rcode"), Origin::Other);
}

#[test]
fn homebrew_refreshes_its_lists_then_upgrades() {
    let mut run = Vec::new();
    let done = update(Path::new(BREWED), |program, args| {
        run.push(format!("{program} {}", args.join(" ")));
        Ok(true)
    });
    assert!(done.is_ok(), "{done:?}");
    assert_eq!(run, ["brew update", "brew upgrade erdemm1020/tap/rcode"]);
}

#[test]
fn a_failed_step_stops_there() {
    let mut steps = 0;
    let failed = update(Path::new(BREWED), |_, _| {
        steps += 1;
        Ok(false)
    });
    assert!(failed.unwrap_err().contains("brew update"));
    assert_eq!(steps, 1);

    let missing = update(Path::new(BREWED), |_, _| Err(io::ErrorKind::NotFound.into()));
    assert!(missing.unwrap_err().contains("brew"));
}

#[test]
fn other_installations_are_told_what_to_do_and_nothing_runs() {
    let never = |_: &str, _: &[&str]| -> io::Result<bool> { panic!("nothing to run") };
    let cargo = update(Path::new("/home/ana/.cargo/bin/rcode"), never).unwrap_err();
    assert!(cargo.contains("cargo install"), "{cargo}");
    let other = update(Path::new("/usr/local/bin/rcode"), never).unwrap_err();
    assert!(other.contains("github.com/erdemm1020/rcode/releases"), "{other}");
}
