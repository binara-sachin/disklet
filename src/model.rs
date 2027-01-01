//! In-memory tree built from scan batches, owned by a single consumer.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::classify::{Category, Classifier, Tag};
use crate::scan::{root_stat, DirBatch, DirKey, EntryKind};

/// Index of a node in a [`Tree`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct NodeId(pub u32);

/// Progress of the scan beneath a node.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ScanState {
    /// Not listed yet.
    Queued,
    /// Listed, with directories beneath it still pending.
    Scanning,
    /// Everything beneath it is known.
    Done,
}

/// A file or directory in the tree.
#[derive(Debug)]
pub struct Node {
    /// File name (the root holds its final path component).
    pub name: Box<OsStr>,
    /// Parent node, absent for the root.
    pub parent: Option<NodeId>,
    /// Children in no particular order.
    pub children: Vec<NodeId>,
    /// Kind of entry.
    pub kind: EntryKind,
    /// Disk usage; for directories includes everything applied beneath.
    pub size: u64,
    /// Non-directory entries: 1 for a non-directory itself.
    pub files: u64,
    /// Modification time in unix seconds.
    pub mtime: i64,
    /// Access time in unix seconds.
    pub atime: i64,
    /// Scan progress.
    pub state: ScanState,
    /// The directory could not be read, fully or in part.
    pub error: bool,
    /// The directory was not walked because it is on another filesystem.
    pub skipped: bool,
    /// Nodes in this subtree, this one included, whose contents are unknown.
    pub unknown: u32,
    /// The node was removed from the tree.
    pub removed: bool,
    /// Set when this node is a cache or build-artifact item.
    pub tag: Option<Tag>,
    /// This node is such an item, or is inside one.
    pub in_item: bool,
}

/// Bookkeeping kept beside each node.
#[derive(Default)]
struct Info {
    /// Walked child directories that are not Done.
    pending: u32,
    /// This directory's own batch was applied.
    listed: bool,
    key: Option<DirKey>,
}

const CATEGORIES: usize = Category::ALL.len();

/// The scanned tree with running totals.
pub struct Tree {
    root_path: PathBuf,
    nodes: Vec<Node>,
    info: Vec<Info>,
    keys: Vec<Option<NodeId>>,
    classifier: Classifier,
    items: [Vec<NodeId>; CATEGORIES],
}

impl Tree {
    /// Creates a tree holding only the queued root.
    pub fn new(root_path: PathBuf, root_key: DirKey, classifier: Classifier) -> Tree {
        let (size, mtime, atime) = root_stat(&root_path);
        let name = root_path
            .file_name()
            .unwrap_or(root_path.as_os_str())
            .into();
        let root = Node {
            name,
            parent: None,
            children: Vec::new(),
            kind: EntryKind::Dir,
            size,
            files: 0,
            mtime,
            atime,
            state: ScanState::Queued,
            error: false,
            skipped: false,
            unknown: 0,
            removed: false,
            tag: None,
            in_item: false,
        };
        let mut tree = Tree {
            root_path,
            nodes: vec![root],
            info: vec![Info::default()],
            keys: Vec::new(),
            classifier,
            items: Default::default(),
        };
        tree.bind(root_key, NodeId(0));
        tree
    }

    /// The root node.
    pub fn root(&self) -> NodeId {
        NodeId(0)
    }

    /// Path the tree was scanned from.
    pub fn root_path(&self) -> &Path {
        &self.root_path
    }

