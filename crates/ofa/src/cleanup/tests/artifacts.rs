//! The marker of each project artifact kind, and `__pycache__` holding
//! only `.pyc` files.
// Symbolic links and file modes are the Unix ones; Windows is not tested.
#![cfg(unix)]

use super::*;
use crate::cleanup::caches::kind_of;
use std::os::unix::fs::symlink;

fn temp() -> tempfile::TempDir {
    crate::test_tempdir::private_tempdir().unwrap()
}

fn dir(root: &Path, path: &str) {
    fs::create_dir_all(root.join(path)).unwrap();
}

#[test]
fn a_venv_needs_its_pyvenv_cfg() {
    let temp = temp();
    let root = temp.path();
    dir(root, ".venv");
    assert_eq!(kind_of(root, ".venv"), None);
    dir(root, ".venv/pyvenv.cfg");
    assert_eq!(kind_of(root, ".venv"), None, "a directory is no marker");
    fs::remove_dir(root.join(".venv/pyvenv.cfg")).unwrap();
    touch(root, ".venv/pyvenv.cfg");
    assert_eq!(kind_of(root, ".venv"), Some(Kind::Venv));
    // Only the name in the table is offered.
    touch(root, "venv/pyvenv.cfg");
    assert_eq!(kind_of(root, "venv"), None);
}

#[test]
fn python_tool_caches_need_their_cachedir_tag() {
    let temp = temp();
    let root = temp.path();
    for (name, kind) in [
        (".pytest_cache", Kind::PytestCache),
        (".mypy_cache", Kind::MypyCache),
        (".ruff_cache", Kind::RuffCache),
    ] {
        dir(root, name);
        assert_eq!(kind_of(root, name), None, "{name} without its tag");
        touch(root, &format!("{name}/CACHEDIR.TAG"));
        assert_eq!(kind_of(root, name), Some(kind), "{name}");
    }
    // The tag beside the directory, not in it, does not count.
    dir(root, "other/.pytest_cache");
    touch(root, "other/CACHEDIR.TAG");
    assert_eq!(kind_of(&root.join("other"), ".pytest_cache"), None);
}

#[test]
fn tox_needs_a_tox_configuration_beside_it() {
    let temp = temp();
    let root = temp.path();
    dir(root, ".tox");
    assert_eq!(kind_of(root, ".tox"), None);
    fs::write(root.join("setup.cfg"), "[metadata]\nname = x\n").unwrap();
    assert_eq!(kind_of(root, ".tox"), None, "setup.cfg without tox");
    fs::write(
        root.join("setup.cfg"),
        "[metadata]\n[tox:tox]\nenvlist = py\n",
    )
    .unwrap();
    assert_eq!(kind_of(root, ".tox"), Some(Kind::Tox));
    fs::remove_file(root.join("setup.cfg")).unwrap();

    fs::write(root.join("pyproject.toml"), "[project]\nname = \"x\"\n").unwrap();
    assert_eq!(kind_of(root, ".tox"), None, "pyproject.toml without tox");
    fs::write(
        root.join("pyproject.toml"),
        "[project]\n[tool.tox]\nrequires = [\"tox>=4\"]\n",
    )
    .unwrap();
    assert_eq!(kind_of(root, ".tox"), Some(Kind::Tox));
    fs::remove_file(root.join("pyproject.toml")).unwrap();

    touch(root, "tox.ini");
    assert_eq!(kind_of(root, ".tox"), Some(Kind::Tox));
}

#[test]
fn tox_reads_only_the_start_of_a_configuration() {
    let temp = temp();
    let root = temp.path();
    dir(root, ".tox");
    let mut text = "#".repeat(64 * 1024);
    text.push_str("\n[tox:tox]\n");
    fs::write(root.join("setup.cfg"), &text).unwrap();
    assert_eq!(kind_of(root, ".tox"), None, "the section is past 64 KiB");

    // A linked configuration is not read.
    let other = temp.path().join("elsewhere");
    dir(&other, "");
    fs::write(other.join("setup.cfg"), "[tox:tox]\n").unwrap();
    fs::remove_file(root.join("setup.cfg")).unwrap();
    symlink(other.join("setup.cfg"), root.join("setup.cfg")).unwrap();
    assert_eq!(kind_of(root, ".tox"), None);
}

