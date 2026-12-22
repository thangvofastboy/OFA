//! A toolchain is not removed while a Rust tool runs: it may run from it.
use super::*;

/// A process `pid` named `comm` under the machine root `machine`.
fn process(machine: &Path, pid: u32, comm: &str) {
    let dir = machine.join("proc").join(pid.to_string());
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("stat"), format!("{pid} ({comm}) S 1 1 1")).unwrap();
    fs::write(dir.join("comm"), format!("{comm}\n")).unwrap();
    fs::write(dir.join("cmdline"), format!("{comm}\0")).unwrap();
}

#[test]
fn a_running_rust_tool_refuses_an_unused_toolchain() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let rustup = temp.path().join("rustup");
    let machine = temp.path().join("machine");
    let toolchain = rustup.join("toolchains/1.99.0-x86_64-unknown-linux-gnu");
    fs::create_dir_all(&toolchain).unwrap();
    fs::write(
        rustup.join("settings.toml"),
        "default_toolchain = \"stable\"\n",
    )
    .unwrap();
    let old = entry(&rustup, toolchain, Scope::Toolchain);
    process(&machine, 10, "bash");
    assert!(check_in(&old, &machine).is_ok());
    process(&machine, 11, "cargo");
    assert!(matches!(
        check_in(&old, &machine),
        Err(Reason::Changed(Changed::ToolchainRunning))
    ));
}

#[test]
fn a_running_rust_tool_does_not_stop_other_scopes() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let machine = temp.path().join("machine");
    process(&machine, 11, "rustc");
    let cache = entry(temp.path(), temp.path().join("cache"), Scope::Whole);
    assert!(check_in(&cache, &machine).is_ok());
}
