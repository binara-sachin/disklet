// Some helpers are only used by tests that need Unix permissions or links.
#![cfg_attr(not(unix), allow(unused_imports, dead_code))]

use std::fs::{self, File, FileTimes};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use disklet::classify::{Category, Classifier, ClassifyConfig};
use disklet::model::{NodeId, ScanState, Tree};
use disklet::scan::{EntryKind, ScanEvent, ScanOptions, Scanner};
use tempfile::tempdir;

fn drive(tree: &mut Tree, events: &crossbeam_channel::Receiver<ScanEvent>) {
    let next = || {
        events
            .recv_timeout(Duration::from_secs(30))
            .expect("scan stalled")
    };
    while let ScanEvent::Batch(batch) = next() {
        tree.apply(batch);
    }
}

fn scan_with(
    root: &Path,
    config: ClassifyConfig,
) -> (Tree, Scanner, crossbeam_channel::Receiver<ScanEvent>) {
    let (scanner, events) = Scanner::new(ScanOptions::default());
    let key = scanner.start(root.to_path_buf());
    let mut tree = Tree::new(root.to_path_buf(), key, Classifier::new(config));
    drive(&mut tree, &events);
    (tree, scanner, events)
}

fn scan(root: &Path) -> Tree {
    scan_with(root, ClassifyConfig::default()).0
}

fn find(tree: &Tree, relative: &str) -> NodeId {
    relative.split('/').fold(tree.root(), |at, name| {
        *tree
            .node(at)
            .children
            .iter()
            .find(|&&c| *tree.node(c).name == *std::ffi::OsStr::new(name))
            .unwrap_or_else(|| panic!("{relative} not found"))
    })
}

fn write(root: &Path, relative: &str, len: usize) -> PathBuf {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, vec![7u8; len]).unwrap();
    path
}

/// Single-threaded reference: (bytes, non-directory entries).
#[cfg(unix)]
fn reference(path: &Path) -> (u64, u64) {
    use std::os::unix::fs::MetadataExt;
    let meta = fs::symlink_metadata(path).unwrap();
    let mut total = (meta.blocks() * 512, u64::from(!meta.is_dir()));
    if meta.is_dir() {
        for entry in fs::read_dir(path).unwrap() {
            let (size, files) = reference(&entry.unwrap().path());
            total.0 += size;
            total.1 += files;
        }
    }
    total
}

#[cfg(unix)]
#[test]
fn totals_match_an_independent_walk() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    for i in 0..40 {
        write(root, &format!("d{}/e{}/f{i}", i % 5, i % 3), i * 700);
    }
    fs::create_dir(root.join("empty")).unwrap();
    let tree = scan(root);
    let top = tree.node(tree.root());
    assert_eq!((top.size, top.files), reference(root));
}

#[cfg(unix)]
#[test]
fn symlinks_are_never_followed() {
    use std::os::unix::fs::symlink;
    let outside = tempdir().unwrap();
    write(outside.path(), "big", 1_000_000);
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("a")).unwrap();
    symlink(outside.path(), root.join("a/out")).unwrap();
    symlink(root.join("a"), root.join("a/loop")).unwrap();
    let tree = scan(root);
    for name in ["a/out", "a/loop"] {
        let node = tree.node(find(&tree, name));
        assert_eq!(node.kind, EntryKind::Symlink);
        assert!(node.children.is_empty());
    }
    let top = tree.node(tree.root());
    assert_eq!((top.size, top.files), reference(root));
    assert!(top.size < 1_000_000);
}

#[cfg(unix)]
#[test]
fn hard_links_count_once_even_after_a_rescan() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let original = write(root, "a/file", 100_000);
    fs::hard_link(&original, root.join("a/again")).unwrap();
    let (mut tree, scanner, events) = scan_with(root, ClassifyConfig::default());
    let (bytes, files) = reference(root);
    let once = bytes - reference(&original).0;
    assert_eq!(tree.node(tree.root()).size, once);
    assert_eq!(tree.node(tree.root()).files, files);
    let a = find(&tree, "a");
    let key = scanner.start(tree.path(a));
    tree.reset_subtree(a, key);
    drive(&mut tree, &events);
    assert_eq!(tree.node(tree.root()).size, once);
}

#[cfg(unix)]
#[test]
fn unreadable_directory_is_flagged() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempdir().unwrap();
    let locked = dir.path().join("locked");
    write(dir.path(), "locked/f", 10);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let still_readable = fs::read_dir(&locked).is_ok();
    let tree = scan(dir.path());
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(tree.is_scan_complete());
    if !still_readable {
        assert!(tree.node(find(&tree, "locked")).error);
    }
}