#[test]
fn javascript_artifacts_need_package_json() {
    let temp = temp();
    let root = temp.path();
    for name in [".parcel-cache", "dist", ".turbo"] {
        dir(root, name);
        assert_eq!(kind_of(root, name), None, "{name} without package.json");
    }
    touch(root, "package.json");
    assert_eq!(kind_of(root, ".parcel-cache"), Some(Kind::ParcelCache));
    assert_eq!(kind_of(root, "dist"), Some(Kind::Dist));
    assert_eq!(kind_of(root, ".turbo"), Some(Kind::Turbo));
    // Neither a build folder nor a parcel cache by another name.
    dir(root, "out");
    dir(root, ".parcel");
    assert_eq!(kind_of(root, "out"), None);
    assert_eq!(kind_of(root, ".parcel"), None);
}

#[test]
fn turbo_is_also_marked_by_turbo_json() {
    let temp = temp();
    let root = temp.path();
    dir(root, ".turbo");
    touch(root, "turbo.json");
    assert_eq!(kind_of(root, ".turbo"), Some(Kind::Turbo));
}

#[test]
fn next_needs_package_json_and_a_build_inside() {
    let temp = temp();
    let root = temp.path();
    dir(root, ".next");
    touch(root, "package.json");
    assert_eq!(kind_of(root, ".next"), None, "an empty .next");
    touch(root, ".next/cache");
    assert_eq!(kind_of(root, ".next"), None, "cache is a file");
    fs::remove_file(root.join(".next/cache")).unwrap();
    dir(root, ".next/cache");
    assert_eq!(kind_of(root, ".next"), Some(Kind::Next));
    fs::remove_dir(root.join(".next/cache")).unwrap();
    touch(root, ".next/BUILD_ID");
    assert_eq!(kind_of(root, ".next"), Some(Kind::Next));
    fs::remove_file(root.join("package.json")).unwrap();
    assert_eq!(kind_of(root, ".next"), None, "no package.json");
}

#[test]
fn coverage_needs_package_json_and_a_report_inside() {
    let temp = temp();
    let root = temp.path();
    touch(root, "coverage/lcov.info");
    assert_eq!(kind_of(root, "coverage"), None, "no package.json");
    touch(root, "package.json");
    assert_eq!(kind_of(root, "coverage"), Some(Kind::Coverage));
    fs::remove_file(root.join("coverage/lcov.info")).unwrap();
    touch(root, "coverage/coverage-final.json");
    assert_eq!(kind_of(root, "coverage"), Some(Kind::Coverage));
    fs::remove_file(root.join("coverage/coverage-final.json")).unwrap();
    dir(root, "coverage/lcov-report");
    assert_eq!(kind_of(root, "coverage"), Some(Kind::Coverage));
    fs::remove_dir(root.join("coverage/lcov-report")).unwrap();

    // Source files a project keeps under `coverage/` are not a report.
    touch(root, "coverage/index.ts");
    touch(root, "coverage/README.md");
    assert_eq!(kind_of(root, "coverage"), None);
    // A linked report directory does not count.
    dir(root, "report");
    symlink(root.join("report"), root.join("coverage/lcov-report")).unwrap();
    assert_eq!(kind_of(root, "coverage"), None);
}

#[test]
fn a_linked_marker_does_not_count() {
    let temp = temp();
    let root = temp.path();
    touch(root, "real/pyvenv.cfg");
    touch(root, "real/CACHEDIR.TAG");
    touch(root, "real/package.json");
    dir(root, ".venv");
    dir(root, ".ruff_cache");
    symlink(root.join("real/pyvenv.cfg"), root.join(".venv/pyvenv.cfg")).unwrap();
    symlink(
        root.join("real/CACHEDIR.TAG"),
        root.join(".ruff_cache/CACHEDIR.TAG"),
    )
    .unwrap();
    assert_eq!(kind_of(root, ".venv"), None);
    assert_eq!(kind_of(root, ".ruff_cache"), None);

    dir(root, "dist");
    symlink(root.join("real/package.json"), root.join("package.json")).unwrap();
    assert_eq!(kind_of(root, "dist"), None);
}