    /// Looks up a node.
    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id.0 as usize]
    }

    /// Number of nodes ever created.
    #[allow(clippy::len_without_is_empty)]
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// The parents of a node, nearest first.
    pub fn ancestors(&self, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        std::iter::successors(self.node(id).parent, |&up| self.node(up).parent)
    }

    /// Full path of a node.
    pub fn path(&self, id: NodeId) -> PathBuf {
        let names: Vec<_> = std::iter::once(id)
            .chain(self.ancestors(id))
            .map(|n| self.node(n))
            // The root's name is already in `root_path`.
            .filter(|n| n.parent.is_some())
            .map(|n| &n.name)
            .collect();
        let mut path = self.root_path.clone();
        path.extend(names.iter().rev().map(|n| &***n));
        path
    }

    /// The directory a walker key is bound to.
    pub fn node_for_key(&self, key: DirKey) -> Option<NodeId> {
        self.keys.get(key.0 as usize).copied().flatten()
    }

    /// Applies one directory listing; unknown keys are ignored.
    pub fn apply(&mut self, batch: DirBatch) {
        let Some(&Some(id)) = self.keys.get(batch.dir.0 as usize) else {
            return;
        };
        let dir = id.0 as usize;
        if self.nodes[dir].removed || self.info[dir].listed {
            return;
        }
        let dir_in_item = self.nodes[dir].in_item;
        let verdicts = self
            .classifier
            .classify_dir(&self.path(id), dir_in_item, &batch.entries);

        let (mut size, mut files, mut pending) = (0u64, 0u64, 0u32);
        let mut unknown = u32::from(batch.error || batch.partial);
        self.nodes[dir].children.reserve(batch.entries.len());
        for (entry, verdict) in batch.entries.into_iter().zip(verdicts) {
            let child = NodeId(self.nodes.len() as u32);
            let is_dir = entry.kind == EntryKind::Dir;
            let key = entry.dir_key.filter(|_| is_dir);
            size = size.saturating_add(entry.size);
            files = files.saturating_add(u64::from(!is_dir));
            let skipped = is_dir && key.is_none();
            unknown += u32::from(skipped);
            pending += u32::from(key.is_some());
            if let Some(tag) = verdict.tag {
                self.items[tag.category as usize].push(child);
            }
            if verdict.large {
                self.items[Category::LargeFiles as usize].push(child);
            }
            if verdict.old_download {
                self.items[Category::OldDownloads as usize].push(child);
            }
            self.nodes.push(Node {
                name: entry.name.into_boxed_os_str(),
                parent: Some(id),
                children: Vec::new(),
                kind: entry.kind,
                size: entry.size,
                files: u64::from(!is_dir),
                mtime: entry.mtime,
                atime: entry.atime,
                state: if key.is_some() {
                    ScanState::Queued
                } else {
                    ScanState::Done
                },
                error: false,
                skipped,
                unknown: u32::from(skipped),
                removed: false,
                tag: verdict.tag,
                in_item: dir_in_item || verdict.tag.is_some(),
            });
            self.info.push(Info::default());
            if let Some(key) = key {
                self.bind(key, child);
            }
            self.nodes[dir].children.push(child);
        }

        self.adjust_up(id, |node| {
            node.size = node.size.saturating_add(size);
            node.files = node.files.saturating_add(files);
            node.unknown = node.unknown.saturating_add(unknown);
        });

        self.info[dir].listed = true;
        self.info[dir].pending += pending;
        self.nodes[dir].state = ScanState::Scanning;
        self.nodes[dir].error = batch.error || batch.partial;
        if batch.error || self.info[dir].pending == 0 {
            self.complete(id);
        }
    }

    /// True when everything beneath the node is known.
    pub fn is_done(&self, id: NodeId) -> bool {
        self.node(id).state == ScanState::Done
    }

    /// True when the node is, or contains, a directory whose contents are unknown.
    pub fn has_unknown(&self, id: NodeId) -> bool {
        self.node(id).unknown > 0
    }

    /// True when the root is done.
    pub fn is_scan_complete(&self) -> bool {
        self.is_done(self.root())
    }

    /// Removes a node and its subtree, updating ancestor totals.
    pub fn remove(&mut self, id: NodeId) {
        let node = self.node(id);
        let Some(parent) = node.parent else {
            return;
        };
        if node.removed {
            return;
        }
        let (size, files, was_done) = (node.size, node.files, node.state == ScanState::Done);
        let unknown = node.unknown;

        self.nodes[parent.0 as usize].children.retain(|&c| c != id);
        self.adjust_up(parent, |node| {
            node.size = node.size.saturating_sub(size);
            node.files = node.files.saturating_sub(files);
            node.unknown = node.unknown.saturating_sub(unknown);
        });
        self.mark_removed(vec![id]);

        if !was_done {
            self.child_completed(parent);
        }
    }

    /// Empties a directory and binds it to `new_key` so a rescan can rebuild it.
    pub fn reset_subtree(&mut self, id: NodeId, new_key: DirKey) {
        let index = id.0 as usize;
        if self.nodes[index].removed || self.nodes[index].kind != EntryKind::Dir {
            return;
        }
        let was_done = self.is_done(id);
        self.info[index].listed = false;
        let children = std::mem::take(&mut self.nodes[index].children);
        let (mut size, mut files, mut unknown) = (0u64, 0u64, 0u32);
        for &child in &children {
            let child = &self.nodes[child.0 as usize];
            size = size.saturating_add(child.size);
            files = files.saturating_add(child.files);
            unknown = unknown.saturating_add(child.unknown);
        }
        self.mark_removed(children);
        self.adjust_up(id, |node| {
            node.size = node.size.saturating_sub(size);
            node.files = node.files.saturating_sub(files);
            node.unknown = node.unknown.saturating_sub(unknown);
        });
        if let Some(old) = self.info[index].key {
            self.keys[old.0 as usize] = None;
        }
        self.info[index].pending = 0;
        self.nodes[index].state = ScanState::Queued;
        if self.nodes[index].error || self.nodes[index].skipped {
            self.adjust_up(id, |node| node.unknown = node.unknown.saturating_sub(1));
        }
        self.nodes[index].error = false;
        self.nodes[index].skipped = false;
        self.bind(new_key, id);

        if was_done {
            // Ancestors are waiting on this directory again.
            let mut up = self.nodes[index].parent;
            while let Some(ancestor) = up {
                let a = ancestor.0 as usize;
                self.info[a].pending = self.info[a].pending.saturating_add(1);
                if self.nodes[a].state != ScanState::Done {
                    break;
                }
                self.nodes[a].state = ScanState::Scanning;
                up = self.nodes[a].parent;
            }
        }
    }

    /// Items of a category, possibly including removed nodes.
    pub fn items(&self, cat: Category) -> &[NodeId] {
        &self.items[cat as usize]
    }

    /// Total size of the category's remaining items.
    pub fn category_total(&self, cat: Category) -> u64 {
        self.live_items(cat)
            .fold(0, |sum, n| sum.saturating_add(n.size))
    }

    /// True while the category's total may still change.
    pub fn category_growing(&self, cat: Category) -> bool {
        !self.is_scan_complete() || self.live_items(cat).any(|n| n.state != ScanState::Done)
    }

    fn live_items(&self, cat: Category) -> impl Iterator<Item = &Node> {
        self.items(cat)
            .iter()
            .map(|&id| self.node(id))
            .filter(|n| !n.removed)
    }

    /// Applies `change` to `id` and to every ancestor.
    fn adjust_up(&mut self, id: NodeId, mut change: impl FnMut(&mut Node)) {
        let mut up = Some(id);
        while let Some(next) = up {
            let node = &mut self.nodes[next.0 as usize];
            change(node);
            up = node.parent;
        }
    }

    /// Marks the given nodes and everything beneath them as removed.
    fn mark_removed(&mut self, mut stack: Vec<NodeId>) {
        while let Some(next) = stack.pop() {
            let node = &mut self.nodes[next.0 as usize];
            node.removed = true;
            stack.extend_from_slice(&node.children);
        }
    }

    fn bind(&mut self, key: DirKey, id: NodeId) {
        let slot = key.0 as usize;
        if slot >= self.keys.len() {
            self.keys.resize(slot + 1, None);
        }
        self.keys[slot] = Some(id);
        self.info[id.0 as usize].key = Some(key);
    }

    /// Marks a directory Done and tells its parent.
    fn complete(&mut self, id: NodeId) {
        self.nodes[id.0 as usize].state = ScanState::Done;
        if let Some(parent) = self.nodes[id.0 as usize].parent {
            self.child_completed(parent);
        }
    }

    /// One walked child of `dir` is no longer pending.
    fn child_completed(&mut self, dir: NodeId) {
        let info = &mut self.info[dir.0 as usize];
        info.pending = info.pending.saturating_sub(1);
        if info.pending == 0 && info.listed && !self.is_done(dir) {
            self.complete(dir);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classify::ClassifyConfig;
    use crate::scan::RawEntry;

    fn entry(name: &str, size: u64, key: Option<u32>) -> RawEntry {
        RawEntry {
            name: name.into(),
            kind: if key.is_some() {
                EntryKind::Dir
            } else {
                EntryKind::File
            },
            size,
            mtime: 0,
            atime: 0,
            dir_key: key.map(DirKey),
        }
    }

    fn batch(dir: u32, entries: Vec<RawEntry>) -> DirBatch {
        DirBatch {
            dir: DirKey(dir),
            entries,
            error: false,
            partial: false,
        }
    }

    fn tree() -> Tree {
        Tree::new(
            PathBuf::from("/disklet-test-missing"),
            DirKey(0),
            Classifier::new(ClassifyConfig::default()),
        )
    }

    #[test]
    fn states_and_totals_propagate() {
        let mut t = tree();
        t.apply(batch(0, vec![entry("a", 1, Some(1))]));
        assert_eq!(t.node(t.root()).state, ScanState::Scanning);
        let a = t.node(t.root()).children[0];
        assert_eq!(t.node(a).state, ScanState::Queued);
        t.apply(batch(9, vec![entry("x", 1, None)]));
        t.apply(batch(1, vec![entry("f", 10, None)]));
        assert!(t.is_scan_complete());
        assert_eq!(t.node(t.root()).size, 11);
        assert_eq!(t.node(t.root()).files, 1);
        let f = t.node(a).children[0];
        assert_eq!(
            t.path(f),
            Path::new("/disklet-test-missing").join("a").join("f")
        );
    }

    #[test]
    fn removing_a_pending_dir_completes_the_parent() {
        let mut t = tree();
        t.apply(batch(0, vec![entry("a", 5, Some(1))]));
        let a = t.node(t.root()).children[0];
        t.remove(a);
        t.remove(a);
        t.remove(t.root());
        assert!(t.is_scan_complete());
        assert_eq!(t.node(t.root()).size, 0);
        t.apply(batch(1, vec![entry("f", 10, None)]));
        assert_eq!(t.node(t.root()).size, 0);
    }

    #[test]
    fn reset_reopens_ancestors() {
        let mut t = tree();
        t.apply(batch(0, vec![entry("a", 1, Some(1))]));
        t.apply(batch(1, vec![entry("b", 1, Some(2))]));
        let a = t.node(t.root()).children[0];
        // Reset while a grandchild is still pending.
        t.reset_subtree(a, DirKey(3));
        t.apply(batch(2, vec![entry("late", 100, None)]));
        assert!(!t.is_scan_complete());
        t.apply(batch(3, vec![entry("f", 7, None)]));
        assert!(t.is_scan_complete());
        assert_eq!(t.node(t.root()).size, 8);
        // Reset again once everything is Done.
        t.reset_subtree(a, DirKey(4));
        assert!(!t.is_scan_complete());
        assert_eq!(t.node(t.root()).size, 1);
        t.apply(batch(4, Vec::new()));
        assert!(t.is_scan_complete());
    }

    #[test]
    fn resetting_a_huge_folder_is_fast() {
        let mut t = tree();
        t.apply(batch(0, vec![entry("a", 1, Some(1))]));
        let files = (0..50_000).map(|i| entry(&format!("f{i}"), 2, None));
        t.apply(batch(1, files.collect()));
        let a = t.node(t.root()).children[0];
        assert_eq!(t.node(t.root()).size, 100_001);
        let first = t.node(a).children[0];

        let started = std::time::Instant::now();
        t.reset_subtree(a, DirKey(2));
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
        assert!(t.node(first).removed && t.node(a).children.is_empty());
        assert_eq!((t.node(t.root()).size, t.node(t.root()).files), (1, 0));
        assert_eq!((t.node(a).size, t.node(a).files), (1, 0));
    }

    #[test]
    fn unknown_contents_are_counted_up_the_tree() {
        let mut t = tree();
        let unwalked = RawEntry {
            kind: EntryKind::Dir,
            ..entry("mount", 1, None)
        };
        t.apply(batch(
            0,
            vec![unwalked, entry("a", 1, Some(1)), entry("b", 1, Some(2))],
        ));
        let root = t.root();
        let [mount, a, b] = t.node(root).children[..] else {
            panic!("expected three children");
        };
        assert!(t.node(mount).skipped && t.has_unknown(mount));
        assert_eq!(t.node(root).unknown, 1);

        t.apply(batch(1, vec![entry("c", 1, Some(3))]));
        let c = t.node(a).children[0];
        t.apply(DirBatch {
            error: true,
            ..batch(3, Vec::new())
        });
        t.apply(DirBatch {
            partial: true,
            ..batch(2, vec![entry("f", 1, None)])
        });
        assert!(t.node(c).error && t.node(b).error);
        assert_eq!(t.node(b).children.len(), 1);
        assert_eq!((t.node(a).unknown, t.node(b).unknown), (1, 1));
        assert_eq!(t.node(root).unknown, 3);
        assert!(t.is_scan_complete());

        t.remove(b);
        assert_eq!(t.node(root).unknown, 2);
        t.reset_subtree(a, DirKey(4));
        assert!(!t.has_unknown(a));
        assert_eq!(t.node(root).unknown, 1);
        t.reset_subtree(mount, DirKey(5));
        assert!(!t.node(mount).skipped);
        assert!(!t.has_unknown(root));
    }
}
