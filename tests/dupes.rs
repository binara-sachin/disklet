// Some helpers are only used by tests that need Unix permissions or links.
#![cfg_attr(not(unix), allow(unused_imports, dead_code))]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

use disklet::classify::{Classifier, ClassifyConfig};
use disklet::dupes::{candidates, find, spawn, DupeEvent, Group};
use disklet::model::Tree;
use disklet::scan::{ScanEvent, ScanOptions, Scanner};
use tempfile::tempdir;

const MIN: u64 = 1000;

fn scan(root: &Path) -> Tree {
    let (scanner, events) = Scanner::new(ScanOptions::default());
    let key = scanner.start(root.to_path_buf());
    let classifier = Classifier::new(ClassifyConfig::default());
    let mut tree = Tree::new(root.to_path_buf(), key, classifier);
    loop {
        match events
            .recv_timeout(Duration::from_secs(30))
            .expect("scan stalled")
        {
            ScanEvent::Batch(batch) => tree.apply(batch),
            ScanEvent::Finished { .. } => return tree,
        }
    }
}

fn write(root: &Path, relative: &str, content: &[u8]) -> PathBuf {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, content).unwrap();
    path
}

fn run(tree: &Tree) -> Vec<Group> {
    find(candidates(tree, MIN), &AtomicBool::new(false), &|_, _| {})
}

fn paths(tree: &Tree, group: &Group) -> Vec<PathBuf> {
    group.ids.iter().map(|&id| tree.path(id)).collect()
}

#[test]
fn groups_only_identical_content() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let c = write(root, "c", &[1; 5000]);
    let a = write(root, "a", &[1; 5000]);
    let b = write(root, "sub/b", &[1; 5000]);
    write(root, "d", &[2; 5000]);
    write(root, "e", &[3; 5000]);
    let tree = scan(root);
    let groups = run(&tree);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].file_len, 5000);
    assert_eq!(paths(&tree, &groups[0]), [a, c, b]);
}

#[test]
fn same_prefix_with_different_tails_is_not_grouped() {
    let dir = tempdir().unwrap();
    let mut content = vec![4u8; 40_000];
    write(dir.path(), "a", &content);
    content[39_999] = 5;
    write(dir.path(), "b", &content);
    assert!(run(&scan(dir.path())).is_empty());
}

#[test]
fn files_inside_items_are_not_candidates() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    write(root, "project/package.json", b"{}");
    write(root, "project/node_modules/pkg/big", &[1; 5000]);
    write(root, "project/big", &[1; 5000]);
    let tree = scan(root);
    let found = candidates(&tree, MIN);
    assert!(found
        .iter()
        .any(|c| c.path == root.join("project").join("big")));
    let modules = root.join("project").join("node_modules");
    assert!(found.iter().all(|c| !c.path.starts_with(&modules)));
    assert!(run(&tree).is_empty());
}

#[cfg(unix)]
#[test]
fn symlinks_are_not_candidates() {
    let dir = tempdir().unwrap();
    let target = write(dir.path(), "a", &[1; 5000]);
    std::os::unix::fs::symlink(&target, dir.path().join("link")).unwrap();
    let tree = scan(dir.path());
    // A zero minimum, so that only the kind can exclude the link.
    let found = candidates(&tree, 0);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].path, target);
    assert!(run(&tree).is_empty());
}

#[cfg(unix)]
#[test]
fn hard_links_do_not_form_a_group() {
    let dir = tempdir().unwrap();
    let target = write(dir.path(), "a", &[1; 5000]);
    fs::hard_link(&target, dir.path().join("b")).unwrap();
    let tree = scan(dir.path());
    assert_eq!(candidates(&tree, MIN).len(), 1);
    assert!(run(&tree).is_empty());
}

#[test]
fn groups_are_ordered_by_reclaimable_bytes() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    // Reclaimable: 20_000, 30_000 (four small files) and 2 ties of 8_000.
    for name in ["mid1", "mid2"] {
        write(root, name, &[1; 20_000]);
    }
    for name in ["many1", "many2", "many3", "many4"] {
        write(root, name, &[2; 10_000]);
    }
    for name in ["y1", "y2"] {
        write(root, name, &[3; 8_000]);
    }
    for name in ["x1", "x2"] {
        write(root, name, &[4; 8_000]);
    }
    let tree = scan(root);
    let firsts: Vec<_> = run(&tree)
        .iter()
        .map(|g| paths(&tree, g)[0].clone())
        .collect();
    assert_eq!(firsts, ["many1", "mid1", "x1", "y1"].map(|n| root.join(n)));
}

#[test]
fn cancelled_search_returns() {
    let dir = tempdir().unwrap();
    write(dir.path(), "a", &[1; 5000]);
    write(dir.path(), "b", &[1; 5000]);
    let tree = scan(dir.path());
    let groups = find(candidates(&tree, MIN), &AtomicBool::new(true), &|_, _| {});
    assert!(groups.is_empty());
}

#[test]
fn spawn_ends_with_done() {
    let dir = tempdir().unwrap();
    write(dir.path(), "a", &[1; 50_000]);
    write(dir.path(), "b", &[1; 50_000]);
    let tree = scan(dir.path());
    let events = spawn(candidates(&tree, MIN), Arc::new(AtomicBool::new(false)));
    let mut done = None;
    let mut last_progress = None;
    while let Ok(event) = events.recv_timeout(Duration::from_secs(30)) {
        assert!(done.is_none(), "event after Done");
        match event {
            DupeEvent::Progress { hashed, total } => last_progress = Some((hashed, total)),
            DupeEvent::Done(groups) => done = Some(groups),
        }
    }
    assert_eq!(done, Some(run(&tree)));
    assert_eq!(last_progress, Some((100_000, 100_000)));
}

#[cfg(unix)]
#[test]
fn a_candidate_replaced_by_a_symlink_is_not_grouped() {
    let dir = tempdir().unwrap();
    let a = write(dir.path(), "a", &[1; 5000]);
    let b = write(dir.path(), "b", &[1; 5000]);
    let tree = scan(dir.path());
    let found = candidates(&tree, MIN);
    assert_eq!(found.len(), 2);
    fs::remove_file(&b).unwrap();
    std::os::unix::fs::symlink(&a, &b).unwrap();
    assert!(find(found, &AtomicBool::new(false), &|_, _| {}).is_empty());
}
