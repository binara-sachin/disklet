// Some helpers are only used by tests that need Unix permissions or links.
#![cfg_attr(not(unix), allow(unused_imports, dead_code))]

//! End-to-end: drives the real binary against a fixture tree in a temp folder.
//!
//! The hidden `--render-once` and `--keys` flags run the same app as the
//! interactive UI, without a terminal. Nothing outside the temp folder is
//! touched.

use std::fs;
use std::path::Path;
use std::process::Command;

fn write(path: &Path, bytes: usize) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, vec![7u8; bytes]).unwrap();
}

/// A small fake home folder with one Node project and one Rust project.
fn fixture(root: &Path) {
    write(&root.join("Developer/webshop/package.json"), 100);
    write(&root.join("Developer/webshop/src/index.js"), 2_000);
    for i in 0..20 {
        write(
            &root.join(format!("Developer/webshop/node_modules/pkg-{i}/index.js")),
            30_000,
        );
    }
    write(&root.join("Developer/crate/Cargo.toml"), 100);
    write(&root.join("Developer/crate/target/debug/app"), 200_000);
    write(&root.join("Documents/notes.txt"), 5_000);
}

const ALLOW: &str = "DISKLET_ALLOW_SCRIPTED_REMOVAL";

fn command(root: &Path, keys: &str) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_disklet"));
    command
        .arg(root)
        .arg("--home")
        .arg(root)
        .args(["--render-once", "100x30", "--keys", keys])
        .env_remove(ALLOW);
    command
}

fn disklet(root: &Path, keys: &str) -> String {
    run(command(root, keys))
}

/// Like [`disklet`], but allowed to remove files.
fn disklet_removing(root: &Path, keys: &str) -> String {
    let mut command = command(root, keys);
    command.env(ALLOW, "1");
    run(command)
}

fn run(mut command: Command) -> String {
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "disklet failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn summary_reports_the_build_artifacts() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    fixture(&root);
    let output = Command::new(env!("CARGO_BIN_EXE_disklet"))
        .arg(&root)
        .arg("--home")
        .arg(&root)
        .arg("--summary")
        .output()
        .unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("Build artifacts"), "{text}");
    assert!(text.contains("2 items"), "{text}");
}

#[test]
fn scan_mark_and_dry_run_removes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    fixture(&root);

    let screen = disklet(&root, "n 4 space space x enter");

    assert!(screen.contains("DRY RUN"), "{screen}");
    assert!(screen.contains("Nothing was removed."), "{screen}");
    assert!(root.join("Developer/webshop/node_modules").exists());
    assert!(root.join("Developer/crate/target").exists());
}

#[test]
fn scan_mark_and_delete_permanently_removes_only_the_marked_folder() {
    // Only debug builds can remove files in a scripted run.
    if !cfg!(debug_assertions) {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    fixture(&root);

    // View 4 lists build artifacts largest first, so the cursor starts on node_modules.
    let screen = disklet_removing(&root, "4 space x D d e l e t e enter");

    assert!(screen.contains("Deleted 1 item permanently"), "{screen}");
    assert!(!root.join("Developer/webshop/node_modules").exists());
    assert!(root.join("Developer/webshop/src/index.js").exists());
    assert!(root.join("Developer/webshop/package.json").exists());
    assert!(root.join("Developer/crate/target/debug/app").exists());
    assert!(root.join("Documents/notes.txt").exists());
}

#[test]
fn a_scripted_run_removes_nothing_unless_allowed() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    fixture(&root);

    // `n` would turn dry run off again, if that were possible.
    for keys in [
        "4 space x D d e l e t e enter",
        "n 4 space x D d e l e t e enter",
    ] {
        let screen = disklet(&root, keys);
        assert!(screen.contains("DRY RUN"), "{screen}");
        assert!(screen.contains("Nothing was removed."), "{screen}");
        assert!(root.join("Developer/webshop/node_modules").exists());
    }
}

#[test]
fn an_incomplete_confirmation_word_removes_nothing() {
    // Only debug builds can remove files in a scripted run.
    if !cfg!(debug_assertions) {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    fixture(&root);

    disklet_removing(&root, "4 space x D d e l e t enter");

    assert!(root.join("Developer/webshop/node_modules").exists());
}

#[test]
fn a_protected_folder_cannot_be_marked_or_removed() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    fixture(&root);

    // In the Folders view the rows are Developer, then Documents (protected under the fake home).
    let screen = disklet(&root, "down space x");

    assert!(screen.contains("Nothing marked"), "{screen}");
    assert!(root.join("Documents/notes.txt").exists());
}
