//! The UI state machine. No terminal I/O happens here.

use std::cmp::Ordering;
use std::collections::HashSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering as Atomic};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, TryRecvError};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::classify::{Category, Classifier, ClassifyConfig};
use crate::delete::{self, Method, Outcome, Plan, PlanItem, Remover, Report};
use crate::dupes::{self, DupeEvent, Group};
use crate::fmt::human_count;
use crate::model::{NodeId, Tree};
use crate::safety::{Refusal, SafetyContext};
use crate::scan::{unix_secs, EntryKind, ScanEvent, ScanOptions, Scanner};

/// How often the rows are re-sorted while results stream in.
const REBUILD_INTERVAL: Duration = Duration::from_millis(250);

/// Settings of an [`App`].
pub struct AppConfig {
    /// Canonical folder to scan.
    pub root: PathBuf,
    /// Home directory, for protection rules and `~` display.
    pub home: Option<PathBuf>,
    /// Classification rules.
    pub classify: ClassifyConfig,
    /// Scanner settings.
    pub scan: ScanOptions,
    /// Start with dry run on.
    pub dry_run: bool,
    /// Performs removals.
    pub remover: Arc<dyn Remover>,
}

/// One of the seven views.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum View {
    Folders,
    Large,
    Caches,
    Builds,
    OldDownloads,
    Duplicates,
    Marked,
}

impl View {
    pub(crate) const ALL: [View; 7] = [
        View::Folders,
        View::Large,
        View::Caches,
        View::Builds,
        View::OldDownloads,
        View::Duplicates,
        View::Marked,
    ];

    pub(crate) fn title(self) -> &'static str {
        match self {
            View::Folders => "Folders",
            View::Marked => "Marked",
            _ => self.category().map_or("", Category::label),
        }
    }

    pub(crate) fn short(self) -> &'static str {
        match self {
            View::Folders => "Folders",
            View::Large => "Large",
            View::Caches => "Caches",
            View::Builds => "Build",
            View::OldDownloads => "Old dl",
            View::Duplicates => "Dupes",
            View::Marked => "Marked",
        }
    }

    pub(crate) fn category(self) -> Option<Category> {
        match self {
            View::Large => Some(Category::LargeFiles),
            View::Caches => Some(Category::Caches),
            View::Builds => Some(Category::BuildArtifacts),
            View::OldDownloads => Some(Category::OldDownloads),
            View::Duplicates => Some(Category::Duplicates),
            View::Folders | View::Marked => None,
        }
    }
}

/// What a row or an opened level stands for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Key {
    Node(NodeId),
    Group(usize),
}

/// One row of the middle column.
pub(crate) struct Row {
    pub key: Key,
    pub label: String,
    pub size: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sort {
    Size,
    Name,
    Used,
}

impl Sort {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Sort::Size => "size",
            Sort::Name => "name",
            Sort::Used => "last used",
        }
    }
}

pub(crate) enum Dupes {
    NotStarted,
    Running {
        rx: Receiver<DupeEvent>,
        hashed: u64,
        total: u64,
    },
    Done(Vec<Group>),
}

pub(crate) enum Removal {
    Progress(usize),
    Finished(Report),
}

pub(crate) enum Dialog {
    /// Review before removal.
    Confirm {
        permanent: bool,
        typed: String,
        /// Items that failed the safety check when the dialog opened.
        refused: usize,
    },
    Removing {
        rx: Receiver<Removal>,
        ids: Vec<(PathBuf, NodeId)>,
        done: usize,
        total: usize,
        dry_run: bool,
    },
    Result(Report),
}