#[test]
fn completion_marks_every_node_done() {
    let dir = tempdir().unwrap();
    write(dir.path(), "a/b/c/f", 10);
    write(dir.path(), "g", 10);
    let (scanner, events) = Scanner::new(ScanOptions::default());
    let key = scanner.start(dir.path().to_path_buf());
    let mut tree = Tree::new(
        dir.path().to_path_buf(),
        key,
        Classifier::new(ClassifyConfig::default()),
    );
    assert_eq!(tree.node(tree.root()).state, ScanState::Queued);
    drive(&mut tree, &events);
    assert!(scanner.is_idle());
    assert!(tree.is_scan_complete());
    assert_eq!(tree.len(), 6);
    assert!((0..tree.len() as u32).all(|i| tree.is_done(NodeId(i))));
}

fn set_old(path: &Path, secs: u64) {
    let time = UNIX_EPOCH + Duration::from_secs(secs);
    File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_times(FileTimes::new().set_modified(time).set_accessed(time))
        .unwrap();
}

fn names(tree: &Tree, cat: Category) -> Vec<String> {
    let mut names: Vec<String> = tree
        .items(cat)
        .iter()
        .filter(|&&id| !tree.node(id).removed)
        .map(|&id| {
            let path = tree.path(id);
            let relative = path.strip_prefix(tree.root_path()).unwrap();
            relative.to_string_lossy().replace('\\', "/")
        })
        .collect();
    names.sort();
    names
}

fn classification_fixture(root: &Path) -> ClassifyConfig {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    write(root, "web/node_modules/foo/node_modules/x", 50_000);
    write(root, "rust/Cargo.toml", 1);
    write(root, "rust/target/bin", 10);
    write(root, "other/target/bin", 10);
    write(root, "home/Library/Caches/x/data", 10);
    write(root, "video.mov", 50_000);
    let old = write(root, "home/Downloads/old.zip", 50_000);
    set_old(&old, now - 400 * 86_400);
    write(root, "home/Downloads/new.zip", 10);
    ClassifyConfig {
        large_file_min: 10_000,
        now: now as i64,
        home: Some(root.join("home")),
        ..ClassifyConfig::default()
    }
}

#[test]
fn classification() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let config = classification_fixture(root);
    let tree = scan_with(root, config).0;
    assert_eq!(
        names(&tree, Category::BuildArtifacts),
        ["rust/target", "web/node_modules"]
    );
    assert_eq!(names(&tree, Category::Caches), ["home/Library/Caches/x"]);
    assert_eq!(
        names(&tree, Category::LargeFiles),
        ["home/Downloads/old.zip", "video.mov"]
    );
    assert_eq!(
        names(&tree, Category::OldDownloads),
        ["home/Downloads/old.zip"]
    );
    assert!(tree.node(find(&tree, "web/node_modules/foo")).in_item);
    assert!(!tree.category_growing(Category::Caches));
}

#[test]
fn remove_updates_ancestors_and_categories() {
    let dir = tempdir().unwrap();
    let config = classification_fixture(dir.path());
    let mut tree = scan_with(dir.path(), config).0;
    let id = find(&tree, "web/node_modules");
    let web = find(&tree, "web");
    let (size, files) = (tree.node(id).size, tree.node(id).files);
    let before = [tree.root(), web].map(|n| (tree.node(n).size, tree.node(n).files));
    let total = tree.category_total(Category::BuildArtifacts);

    tree.remove(id);

    let after = [tree.root(), web].map(|n| (tree.node(n).size, tree.node(n).files));
    for (b, a) in before.into_iter().zip(after) {
        assert_eq!(a, (b.0 - size, b.1 - files));
    }
    assert_eq!(tree.category_total(Category::BuildArtifacts), total - size);
    assert!(tree.node(id).removed);
    assert!(tree.node(web).children.is_empty());
}

#[test]
fn rescan_reproduces_totals() {
    let dir = tempdir().unwrap();
    let config = classification_fixture(dir.path());
    let (mut tree, scanner, events) = scan_with(dir.path(), config);
    let web = find(&tree, "web");
    let totals = |t: &Tree| (t.node(t.root()).size, t.node(t.root()).files);
    let before = totals(&tree);
    let artifacts = names(&tree, Category::BuildArtifacts);

    let key = scanner.start(tree.path(web));
    tree.reset_subtree(web, key);
    assert!(!tree.is_scan_complete());
    drive(&mut tree, &events);

    assert!(tree.is_scan_complete());
    assert_eq!(totals(&tree), before);
    assert_eq!(names(&tree, Category::BuildArtifacts), artifacts);
}
