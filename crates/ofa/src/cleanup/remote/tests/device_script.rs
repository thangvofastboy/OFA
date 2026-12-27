//! The scripts' side of the device pin, run by `/bin/sh` on this machine:
//! the scan names the device by the first id file holding a valid id, and
//! the removal compares its own id with the request's before it deletes.
use super::docker_fake::Sandbox;
use super::remove_fake::{Options, body, cache, dev_line, read, run, run_raw};
use super::*;
use herdr_client::shell_quote;
use parse_mod::Parser;
use std::{fs, path::Path, time::Duration};

/// The id the scan script names from `files`, in order.
fn scanned_id(dir: &Path, files: &[&Path]) -> Option<DeviceId> {
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let home = dir.join("home");
    fs::create_dir_all(&home).unwrap();
    let list: Vec<String> = files
        .iter()
        .map(|file| file.to_string_lossy().into_owned())
        .collect();
    let id_files = format!("id_files={}\n", shell_quote(&list.join(" ")));
    let rows = table_mod::rows();
    let body = script_mod::scan_body(&rows, 1).replace(script_mod::ID_FILES, &id_files);
    let script = sandbox_prefix(&home, &bin) + &body;
    let mut raw = Vec::new();
    run_bounded(&script, b"", &mut raw, Duration::from_secs(10));
    let mut parser = Parser::new(&rows, 1024 * 1024);
    std::io::Write::write_all(&mut parser, &raw).unwrap();
    parser.finish().unwrap().device_id
}

#[test]
fn the_scan_names_the_device_by_its_machine_id_then_its_boot_id() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let dir = temp.path();
    let machine = dir.join("machine-id");
    let boot = dir.join("boot_id");
    let uuid = "01234567-89ab-cdef-0123-456789abcdef";
    fs::write(&boot, format!("{uuid}\n")).unwrap();
    // No machine id: the boot id.
    assert_eq!(
        scanned_id(dir, &[&machine, &boot]).map(|id| id.as_str().to_owned()),
        Some(uuid.to_owned())
    );
    fs::write(&machine, TEST_ID).unwrap();
    assert_eq!(scanned_id(dir, &[&machine, &boot]), Some(test_id()));
    // An id file holding no valid id is passed over; none at all names none.
    fs::write(&machine, "not an id\n").unwrap();
    assert_eq!(
        scanned_id(dir, &[&machine, &boot]).map(|id| id.as_str().to_owned()),
        Some(uuid.to_owned())
    );
    assert_eq!(scanned_id(dir, &[&machine]), None);
}

fn yarn(sandbox: &Sandbox) -> (std::path::PathBuf, String) {
    let yarn = sandbox.home.join(".cache/yarn");
    cache(&yarn);
    let line = format!(
        "O {}\n{}",
        sandbox.home.display(),
        dev_line(0, "yarn", &yarn)
    );
    (yarn, line)
}

#[test]
fn the_device_the_scan_ran_on_removes() {
    let sandbox = Sandbox::new();
    let (yarn, input) = yarn(&sandbox);
    let answer = run(&sandbox, &input, &Options::default());
    assert_eq!(answer.warning, None);
    assert_eq!(answer.words(), ["done"]);
    assert!(!yarn.exists());
}

#[test]
fn another_device_removes_nothing() {
    let sandbox = Sandbox::new();
    let (yarn, input) = yarn(&sandbox);
    let other = "fedcba9876543210fedcba9876543210";
    let answer = run_raw(
        &sandbox,
        &format!("{input}N {other}\nZ\n"),
        &Options::default(),
    );
    assert_eq!(answer.warning.as_deref(), Some("device"));
    assert!(answer.starts.is_empty());
    assert!(yarn.join("sub/blob").exists());
}

#[test]
fn a_request_without_the_id_removes_nothing() {
    let sandbox = Sandbox::new();
    let (yarn, input) = yarn(&sandbox);
    let answer = run_raw(&sandbox, &format!("{input}Z\n"), &Options::default());
    assert_eq!(answer.warning.as_deref(), Some("input"));
    assert!(answer.starts.is_empty());
    assert!(yarn.join("sub/blob").exists());
}

#[test]
fn a_device_that_cannot_say_its_id_removes_nothing() {
    let sandbox = Sandbox::new();
    let (yarn, input) = yarn(&sandbox);
    let options = Options::default();
    // The script reads the sandbox's id file; it is gone by the time it runs.
    let script = sandbox.prefix(options.env) + &body(&sandbox, &options);
    fs::remove_file(sandbox.root.join("machine-id")).unwrap();
    let mut raw = Vec::new();
    let stdin = format!("{input}N {TEST_ID}\nZ\n");
    run_bounded(&script, stdin.as_bytes(), &mut raw, Duration::from_secs(10));
    let answer = read(&raw);
    assert_eq!(answer.warning.as_deref(), Some("device"));
    assert!(answer.starts.is_empty());
    assert!(yarn.join("sub/blob").exists());
}