#[test]
fn a_linked_artifact_directory_is_never_a_kind() {
    let temp = temp();
    let root = temp.path();
    touch(root, "real/pyvenv.cfg");
    touch(root, "real/m.pyc");
    symlink(root.join("real"), root.join(".venv")).unwrap();
    symlink(root.join("real"), root.join("__pycache__")).unwrap();
    assert_eq!(kind_of(root, ".venv"), None);
    assert_eq!(kind_of(root, "__pycache__"), None);
}

#[test]
fn a_pycache_holds_only_pyc_files() {
    let temp = temp();
    let root = temp.path();
    dir(root, "__pycache__");
    assert_eq!(
        kind_of(root, "__pycache__"),
        Some(Kind::Python),
        "empty is harmless"
    );
    touch(root, "__pycache__/m.cpython-314.pyc");
    touch(root, "__pycache__/m.cpython-314.opt-1.pyc");
    assert_eq!(kind_of(root, "__pycache__"), Some(Kind::Python));

    for intruder in ["notes.py", "data.json", "pyc", ".pyc", "m.pyc.tmp"] {
        touch(root, &format!("__pycache__/{intruder}"));
        assert_eq!(kind_of(root, "__pycache__"), None, "{intruder}");
        fs::remove_file(root.join("__pycache__").join(intruder)).unwrap();
    }
    assert_eq!(kind_of(root, "__pycache__"), Some(Kind::Python));

    dir(root, "__pycache__/sub.pyc");
    assert_eq!(kind_of(root, "__pycache__"), None, "a directory inside");
    fs::remove_dir(root.join("__pycache__/sub.pyc")).unwrap();

    touch(root, "elsewhere.pyc");
    symlink(
        root.join("elsewhere.pyc"),
        root.join("__pycache__/link.pyc"),
    )
    .unwrap();
    assert_eq!(kind_of(root, "__pycache__"), None, "a linked .pyc");
}

#[test]
fn a_pycache_with_too_many_entries_is_not_offered() {
    let temp = temp();
    let root = temp.path();
    dir(root, "__pycache__");
    for index in 0..4_096 {
        fs::write(root.join(format!("__pycache__/m{index}.pyc")), b"").unwrap();
    }
    assert_eq!(kind_of(root, "__pycache__"), Some(Kind::Python));
    fs::write(root.join("__pycache__/one_more.pyc"), b"").unwrap();
    assert_eq!(kind_of(root, "__pycache__"), None);
}

#[test]
fn a_pycache_the_user_cannot_read_is_not_offered() {
    use std::os::unix::fs::PermissionsExt;
    let temp = temp();
    let root = temp.path();
    touch(root, "__pycache__/m.pyc");
    let pycache = root.join("__pycache__");
    fs::set_permissions(&pycache, fs::Permissions::from_mode(0o000)).unwrap();
    // Root reads it anyway; only check when the mode keeps us out.
    let readable = fs::read_dir(&pycache).is_ok();
    let kind = kind_of(root, "__pycache__");
    fs::set_permissions(&pycache, fs::Permissions::from_mode(0o755)).unwrap();
    if !readable {
        assert_eq!(kind, None);
    }
}

#[test]
fn only_what_holds_nothing_made_by_hand_starts_ticked_and_common_names_need_git() {
    let unticked = [Kind::Coverage, Kind::Dist, Kind::Tox, Kind::Venv];
    let in_repo_only = [Kind::Dist, Kind::GradleBuild];
    for kind in wire_groups::KINDS {
        assert_eq!(kind.ticked(), !unticked.contains(kind), "{kind:?}");
        assert_eq!(
            kind.outside_repo(),
            !in_repo_only.contains(kind),
            "{kind:?}"
        );
    }
}