/// The application state.
pub struct App {
    pub(crate) config: AppConfig,
    pub(crate) safety: SafetyContext,
    scanner: Scanner,
    events: Receiver<ScanEvent>,
    pub(crate) tree: Tree,
    walks: usize,
    started: Instant,
    pub(crate) scan_time: Duration,
    pub(crate) reading: Option<NodeId>,
    pub(crate) view: View,
    pub(crate) stack: Vec<Key>,
    pub(crate) rows: Vec<Row>,
    pub(crate) cursor: usize,
    /// First visible row, maintained by the renderer.
    pub(crate) offset: usize,
    /// Visible rows, maintained by the renderer.
    pub(crate) page: usize,
    /// The row the cursor follows; none while it has not been moved.
    anchor: Option<Key>,
    pub(crate) sort: Sort,
    pub(crate) filter: String,
    pub(crate) filtering: bool,
    pub(crate) marks: HashSet<NodeId>,
    pub(crate) dupes: Dupes,
    cancel_dupes: Arc<AtomicBool>,
    /// Smallest file compared when looking for duplicates.
    dupe_min_size: u64,
    pub(crate) dialog: Option<Dialog>,
    pub(crate) help: bool,
    pub(crate) message: Option<String>,
    /// Total and available bytes of the scanned disk.
    pub(crate) disk: Option<(u64, u64)>,
    dirty: bool,
    rebuilt: Instant,
    quit: bool,
    /// Dry run is forced on and cannot be turned off.
    dry_run_locked: bool,
    /// Folders to rescan once the scanner is idle.
    rescans: Vec<NodeId>,
}

/// A file name made safe to draw.
pub(crate) fn display_name(name: &OsStr) -> String {
    name.to_string_lossy()
        .chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

fn disk_space(path: &Path) -> Option<(u64, u64)> {
    Some((
        fs4::total_space(path).ok()?,
        fs4::available_space(path).ok()?,
    ))
}

/// Shows `path` in the system file manager; failures are ignored.
fn reveal(path: &Path) {
    use std::process::{Command, Stdio};

    let mut command;
    if cfg!(target_os = "macos") {
        command = Command::new("open");
        command.arg("-R").arg(path);
    } else if cfg!(windows) {
        command = Command::new("explorer");
        let mut arg = std::ffi::OsString::from("/select,");
        arg.push(path);
        command.arg(arg);
    } else {
        command = Command::new("xdg-open");
        command.arg(path.parent().unwrap_or(path));
    }
    let child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    if let Ok(mut child) = child {
        std::thread::spawn(move || child.wait());
    }
}

impl App {
    /// Sets up the state and starts scanning the root.
    pub fn new(config: AppConfig) -> std::io::Result<App> {
        let safety = SafetyContext::new(&config.root, config.home.clone())?;
        let (scanner, events) = Scanner::new(config.scan);
        let root = safety.root().to_path_buf();
        let key = scanner.start(root.clone());
        let disk = disk_space(&root);
        let tree = Tree::new(root, key, Classifier::new(config.classify.clone()));
        let mut app = App {
            config,
            safety,
            scanner,
            events,
            tree,
            walks: 1,
            started: Instant::now(),
            scan_time: Duration::ZERO,
            reading: None,
            view: View::Folders,
            stack: Vec::new(),
            rows: Vec::new(),
            cursor: 0,
            offset: 0,
            page: 10,
            anchor: None,
            sort: Sort::Size,
            filter: String::new(),
            filtering: false,
            marks: HashSet::new(),
            dupes: Dupes::NotStarted,
            cancel_dupes: Arc::new(AtomicBool::new(false)),
            dupe_min_size: dupes::DEFAULT_MIN_SIZE,
            dialog: None,
            help: false,
            message: None,
            disk,
            dirty: false,
            rebuilt: Instant::now(),
            quit: false,
            dry_run_locked: false,
            rescans: Vec::new(),
        };
        app.rebuild();
        Ok(app)
    }

    /// Lowers or raises the smallest file compared for duplicates; applies to
    /// searches that have not started yet.
    pub fn set_duplicate_min_size(&mut self, bytes: u64) {
        self.dupe_min_size = bytes;
    }

    /// Forces dry run on for as long as the app lives.
    pub fn lock_dry_run(&mut self) {
        self.config.dry_run = true;
        self.dry_run_locked = true;
    }

    fn toggle_dry_run(&mut self) {
        self.config.dry_run = self.dry_run_locked || !self.config.dry_run;
    }

    /// The scanned tree.
    pub fn tree(&self) -> &Tree {
        &self.tree
    }

    /// True once the user asked to leave.
    pub fn should_quit(&self) -> bool {
        self.quit
    }

    /// True while scanning, hashing or removing.
    pub fn is_busy(&self) -> bool {
        self.scanning()
            || matches!(self.dupes, Dupes::Running { .. })
            || matches!(self.dialog, Some(Dialog::Removing { .. }))
    }

    pub(crate) fn scanning(&self) -> bool {
        self.walks > 0
    }

    pub(crate) fn elapsed(&self) -> Duration {
        if self.scanning() {
            self.started.elapsed()
        } else {
            self.scan_time
        }
    }

    /// Applies pending events for about `budget`; returns true if anything changed.
    pub fn pump(&mut self, budget: Duration) -> bool {
        let mut changed = self.pump_scan(budget);
        changed |= self.pump_dupes();
        changed |= self.pump_removal();
        changed |= self.start_queued_rescan();
        if self.dirty
            && (!self.scanning()
                || self.rows.is_empty()
                || self.rebuilt.elapsed() >= REBUILD_INTERVAL)
        {
            self.rebuild();
            changed = true;
        }
        changed
    }

    fn pump_scan(&mut self, budget: Duration) -> bool {
        let start = Instant::now();
        let mut changed = false;
        while let Ok(event) = self.events.try_recv() {
            changed = true;
            self.dirty = true;
            match event {
                ScanEvent::Batch(batch) => {
                    let id = self.tree.node_for_key(batch.dir);
                    self.tree.apply(batch);
                    self.reading = id.or(self.reading);
                }
                ScanEvent::Finished { .. } => {
                    self.walks = self.walks.saturating_sub(1);
                    if self.walks == 0 {
                        self.scan_time = self.started.elapsed();
                        self.disk = disk_space(self.tree.root_path());
                        self.start_dupes();
                    }
                }
            }
            if start.elapsed() >= budget {
                break;
            }
        }
        changed
    }

    fn start_dupes(&mut self) {
        if self.view != View::Duplicates
            || self.scanning()
            || !matches!(self.dupes, Dupes::NotStarted)
        {
            return;
        }
        let candidates = dupes::candidates(&self.tree, self.dupe_min_size);
        let rx = dupes::spawn(candidates, Arc::clone(&self.cancel_dupes));
        self.dupes = Dupes::Running {
            rx,
            hashed: 0,
            total: 0,
        };
    }

    fn pump_dupes(&mut self) -> bool {
        let Dupes::Running { rx, hashed, total } = &mut self.dupes else {
            return false;
        };
        let mut changed = false;
        let mut groups = None;
        loop {
            match rx.try_recv() {
                Ok(DupeEvent::Progress {
                    hashed: h,
                    total: t,
                }) => {
                    *hashed = h;
                    *total = t;
                    changed = true;
                }
                Ok(DupeEvent::Done(found)) => {
                    groups = Some(found);
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    groups = Some(Vec::new());
                    break;
                }
            }
        }
        if let Some(groups) = groups {
            self.dupes = Dupes::Done(groups);
            self.dirty = true;
            changed = true;
        }
        changed
    }

    fn pump_removal(&mut self) -> bool {
        let Some(Dialog::Removing { rx, done, .. }) = &mut self.dialog else {
            return false;
        };
        let mut changed = false;
        let report = loop {
            match rx.try_recv() {
                Ok(Removal::Progress(n)) => {
                    *done = n;
                    changed = true;
                }
                Ok(Removal::Finished(report)) => break report,
                Err(TryRecvError::Empty) => return changed,
                Err(TryRecvError::Disconnected) => {
                    self.dialog = None;
                    self.message = Some("Removal stopped unexpectedly".into());
                    return true;
                }
            }
        };
        let Some(Dialog::Removing { ids, .. }) = self.dialog.take() else {
            return true;
        };
        if !report.dry_run {
            for result in &report.results {
                let path = &result.item.path;
                let Some(&(_, id)) = ids.iter().find(|(p, _)| p == path) else {
                    continue;
                };
                match result.outcome {
                    Outcome::Removed => {
                        self.scanner.forget(path);
                        self.tree.remove(id);
                        self.marks.remove(&id);
                    }
                    // Part of it may be gone, so what is shown has to be read again.
                    Outcome::Failed(_) => {
                        self.marks.remove(&id);
                        match path.symlink_metadata() {
                            Err(_) => self.tree.remove(id),
                            Ok(meta) if meta.is_dir() => self.rescans.push(id),
                            Ok(_) => {}
                        }
                    }
                    Outcome::WouldRemove | Outcome::Refused(_) => {}
                }
            }
            let tree = &self.tree;
            self.marks.retain(|&id| !tree.node(id).removed);
            self.disk = disk_space(self.tree.root_path());
            self.trim_stack();
            self.rebuild();
        }
        self.dialog = Some(Dialog::Result(report));
        true
    }

    /// Leaves any opened level that no longer exists.
    fn trim_stack(&mut self) {
        let keep = self
            .stack
            .iter()
            .take_while(|&&key| match key {
                Key::Node(id) => !self.tree.node(id).removed,
                Key::Group(g) => self.copies(g).len() > 1,
            })
            .count();
        if keep < self.stack.len() {
            self.stack.truncate(keep);
            self.anchor = None;
            self.cursor = 0;
        }
    }

    /// The live copies of duplicate group `index`.
    pub(crate) fn copies(&self, index: usize) -> Vec<NodeId> {
        match &self.dupes {
            Dupes::Done(groups) => groups.get(index).map_or_else(Vec::new, |g| {
                g.ids
                    .iter()
                    .copied()
                    .filter(|&id| !self.tree.node(id).removed)
                    .collect()
            }),
            _ => Vec::new(),
        }
    }

    /// Bytes freed by keeping one copy of every group, once known.
    pub(crate) fn duplicate_total(&self) -> Option<u64> {
        let Dupes::Done(groups) = &self.dupes else {
            return None;
        };
        Some(
            groups
                .iter()
                .enumerate()
                .map(|(i, g)| g.file_len * (self.copies(i).len() as u64).saturating_sub(1))
                .sum(),
        )
    }

    /// Name of a group whose every copy is marked.
    pub(crate) fn fully_marked_group(&self) -> Option<String> {
        let Dupes::Done(groups) = &self.dupes else {
            return None;
        };
        (0..groups.len()).find_map(|i| {
            let copies = self.copies(i);
            let all = copies.len() > 1 && copies.iter().all(|&id| self.is_marked(id));
            all.then(|| display_name(&self.tree.node(copies[0]).name))
        })
    }

    fn is_marked(&self, id: NodeId) -> bool {
        self.marks.contains(&id) || self.marked_ancestor(id).is_some()
    }

    pub(crate) fn marked_ancestor(&self, id: NodeId) -> Option<NodeId> {
        let mut up = self.tree.node(id).parent;
        while let Some(parent) = up {
            if self.marks.contains(&parent) {
                return Some(parent);
            }
            up = self.tree.node(parent).parent;
        }
        None
    }

    fn is_inside(&self, id: NodeId, ancestor: NodeId) -> bool {
        let mut up = self.tree.node(id).parent;
        while let Some(parent) = up {
            if parent == ancestor {
                return true;
            }
            up = self.tree.node(parent).parent;
        }
        false
    }

    pub(crate) fn refusal(&self, id: NodeId) -> Option<Refusal> {
        self.safety.is_markable(&self.tree.path(id)).err()
    }

    pub(crate) fn marked_size(&self) -> u64 {
        self.marks.iter().map(|&id| self.tree.node(id).size).sum()
    }

    pub(crate) fn last_used(&self, id: NodeId) -> i64 {
        let node = self.tree.node(id);
        node.mtime.max(node.atime)
    }

    /// The label of an item outside its folder: `parent/name`.
    fn item_label(&self, id: NodeId) -> String {
        let node = self.tree.node(id);
        let name = display_name(&node.name);
        match node.parent {
            Some(parent) => format!("{}/{name}", display_name(&self.tree.node(parent).name)),
            None => name,
        }
    }

    fn node_row(&self, id: NodeId, label: String) -> Row {
        Row {
            key: Key::Node(id),
            label,
            size: self.tree.node(id).size,
        }
    }

    fn level_rows(&self) -> Vec<Row> {
        let children = |id: NodeId| -> Vec<Row> {
            self.tree
                .node(id)
                .children
                .iter()
                .map(|&c| self.node_row(c, display_name(&self.tree.node(c).name)))
                .collect()
        };
        match self.stack.last() {
            Some(&Key::Node(id)) => children(id),
            Some(&Key::Group(g)) => self
                .copies(g)
                .into_iter()
                .map(|id| {
                    let path = self.tree.path(id);
                    self.node_row(id, copy_label(&path, self.tree.root_path()))
                })
                .collect(),
            None => match self.view {
                View::Folders => children(self.tree.root()),
                View::Marked => self
                    .marks
                    .iter()
                    .map(|&id| self.node_row(id, self.item_label(id)))
                    .collect(),
                View::Duplicates => self.group_rows(),
                _ => {
                    let category = self.view.category().expect("category view");
                    self.tree
                        .items(category)
                        .iter()
                        .filter(|&&id| !self.tree.node(id).removed)
                        .map(|&id| self.node_row(id, self.item_label(id)))
                        .collect()
                }
            },
        }
    }

    fn group_rows(&self) -> Vec<Row> {
        let Dupes::Done(groups) = &self.dupes else {
            return Vec::new();
        };
        groups
            .iter()
            .enumerate()
            .filter_map(|(i, group)| {
                let copies = self.copies(i);
                (copies.len() > 1).then(|| Row {
                    key: Key::Group(i),
                    label: format!(
                        "{}  ×{}",
                        display_name(&self.tree.node(copies[0]).name),
                        copies.len()
                    ),
                    size: group.file_len * (copies.len() as u64 - 1),
                })
            })
            .collect()
    }

    fn compare(&self, a: &Row, b: &Row) -> Ordering {
        let used = |row: &Row| match row.key {
            Key::Node(id) => self.last_used(id),
            Key::Group(g) => self.copies(g).first().map_or(0, |&id| self.last_used(id)),
        };
        let name = |a: &Row, b: &Row| a.label.to_lowercase().cmp(&b.label.to_lowercase());
        match self.sort {
            Sort::Size => b.size.cmp(&a.size).then_with(|| name(a, b)),
            Sort::Name => name(a, b),
            Sort::Used => used(a).cmp(&used(b)).then_with(|| name(a, b)),
        }
    }

    /// Rebuilds, filters and sorts the rows, keeping the cursor on its row.
    fn rebuild(&mut self) {
        let mut rows = self.level_rows();
        if !self.filter.is_empty() {
            let needle = self.filter.to_lowercase();
            rows.retain(|r| r.label.to_lowercase().contains(&needle));
        }
        rows.sort_by(|a, b| self.compare(a, b));
        self.rows = rows;
        let found = self
            .anchor
            .and_then(|key| self.rows.iter().position(|r| r.key == key));
        match found {
            Some(index) => self.cursor = index,
            None if self.anchor.is_some() => self.move_to(self.cursor),
            None => self.cursor = 0,
        }
        self.dirty = false;
        self.rebuilt = Instant::now();
    }

    fn move_to(&mut self, index: usize) {
        self.cursor = index.min(self.rows.len().saturating_sub(1));
        self.anchor = self.rows.get(self.cursor).map(|r| r.key);
    }

    pub(crate) fn current(&self) -> Option<&Row> {
        self.rows.get(self.cursor)
    }

    fn current_node(&self) -> Option<NodeId> {
        match self.current()?.key {
            Key::Node(id) => Some(id),
            Key::Group(_) => None,
        }
    }

    /// Starts a level (or view) afresh.
    fn enter_level(&mut self, anchor: Option<Key>) {
        self.filter.clear();
        self.filtering = false;
        self.anchor = anchor;
        self.cursor = 0;
        self.offset = 0;
        self.rebuild();
    }

    fn set_view(&mut self, view: View) {
        self.view = view;
        self.stack.clear();
        self.start_dupes();
        self.enter_level(None);
    }

    fn open(&mut self) {
        let Some(row) = self.current() else { return };
        let key = row.key;
        let openable = match key {
            Key::Node(id) => self.tree.node(id).kind == EntryKind::Dir,
            Key::Group(_) => true,
        };
        if openable {
            self.anchor = Some(key);
            self.stack.push(key);
            self.enter_level(None);
        }
    }

    fn back(&mut self) {
        if let Some(key) = self.stack.pop() {
            self.enter_level(Some(key));
        }
    }

    fn toggle_mark(&mut self) {
        let Some(row) = self.current() else { return };
        let id = match row.key {
            Key::Node(id) => id,
            Key::Group(_) => {
                self.message = Some("Open the group and choose which copies to remove".into());
                return;
            }
        };
        let name = row.label.clone();
        if let Some(ancestor) = self.marked_ancestor(id) {
            let ancestor = display_name(&self.tree.node(ancestor).name);
            self.message = Some(format!("Already marked as part of {ancestor}"));
            return;
        }
        if !self.marks.remove(&id) {
            if let Some(refusal) = self.refusal(id) {
                self.message = Some(format!("Can't mark {name}: {refusal}"));
                return;
            }
            if self.tree.has_unknown(id) {
                let node = self.tree.node(id);
                let why = if node.skipped {
                    "it is on another filesystem"
                } else if node.error {
                    "it could not be read"
                } else {
                    "it contains a folder that could not be scanned"
                };
                self.message = Some(format!("Can't mark {name}: {why}"));
                return;
            }
            let inside: Vec<NodeId> = self
                .marks
                .iter()
                .copied()
                .filter(|&m| self.is_inside(m, id))
                .collect();
            for mark in inside {
                self.marks.remove(&mark);
            }
            self.marks.insert(id);
        }
        if self.view == View::Marked && self.stack.is_empty() {
            // The row left the list; the cursor keeps its place.
            self.anchor = None;
            let index = self.cursor;
            self.rebuild();
            self.move_to(index);
        } else {
            self.move_to(self.cursor + 1);
        }
    }

    /// The plan for the marked items as they are now.
    pub(crate) fn plan(&self, method: Method) -> Plan {
        let items = self
            .marks
            .iter()
            .map(|&id| {
                let node = self.tree.node(id);
                PlanItem {
                    path: self.tree.path(id),
                    size: node.size,
                    files: node.files,
                }
            })
            .collect();
        Plan::new(items, method, self.config.dry_run)
    }

    /// Marked items whose size is not final yet; removal waits for them.
    pub(crate) fn unfinished_marks(&self) -> usize {
        self.marks
            .iter()
            .filter(|&&id| !self.tree.is_done(id))
            .count()
    }

    /// Unmarks items that turned out to hold something the scan could not see.
    fn drop_unknown_marks(&mut self) {
        let before = self.marks.len();
        let tree = &self.tree;
        self.marks.retain(|&id| !tree.has_unknown(id));
        let dropped = before - self.marks.len();
        if dropped > 0 {
            self.message = Some(if dropped == 1 {
                "1 marked item was unmarked: its contents are not fully known".to_string()
            } else {
                format!("{dropped} marked items were unmarked: their contents are not fully known")
            });
            self.rebuild();
        }
    }

    /// Unmarks duplicate copies that no longer match what was compared.
    fn drop_changed_duplicates(&mut self) {
        let Dupes::Done(groups) = &self.dupes else {
            return;
        };
        let changed: Vec<NodeId> = groups
            .iter()
            .flat_map(|group| group.ids.iter().map(|&id| (id, group.file_len)))
            .filter(|&(id, len)| {
                self.marks.contains(&id)
                    && !self.tree.path(id).symlink_metadata().is_ok_and(|meta| {
                        meta.is_file()
                            && meta.len() == len
                            && unix_secs(meta.modified()) == self.tree.node(id).mtime
                    })
            })
            .map(|(id, _)| id)
            .collect();
        for &id in &changed {
            self.marks.remove(&id);
            let name = display_name(&self.tree.node(id).name);
            self.message = Some(format!(
                "{name} changed since it was compared and was unmarked"
            ));
        }
        if !changed.is_empty() {
            self.rebuild();
        }
    }

    fn review(&mut self) {
        if self.marks.is_empty() {
            self.message = Some("Nothing marked.".into());
            return;
        }
        self.drop_changed_duplicates();
        self.drop_unknown_marks();
        if self.marks.is_empty() {
            return;
        }
        let refused = self
            .plan(Method::Trash)
            .items
            .iter()
            .filter(|item| self.safety.check(&item.path).is_err())
            .count();
        self.dialog = Some(Dialog::Confirm {
            permanent: false,
            typed: String::new(),
            refused,
        });
    }

    fn execute(&mut self, method: Method) {
        self.drop_unknown_marks();
        if self.marks.is_empty() {
            self.dialog = None;
            return;
        }
        let plan = self.plan(method);
        let ids = self
            .marks
            .iter()
            .map(|&id| (self.tree.path(id), id))
            .collect();
        let (tx, rx) = crossbeam_channel::unbounded();
        let safety = self.safety.clone();
        let remover = Arc::clone(&self.config.remover);
        self.dialog = Some(Dialog::Removing {
            rx,
            ids,
            done: 0,
            total: plan.items.len(),
            dry_run: plan.dry_run,
        });
        std::thread::spawn(move || {
            let report = delete::execute(&plan, &safety, &*remover, &mut |done, _| {
                let _ = tx.send(Removal::Progress(done));
            });
            let _ = tx.send(Removal::Finished(report));
        });
    }

    fn rescan(&mut self) {
        let Some(id) = self.current_node() else {
            return;
        };
        if self.tree.node(id).kind != EntryKind::Dir {
            return;
        }
        if self.scanning() || !self.scanner.is_idle() {
            self.message = Some("Wait for the scan to finish".into());
            return;
        }
        self.rescan_node(id);
    }

    /// Starts the next folder queued after a failed removal, if the scanner is free.
    fn start_queued_rescan(&mut self) -> bool {
        if self.scanning() || !self.scanner.is_idle() {
            return false;
        }
        while let Some(id) = self.rescans.pop() {
            if !self.tree.node(id).removed {
                self.rescan_node(id);
                return true;
            }
        }
        false
    }

    /// Reads a folder again; the scanner must be idle.
    fn rescan_node(&mut self, id: NodeId) {
        let inside: Vec<NodeId> = self
            .marks
            .iter()
            .copied()
            .filter(|&m| self.is_inside(m, id))
            .collect();
        for mark in inside {
            self.marks.remove(&mark);
        }
        let key = self.scanner.start(self.tree.path(id));
        self.tree.reset_subtree(id, key);
        self.walks += 1;
        // The rescanned files are new nodes, so duplicates are searched again.
        self.cancel_dupes.store(true, Atomic::Relaxed);
        self.cancel_dupes = Arc::new(AtomicBool::new(false));
        self.dupes = Dupes::NotStarted;
        self.started = Instant::now();
        self.anchor = Some(Key::Node(id));
        self.trim_stack();
        self.rebuild();
    }

    /// Handles one key press.
    pub fn on_key(&mut self, key: KeyEvent) {
        let ctrl = key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        if ctrl {
            if key.code == KeyCode::Char('c') {
                self.quit();
            }
            return;
        }
        if matches!(self.dialog, Some(Dialog::Removing { .. })) {
            return;
        }
        self.message = None;
        if self.dialog.is_some() {
            self.dialog_key(key.code);
        } else if self.help {
            match key.code {
                KeyCode::Char('?') | KeyCode::Esc => self.help = false,
                KeyCode::Char('q') => self.quit(),
                _ => {}
            }
        } else if self.filtering {
            self.filter_key(key.code);
        } else {
            self.main_key(key.code);
        }
    }

    fn quit(&mut self) {
        self.cancel_dupes.store(true, Atomic::Relaxed);
        self.scanner.cancel();
        self.quit = true;
    }

    fn dialog_key(&mut self, code: KeyCode) {
        let unfinished = self.unfinished_marks() > 0;
        match &mut self.dialog {
            Some(Dialog::Confirm {
                permanent: true,
                typed,
                ..
            }) => match code {
                KeyCode::Esc => self.dialog = None,
                KeyCode::Backspace => {
                    typed.pop();
                }
                KeyCode::Char(c) if "delete".starts_with(&format!("{typed}{c}")) => typed.push(c),
                KeyCode::Enter if typed == "delete" && !unfinished => {
                    self.execute(Method::Permanent)
                }
                _ => {}
            },
            Some(Dialog::Confirm { permanent, .. }) => match code {
                KeyCode::Esc => self.dialog = None,
                KeyCode::Char('n') => self.toggle_dry_run(),
                KeyCode::Char('D') if !unfinished => *permanent = true,
                KeyCode::Enter if !unfinished => self.execute(Method::Trash),
                _ => {}
            },
            Some(Dialog::Result(_)) => self.dialog = None,
            Some(Dialog::Removing { .. }) | None => {}
        }
    }

    fn filter_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc => {
                self.filtering = false;
                self.filter.clear();
                self.rebuild();
            }
            KeyCode::Enter => self.filtering = false,
            KeyCode::Backspace => {
                self.filter.pop();
                self.rebuild();
            }
            KeyCode::Char(c) => {
                self.filter.push(c);
                self.rebuild();
            }
            KeyCode::Up => self.move_to(self.cursor.saturating_sub(1)),
            KeyCode::Down => self.move_to(self.cursor + 1),
            _ => {}
        }
    }

    fn main_key(&mut self, code: KeyCode) {
        let views = View::ALL.len();
        let index = View::ALL.iter().position(|&v| v == self.view).unwrap_or(0);
        match code {
            KeyCode::Char(c @ '1'..='7') => self.set_view(View::ALL[c as usize - '1' as usize]),
            KeyCode::Tab => self.set_view(View::ALL[(index + 1) % views]),
            KeyCode::BackTab => self.set_view(View::ALL[(index + views - 1) % views]),
            KeyCode::Up | KeyCode::Char('k') => self.move_to(self.cursor.saturating_sub(1)),
            KeyCode::Down | KeyCode::Char('j') => self.move_to(self.cursor + 1),
            KeyCode::PageUp => self.move_to(self.cursor.saturating_sub(self.page)),
            KeyCode::PageDown => self.move_to(self.cursor + self.page),
            KeyCode::Char('g') | KeyCode::Home => self.move_to(0),
            KeyCode::Char('G') | KeyCode::End => self.move_to(usize::MAX),
            KeyCode::Right | KeyCode::Char('l') | KeyCode::Enter => self.open(),
            KeyCode::Left | KeyCode::Char('h') => self.back(),
            KeyCode::Char(' ') => self.toggle_mark(),
            KeyCode::Char('u') => {
                self.marks.clear();
                self.rebuild();
            }
            KeyCode::Char('x') => self.review(),
            KeyCode::Char('/') => self.filtering = true,
            KeyCode::Esc if !self.filter.is_empty() => {
                self.filter.clear();
                self.rebuild();
            }
            KeyCode::Char('s') => {
                self.sort = match self.sort {
                    Sort::Size => Sort::Name,
                    Sort::Name => Sort::Used,
                    Sort::Used => Sort::Size,
                };
                self.move_to(self.cursor);
                self.rebuild();
            }
            KeyCode::Char('n') => self.toggle_dry_run(),
            KeyCode::Char('o') => {
                if let Some(id) = self.current_node() {
                    reveal(&self.tree.path(id));
                }
            }
            KeyCode::Char('r') => self.rescan(),
            KeyCode::Char('?') => self.help = true,
            KeyCode::Char('q') => self.quit(),
            _ => {}
        }
    }

    /// `1 item`, `5 items`.
    pub(crate) fn items_text(count: usize) -> String {
        let noun = if count == 1 { "item" } else { "items" };
        format!("{} {noun}", human_count(count as u64))
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.cancel_dupes.store(true, Atomic::Relaxed);
    }
}

/// Label for one copy in a duplicate group: the folder it is in, relative to the root.
///
/// The group row already shows the file name, so the folder is what tells copies apart.
pub(crate) fn copy_label(path: &std::path::Path, root: &std::path::Path) -> String {
    let relative = path.strip_prefix(root).unwrap_or(path);
    match relative.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => display_name(parent.as_os_str()),
        _ => display_name(relative.as_os_str()),
    }
}
