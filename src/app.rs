//! The UI state machine. No terminal I/O happens here.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering as Atomic};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, TryRecvError};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::classify::{Category, Classifier, ClassifyConfig};
use crate::delete::{self, Method, Outcome, Part, Plan, PlanItem, Progress, Remover, Report};
use crate::disks::{Disk, Reader};
use crate::dupes::{self, DupeEvent, Group};
use crate::fmt::{display_name, items_text, strip_verbatim};
use crate::model::{NodeId, Tree};
use crate::safety::{self, Refusal, SafetyContext};
use crate::scan::{unix_secs, EntryKind, ScanEvent, ScanOptions, Scanner};

/// How often the rows are re-sorted while results stream in.
const REBUILD_INTERVAL: Duration = Duration::from_millis(250);

/// A folder with more files than this is deleted in parts.
const SPLIT_FILES: u64 = 1_000;

/// Folders with fewer files than this are not worth a step of their own.
const PART_MIN_FILES: u64 = 10;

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
    /// Remove items even from folders other users can write to.
    pub allow_shared_folders: bool,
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
            View::OldDownloads => "Old",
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

impl Key {
    /// The node behind a row, if it is not a duplicate group.
    pub(crate) fn node(self) -> Option<NodeId> {
        match self {
            Key::Node(id) => Some(id),
            Key::Group(_) => None,
        }
    }
}

/// What to do about a refused folder, when there is a way around it.
pub(crate) fn open_hint(refusal: &Refusal) -> &'static str {
    match refusal {
        Refusal::Protected(safety::STANDARD) => " Open it to mark items inside.",
        _ => "",
    }
}

/// Why `name` cannot be marked, as a sentence.
fn refusal_message(name: &str, refusal: &Refusal) -> String {
    let Refusal::Protected(reason) = refusal else {
        return format!("Can't mark {name}: {refusal}");
    };
    // Some reasons need a word to read as part of the sentence.
    let phrase = match *reason {
        safety::SYSTEM => "it is a system folder".to_string(),
        safety::FILESYSTEM_ROOT => "it is the filesystem root".to_string(),
        safety::HOLDS_HOME => format!("it {reason}"),
        _ => format!("it is {reason}"),
    };
    format!("Can't mark {name}: {phrase}.{}", open_hint(refusal))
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
            Sort::Used => "last used, oldest first",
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
    Part(u64),
    Item(Outcome),
    Finished(Report),
}

/// A removal in progress.
pub(crate) struct Removing {
    /// What is being removed.
    pub plan: Plan,
    /// What happened to the items finished so far, in plan order.
    pub outcomes: Vec<Outcome>,
    /// Bytes of the current item already gone.
    pub part: u64,
    pub started: Instant,
    /// Whole seconds since the start, as last shown.
    pub seconds: u64,
}

impl Removing {
    /// Items that were refused or failed so far.
    pub fn failed(&self) -> usize {
        self.outcomes.iter().filter(|o| has_failed(o)).count()
    }

    /// Bytes gone so far, and bytes that will be gone at the end. Items that failed count
    /// in neither.
    pub fn bytes(&self) -> (u64, u64) {
        let (mut done, mut total) = (0u64, 0u64);
        for (i, item) in self.plan.items.iter().enumerate() {
            match self.outcomes.get(i) {
                Some(outcome) if has_failed(outcome) => {}
                Some(_) => {
                    done = done.saturating_add(item.size);
                    total = total.saturating_add(item.size);
                }
                None => total = total.saturating_add(item.size),
            }
        }
        if let Some(item) = self.plan.items.get(self.outcomes.len()) {
            done = done.saturating_add(self.part.min(item.size));
        }
        (done, total)
    }

    /// How far along the removal is, from 0 to 1.
    pub fn fraction(&self) -> f64 {
        let (finished, items) = (self.outcomes.len(), self.plan.items.len());
        if finished == items {
            return 1.0;
        }
        let (done, total) = self.bytes();
        if total == 0 {
            finished as f64 / items as f64
        } else {
            done as f64 / total as f64
        }
    }
}

fn has_failed(outcome: &Outcome) -> bool {
    matches!(outcome, Outcome::Refused(_) | Outcome::Failed(_))
}

/// What a full rescan took off the mark list.
struct Restore {
    /// Items to mark again.
    paths: Vec<PathBuf>,
    /// Marks on duplicates, which are not put back.
    copies: usize,
}

/// The review shown before removal.
pub(crate) struct Review {
    pub permanent: bool,
    pub typed: String,
    /// Ids of the plan items that fail the safety check.
    pub refused: HashSet<u32>,
    /// What will be removed.
    pub plan: Plan,
    /// First item listed.
    pub scroll: usize,
    /// Largest useful `scroll`, maintained by the renderer.
    pub max_scroll: usize,
}

impl Review {
    // Position 1 is skipped: the "above" line would hide as much as it reveals.
    fn scroll_up(&mut self) {
        self.scroll = if self.scroll <= 2 { 0 } else { self.scroll - 1 };
    }

    fn scroll_down(&mut self) {
        let next = if self.scroll == 0 { 2 } else { self.scroll + 1 };
        self.scroll = next.min(self.max_scroll);
    }
}

/// The two pages of the window.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Page {
    CleanUp,
    Disks,
}

/// What a part of a disk's usage bar stands for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Fill {
    /// One of the largest folders of the scanned root, by rank.
    Folder(usize),
    /// Everything else below the scanned root.
    Other,
    /// Used space the scan did not cover.
    Outside,
    /// Used space of a disk that was not scanned.
    Used,
    Free,
}

pub(crate) struct Segment {
    pub part: Fill,
    pub label: String,
    pub size: u64,
}

/// Folders named in the usage bar.
const NAMED_FOLDERS: usize = 4;

pub(crate) enum Dialog {
    Confirm(Review),
    Removing {
        rx: Receiver<Removal>,
        state: Removing,
    },
    Result(Report),
}

/// The application state.
pub struct App {
    /// Set by the last draw when the terminal was too small to show anything.
    pub(crate) too_small: bool,
    pub(crate) config: AppConfig,
    pub(crate) safety: SafetyContext,
    scanner: Scanner,
    events: Receiver<ScanEvent>,
    pub(crate) tree: Tree,
    walks: usize,
    started: Instant,
    /// How long the first walk of the whole tree took, once it finished.
    scan_time: Option<Duration>,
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
    pub(crate) screen: Page,
    /// Mounted disks, the scanned one first.
    pub(crate) disks: Vec<Disk>,
    pub(crate) disk_cursor: usize,
    disk_reader: Reader,
    /// When the disks were last read, once they have been.
    disks_read: Option<Instant>,
    /// Ages on screen in whole minutes: of the scan and of the list of disks.
    minutes: [Option<u64>; 2],
    /// When the last walk of the whole tree finished.
    scanned_at: Option<Instant>,
    /// What to do once a full rescan finishes.
    restore: Option<Restore>,
    dirty: bool,
    rebuilt: Instant,
    quit: bool,
    /// Dry run is forced on and cannot be turned off.
    dry_run_locked: bool,
    /// Folders to rescan once the scanner is idle.
    rescans: Vec<NodeId>,
}

fn minutes_since(then: Instant) -> u64 {
    then.elapsed().as_secs() / 60
}

/// A time since `then`, as in `just now` or `12 min ago`.
fn ago(then: Instant) -> String {
    match minutes_since(then) {
        0 => "just now".to_string(),
        minutes @ 1..60 => format!("{minutes} min ago"),
        minutes => format!("{} h ago", minutes / 60),
    }
}

/// Shows `path` in the system file manager; failures are ignored.
fn reveal(path: &Path) {
    use std::process::{Command, Stdio};

    let mut command;
    if cfg!(target_os = "macos") {
        command = Command::new("/usr/bin/open");
        command.arg("-R").arg(path);
    } else if cfg!(windows) {
        command = Command::new("explorer");
        let mut arg = std::ffi::OsString::from("/select,");
        arg.push(strip_verbatim(path.to_path_buf()));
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
        let safety = SafetyContext::new(&config.root, config.home.clone())?
            .allow_shared_folders(config.allow_shared_folders);
        let (scanner, events) = Scanner::new(config.scan);
        let root = safety.root().to_path_buf();
        let key = scanner.start(root.clone());
        let disk_reader = Reader::new(root.clone());
        let tree = Tree::new(root, key, Classifier::new(config.classify.clone()));
        let mut app = App {
            config,
            safety,
            scanner,
            events,
            tree,
            walks: 1,
            started: Instant::now(),
            scan_time: None,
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
            screen: Page::CleanUp,
            disks: Vec::new(),
            disk_cursor: 0,
            disk_reader,
            disks_read: None,
            minutes: [None; 2],
            scanned_at: None,
            restore: None,
            dirty: false,
            rebuilt: Instant::now(),
            quit: false,
            too_small: false,
            dry_run_locked: false,
            rescans: Vec::new(),
        };
        app.disk_reader.start();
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
        self.message = Some(if self.config.dry_run {
            "Dry run on: nothing will be removed.".into()
        } else {
            "Dry run off: confirming will really remove items.".into()
        });
    }

    /// The scanned tree.
    pub fn tree(&self) -> &Tree {
        &self.tree
    }

    /// True once the user asked to leave.
    pub fn should_quit(&self) -> bool {
        self.quit
    }

    /// True while scanning, hashing, removing or reading the disks.
    pub fn is_busy(&self) -> bool {
        self.scanning()
            || self.disk_reader.is_reading()
            || matches!(self.dupes, Dupes::Running { .. })
            || matches!(self.dialog, Some(Dialog::Removing { .. }))
    }

    pub(crate) fn scanning(&self) -> bool {
        self.walks > 0
    }

    /// True while a folder is read again after the first scan.
    pub(crate) fn rescanning(&self) -> bool {
        self.scanning() && self.scan_time.is_some()
    }

    /// Duration of the first scan, running or finished.
    pub(crate) fn elapsed(&self) -> Duration {
        self.scan_time.unwrap_or_else(|| self.started.elapsed())
    }

    /// Applies pending events for about `budget`; returns true if anything changed.
    pub fn pump(&mut self, budget: Duration) -> bool {
        let scanned = self.pump_scan(budget);
        let mut changed = scanned;
        changed |= self.pump_dupes();
        changed |= self.pump_removal();
        changed |= self.pump_disks();
        changed |= self.pump_ages();
        let rescanned = self.start_queued_rescan();
        changed |= rescanned;
        if scanned || rescanned {
            self.refresh_plan();
        }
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
                        self.scan_time.get_or_insert_with(|| self.started.elapsed());
                        self.scanned_at.get_or_insert_with(Instant::now);
                        self.disk_reader.start();
                        self.restore_marks();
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
        let Some(Dialog::Removing { rx, state }) = &mut self.dialog else {
            return false;
        };
        let mut changed = false;
        let report = loop {
            match rx.try_recv() {
                Ok(Removal::Part(bytes)) => {
                    state.part = bytes;
                    changed = true;
                }
                Ok(Removal::Item(outcome)) => {
                    state.outcomes.push(outcome);
                    state.part = 0;
                    changed = true;
                }
                Ok(Removal::Finished(report)) => break Some(report),
                Err(TryRecvError::Empty) => {
                    // The clock on screen ticks even while nothing else happens.
                    let seconds = state.started.elapsed().as_secs();
                    if seconds != state.seconds {
                        state.seconds = seconds;
                        return true;
                    }
                    return changed;
                }
                Err(TryRecvError::Disconnected) => break None,
            }
        };
        let Some(Dialog::Removing { state, .. }) = self.dialog.take() else {
            return true;
        };
        let Some(report) = report else {
            // Any of the items may be gone, in part or in full.
            if !state.plan.dry_run {
                for item in &state.plan.items {
                    self.reconcile_failed(NodeId(item.id));
                }
                self.after_removal();
            }
            // Reachable only in builds that unwind; release builds abort on a panic.
            self.message = Some("Removal stopped unexpectedly".into());
            return true;
        };
        if !report.dry_run {
            for result in &report.results {
                let id = NodeId(result.item.id);
                match result.outcome {
                    Outcome::Removed | Outcome::Refused(Refusal::Missing) => {
                        self.scanner.forget(&result.item.path);
                        self.tree.remove(id);
                        self.marks.remove(&id);
                    }
                    Outcome::Failed(_) => self.reconcile_failed(id),
                    Outcome::WouldRemove | Outcome::Refused(_) => {}
                }
            }
            self.after_removal();
        }
        self.dialog = Some(Dialog::Result(report));
        true
    }

    /// Part of a failed item may be gone, so what is shown has to be read again.
    fn reconcile_failed(&mut self, id: NodeId) {
        self.marks.remove(&id);
        match self.tree.path(id).symlink_metadata() {
            Err(_) => self.tree.remove(id),
            Ok(meta) if meta.is_dir() => self.rescans.push(id),
            Ok(_) => {}
        }
    }

    fn after_removal(&mut self) {
        let tree = &self.tree;
        self.marks.retain(|&id| !tree.node(id).removed);
        self.disk_reader.start();
        self.trim_stack();
        self.rebuild();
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
                .map(|(i, g)| {
                    g.file_len
                        .saturating_mul((self.copies(i).len() as u64).saturating_sub(1))
                })
                .fold(0u64, |a, b| a.saturating_add(b)),
        )
    }

    /// The most common file name among `copies`; ties go to the first by name.
    pub(crate) fn group_name(&self, copies: &[NodeId]) -> String {
        let mut counts = BTreeMap::new();
        for &id in copies {
            *counts
                .entry(display_name(&self.tree.node(id).name))
                .or_insert(0_usize) += 1;
        }
        counts
            .into_iter()
            .min_by_key(|&(_, count)| Reverse(count))
            .map_or_else(String::new, |(name, _)| name)
    }

    /// The copies of group `index`, each labelled by what tells it apart: the
    /// folder it is in, plus its file name when another copy is in the same folder.
    pub(crate) fn copy_labels(&self, index: usize) -> Vec<(NodeId, String)> {
        let copies = self.copies(index);
        let folders: Vec<_> = copies.iter().map(|&id| self.tree.node(id).parent).collect();
        copies
            .into_iter()
            .map(|id| {
                let folder = self.tree.node(id).parent;
                let shared = folders.iter().filter(|&&f| f == folder).count() > 1;
                let path = self.tree.path(id);
                let relative = path.strip_prefix(self.tree.root_path()).unwrap_or(&path);
                let label = match relative.parent() {
                    Some(parent) if !parent.as_os_str().is_empty() => {
                        let folder = display_name(parent.as_os_str());
                        if shared {
                            format!("{folder}/{}", display_name(&self.tree.node(id).name))
                        } else {
                            folder
                        }
                    }
                    _ => display_name(relative.as_os_str()),
                };
                (id, label)
            })
            .collect()
    }

    /// Name of a group whose every copy is marked.
    pub(crate) fn fully_marked_group(&self) -> Option<String> {
        let Dupes::Done(groups) = &self.dupes else {
            return None;
        };
        if self.marks.is_empty() {
            return None;
        }
        (0..groups.len()).find_map(|i| {
            let copies = self.copies(i);
            let all = copies.len() > 1 && copies.iter().all(|&id| self.is_marked(id));
            all.then(|| self.group_name(&copies))
        })
    }

    pub(crate) fn is_marked(&self, id: NodeId) -> bool {
        self.marks.contains(&id) || self.marked_ancestor(id).is_some()
    }

    pub(crate) fn marked_ancestor(&self, id: NodeId) -> Option<NodeId> {
        self.tree.ancestors(id).find(|up| self.marks.contains(up))
    }

    fn is_inside(&self, id: NodeId, ancestor: NodeId) -> bool {
        self.tree.ancestors(id).any(|up| up == ancestor)
    }

    pub(crate) fn refusal(&self, id: NodeId) -> Option<Refusal> {
        self.safety.is_markable(&self.tree.path(id)).err()
    }

    pub(crate) fn marked_size(&self) -> u64 {
        self.marks
            .iter()
            .map(|&id| self.tree.node(id).size)
            .fold(0u64, |a, b| a.saturating_add(b))
    }

    pub(crate) fn last_used(&self, id: NodeId) -> i64 {
        let node = self.tree.node(id);
        node.mtime.max(node.atime)
    }

    /// The label of an item outside its folder: `parent/name`, or just the name
    /// directly under the root.
    fn item_label(&self, id: NodeId) -> String {
        let node = self.tree.node(id);
        let name = display_name(&node.name);
        match node.parent {
            Some(parent) if parent != self.tree.root() => {
                format!("{}/{name}", display_name(&self.tree.node(parent).name))
            }
            _ => name,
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
                .copy_labels(g)
                .into_iter()
                .map(|(id, label)| self.node_row(id, label))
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
                    label: format!("{}  ×{}", self.group_name(&copies), copies.len()),
                    size: group.file_len.saturating_mul(copies.len() as u64 - 1),
                })
            })
            .collect()
    }

    fn sort_rows(&self, rows: &mut [Row]) {
        let used = |key: Key| {
            let id = match key {
                Key::Node(id) => Some(id),
                Key::Group(g) => self.copies(g).first().copied(),
            };
            id.map_or(0, |id| self.last_used(id))
        };
        match self.sort {
            Sort::Size => {
                rows.sort_by_cached_key(|r| (Reverse(r.size), r.label.to_lowercase()));
            }
            Sort::Name => rows.sort_by_cached_key(|r| r.label.to_lowercase()),
            Sort::Used => rows.sort_by_cached_key(|r| (used(r.key), r.label.to_lowercase())),
        }
    }

    /// Rebuilds, filters and sorts the rows, keeping the cursor on its row.
    fn rebuild(&mut self) {
        let mut rows = self.level_rows();
        if !self.filter.is_empty() {
            let needle = self.filter.to_lowercase();
            rows.retain(|r| r.label.to_lowercase().contains(&needle));
        }
        self.sort_rows(&mut rows);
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
        self.current()?.key.node()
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

    /// Marks an item in place of anything marked inside it.
    fn mark(&mut self, id: NodeId) {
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
                self.message = Some(refusal_message(&name, &refusal));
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
            self.mark(id);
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
    fn plan(&self, method: Method) -> Plan {
        let items = self
            .marks
            .iter()
            .map(|&id| {
                let node = self.tree.node(id);
                PlanItem {
                    id: id.0,
                    kind: node.kind,
                    path: self.tree.path(id),
                    size: node.size,
                    files: node.files,
                    parts: Vec::new(),
                }
            })
            .collect();
        Plan::new(items, method, self.config.dry_run)
    }

    /// The folders inside `id` to delete one at a time, so that a large item shows progress.
    fn parts(&self, id: NodeId) -> Vec<Part> {
        let mut parts = Vec::new();
        let mut open = vec![id];
        while let Some(dir) = open.pop() {
            if self.tree.node(dir).files <= SPLIT_FILES {
                continue;
            }
            for &child in &self.tree.node(dir).children {
                let node = self.tree.node(child);
                if node.removed || node.kind != EntryKind::Dir || node.files < PART_MIN_FILES {
                    continue;
                }
                if node.files > SPLIT_FILES {
                    open.push(child);
                } else {
                    parts.push(Part {
                        path: self.tree.path(child),
                        size: node.size,
                    });
                }
            }
        }
        parts
    }

    /// Brings an open review up to date with a tree that is still being read.
    fn refresh_plan(&mut self) {
        if !matches!(self.dialog, Some(Dialog::Confirm(_))) {
            return;
        }
        if self.marks.is_empty() {
            self.dialog = None;
            return;
        }
        let plan = self.plan(Method::Trash);
        let refused = self.refused_in(&plan);
        if let Some(Dialog::Confirm(review)) = &mut self.dialog {
            review.plan = plan;
            review.refused = refused;
        }
    }

    /// Ids of the plan items that the safety check refuses now.
    fn refused_in(&self, plan: &Plan) -> HashSet<u32> {
        plan.items
            .iter()
            .filter(|item| self.safety.check(&item.path).is_err())
            .map(|item| item.id)
            .collect()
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

    /// Unmarks duplicate copies that no longer match what was compared, and all
    /// marked copies of a group if none of the ones being kept still matches.
    fn drop_changed_duplicates(&mut self) {
        let Dupes::Done(groups) = &self.dupes else {
            return;
        };
        let mut unmark = Vec::new();
        let mut message = None;
        for (index, group) in groups.iter().enumerate() {
            let copies = self.copies(index);
            let unchanged = |id: NodeId| {
                self.tree.path(id).symlink_metadata().is_ok_and(|meta| {
                    meta.is_file()
                        && meta.len() == group.file_len
                        && unix_secs(meta.modified()) == self.tree.node(id).mtime
                })
            };
            let marked: Vec<NodeId> = copies
                .iter()
                .copied()
                .filter(|id| self.marks.contains(id))
                .collect();
            if marked.is_empty() {
                continue;
            }
            let (same, changed): (Vec<NodeId>, Vec<NodeId>) =
                marked.into_iter().partition(|&id| unchanged(id));
            for &id in &changed {
                let name = display_name(&self.tree.node(id).name);
                message = Some(format!(
                    "{name} changed since it was compared and was unmarked"
                ));
            }
            let kept: Vec<NodeId> = copies
                .iter()
                .copied()
                .filter(|&id| changed.contains(&id) || !self.is_marked(id))
                .collect();
            unmark.extend(changed);
            if !same.is_empty() && !kept.is_empty() && !kept.iter().any(|&id| unchanged(id)) {
                let name = self.group_name(&copies);
                message = Some(format!(
                    "The copy of {name} being kept changed; its duplicates were unmarked"
                ));
                unmark.extend(same);
            }
        }
        if unmark.is_empty() {
            return;
        }
        for id in unmark {
            self.marks.remove(&id);
        }
        self.message = message;
        self.rebuild();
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
        let plan = self.plan(Method::Trash);
        let refused = self.refused_in(&plan);
        self.dialog = Some(Dialog::Confirm(Review {
            permanent: false,
            typed: String::new(),
            refused,
            plan,
            scroll: 0,
            max_scroll: 0,
        }));
    }

    fn execute(&mut self, method: Method) {
        let Some(Dialog::Confirm(review)) = self.dialog.take() else {
            return;
        };
        let mut plan = review.plan;
        let before = self.marks.len();
        self.drop_changed_duplicates();
        self.drop_unknown_marks();
        if self.marks.is_empty() {
            return;
        }
        if self.marks.len() != before {
            plan = self.plan(method);
        }
        // Both may have been chosen after the review opened.
        plan.method = method;
        plan.dry_run = self.config.dry_run;
        let (tx, rx) = crossbeam_channel::unbounded();
        let safety = self.safety.clone();
        let remover = Arc::clone(&self.config.remover);
        self.dialog = Some(Dialog::Removing {
            rx,
            state: Removing {
                plan: plan.clone(),
                outcomes: Vec::new(),
                part: 0,
                started: Instant::now(),
                seconds: 0,
            },
        });
        if method == Method::Permanent && !plan.dry_run {
            for item in &mut plan.items {
                item.parts = self.parts(NodeId(item.id));
            }
        }
        std::thread::spawn(move || {
            let report = delete::execute(&plan, &safety, &*remover, &mut |progress| {
                let _ = tx.send(match progress {
                    Progress::Part(bytes) => Removal::Part(bytes),
                    Progress::Item(outcome) => Removal::Item(outcome.clone()),
                });
            });
            let _ = tx.send(Removal::Finished(report));
        });
    }

    /// How long ago the tree was read, once it has been.
    pub(crate) fn scanned_ago(&self) -> Option<String> {
        self.scanned_at.map(ago)
    }

    /// How long ago the disks were read, once they have been.
    pub(crate) fn disks_ago(&self) -> Option<String> {
        self.disks_read.map(ago)
    }

    fn pump_disks(&mut self) -> bool {
        let Some(disks) = self.disk_reader.poll() else {
            return false;
        };
        // The cursor stays on its disk.
        let current = self.disks.get(self.disk_cursor).map(|d| &d.mount);
        self.disk_cursor = disks
            .iter()
            .position(|d| Some(&d.mount) == current)
            .unwrap_or_else(|| self.disk_cursor.min(disks.len().saturating_sub(1)));
        self.disks = disks;
        self.disks_read = Some(Instant::now());
        true
    }

    /// True when an age on screen, as in `12 min ago`, is out of date.
    fn pump_ages(&mut self) -> bool {
        let minutes = [self.scanned_at, self.disks_read].map(|then| then.map(minutes_since));
        std::mem::replace(&mut self.minutes, minutes) != minutes
    }

    /// What fills a disk, in the order of its bar. Free space comes last.
    pub(crate) fn segments(&self, disk: &Disk) -> Vec<Segment> {
        let Some(space) = disk.space else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut add = |part, label: String, size| {
            if size > 0 {
                out.push(Segment { part, label, size });
            }
        };
        if disk.scanned && !self.scanning() {
            let root = self.tree.node(self.tree.root());
            let mut folders: Vec<_> = root
                .children
                .iter()
                .map(|&id| self.tree.node(id))
                .filter(|node| node.kind == EntryKind::Dir)
                .collect();
            folders.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
            folders.truncate(NAMED_FOLDERS);
            let named = folders
                .iter()
                .fold(0u64, |sum, n| sum.saturating_add(n.size));
            for (rank, node) in folders.into_iter().enumerate() {
                add(Fill::Folder(rank), display_name(&node.name), node.size);
            }
            let name = if self.config.home.as_deref() == Some(self.tree.root_path()) {
                "~".to_string()
            } else {
                display_name(&root.name)
            };
            add(
                Fill::Other,
                format!("Other in {name}"),
                root.size.saturating_sub(named),
            );
            add(
                Fill::Outside,
                format!("Outside {name}"),
                space.used.saturating_sub(root.size),
            );
        } else {
            add(Fill::Used, "Used".to_string(), space.used);
        }
        add(Fill::Free, "Free".to_string(), space.available);
        out
    }

    /// Reads the whole tree again. Marks are put back when it finishes, except on
    /// duplicates, which must be compared again first.
    fn rescan_all(&mut self) {
        if self.scanning() || !self.scanner.is_idle() {
            self.message = Some("Wait for the scan to finish".into());
            return;
        }
        let copies: HashSet<NodeId> = match &self.dupes {
            Dupes::Done(groups) => groups.iter().flat_map(|g| g.ids.iter().copied()).collect(),
            _ => HashSet::new(),
        };
        let paths: Vec<PathBuf> = self
            .marks
            .iter()
            .filter(|id| !copies.contains(id))
            .map(|&id| self.tree.path(id))
            .collect();
        let restore = Restore {
            copies: self.marks.len() - paths.len(),
            paths,
        };
        self.scanned_at = None;
        self.rescan_node(self.tree.root());
        let mut message = "Rescanning everything…".to_string();
        if !restore.paths.is_empty() {
            message += &format!(
                " {} will be marked again after it",
                items_text(restore.paths.len())
            );
        }
        self.message = Some(message);
        self.restore = Some(restore);
    }

    /// Ends a full rescan: puts marks back and says which ones are gone.
    fn restore_marks(&mut self) {
        let Some(Restore { paths, copies }) = self.restore.take() else {
            return;
        };
        let mut gone = 0;
        for path in paths {
            match self.find(&path) {
                // Something above it was marked while the scan ran.
                Some(id) if self.marked_ancestor(id).is_some() => {}
                Some(id) if self.refusal(id).is_none() && !self.tree.has_unknown(id) => {
                    self.mark(id);
                }
                _ => gone += 1,
            }
        }
        let mut notes = Vec::new();
        if gone > 0 {
            notes.push(format!(
                "{} no longer there or can't be marked",
                items_text(gone)
            ));
        }
        if copies > 0 {
            notes.push(format!(
                "{} unmarked, as duplicates must be compared again",
                items_text(copies)
            ));
        }
        self.message = (!notes.is_empty()).then(|| format!("Rescanned. {}", notes.join("; ")));
    }

    fn find(&self, path: &Path) -> Option<NodeId> {
        let rest = path.strip_prefix(self.tree.root_path()).ok()?;
        rest.iter().try_fold(self.tree.root(), |at, name| {
            let children = &self.tree.node(at).children;
            children
                .iter()
                .copied()
                .find(|&c| &*self.tree.node(c).name == name)
        })
    }

    fn rescan(&mut self) {
        let Some(row) = self.current() else { return };
        let dir = row
            .key
            .node()
            .filter(|&id| self.tree.node(id).kind == EntryKind::Dir);
        let Some(id) = dir else {
            self.message = Some("Only folders can be rescanned".into());
            return;
        };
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
        let inside_count = inside.len();
        for mark in inside {
            self.marks.remove(&mark);
        }
        // Duplicates are compared again, so marks on copies lose their protection.
        let copies: Vec<NodeId> = match &self.dupes {
            Dupes::Done(groups) => groups
                .iter()
                .flat_map(|group| group.ids.iter().copied())
                .filter(|copy| self.marks.contains(copy))
                .collect(),
            _ => Vec::new(),
        };
        for copy in &copies {
            self.marks.remove(copy);
        }
        let mut unmarked = Vec::new();
        match inside_count {
            0 => {}
            1 => unmarked.push("1 marked item inside it was unmarked".to_string()),
            n => unmarked.push(format!("{n} marked items inside it were unmarked")),
        }
        match copies.len() {
            0 => {}
            n => {
                let were = if n == 1 {
                    "duplicate was"
                } else {
                    "duplicates were"
                };
                unmarked.push(format!(
                    "{n} marked {were} unmarked because duplicates must be compared again"
                ));
            }
        }
        let name = display_name(&self.tree.node(id).name);
        if !unmarked.is_empty() {
            self.message = Some(format!("Rescanning {name}; {}", unmarked.join("; ")));
        } else if self.message.is_none() {
            // A queued rescan leaves an earlier message in place.
            self.message = Some(format!("Rescanning {name}…"));
        }
        let key = self.scanner.start(self.tree.path(id));
        self.tree.reset_subtree(id, key);
        self.walks += 1;
        // The rescanned files are new nodes, so duplicates are searched again.
        self.cancel_dupes.store(true, Atomic::Relaxed);
        self.cancel_dupes = Arc::new(AtomicBool::new(false));
        self.dupes = Dupes::NotStarted;
        self.anchor = Some(Key::Node(id));
        self.trim_stack();
        self.rebuild();
    }

    /// Handles one key press.
    pub fn on_key(&mut self, key: KeyEvent) {
        let mods = key.modifiers;
        if mods.contains(KeyModifiers::CONTROL) && !mods.contains(KeyModifiers::ALT) {
            if key.code == KeyCode::Char('c') {
                self.quit();
            }
            return;
        }
        // Ctrl+Alt (AltGr) falls through as a character.
        if mods == KeyModifiers::ALT {
            return;
        }
        // Nothing is visible, so nothing but quitting is accepted; a removal in
        // progress still finishes first.
        if self.too_small {
            if key.code == KeyCode::Char('q')
                && !matches!(self.dialog, Some(Dialog::Removing { .. }))
            {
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
        } else if self.screen == Page::Disks {
            self.disks_key(key.code);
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
            Some(Dialog::Confirm(review)) => match code {
                KeyCode::Esc => self.dialog = None,
                KeyCode::Up => review.scroll_up(),
                KeyCode::Down => review.scroll_down(),
                KeyCode::Backspace if review.permanent => {
                    review.typed.pop();
                }
                KeyCode::Char(c) if review.permanent => {
                    if "delete".starts_with(&format!("{}{c}", review.typed)) {
                        review.typed.push(c);
                    }
                }
                KeyCode::Enter if review.permanent => {
                    if review.typed == "delete" && !unfinished {
                        self.execute(Method::Permanent);
                    }
                }
                KeyCode::Char('k') => review.scroll_up(),
                KeyCode::Char('j') => review.scroll_down(),
                KeyCode::Char('n') => self.toggle_dry_run(),
                KeyCode::Char('D') if !unfinished => review.permanent = true,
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

    fn disks_key(&mut self, code: KeyCode) {
        let last = self.disks.len().saturating_sub(1);
        match code {
            KeyCode::Char('d') | KeyCode::Esc => self.screen = Page::CleanUp,
            KeyCode::Up | KeyCode::Char('k') => {
                self.disk_cursor = self.disk_cursor.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.disk_cursor = (self.disk_cursor + 1).min(last);
            }
            KeyCode::Char('r') => self.disk_reader.start(),
            KeyCode::Char('?') => self.help = true,
            KeyCode::Char('q') => self.quit(),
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
                if !self.marks.is_empty() {
                    self.message = Some(format!("Unmarked {}", items_text(self.marks.len())));
                }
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
                self.message = Some(format!("Sorted by {}", self.sort.label()));
                self.move_to(self.cursor);
                self.rebuild();
            }
            KeyCode::Char('n') => self.toggle_dry_run(),
            KeyCode::Char('o') => {
                if let Some(id) = self.current_node() {
                    reveal(&self.tree.path(id));
                }
            }
            KeyCode::Char('r') => self.rescan_all(),
            KeyCode::Char('R') => self.rescan(),
            KeyCode::Char('d') => self.screen = Page::Disks,
            KeyCode::Char('?') => self.help = true,
            KeyCode::Char('q') => self.quit(),
            _ => {}
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.cancel_dupes.store(true, Atomic::Relaxed);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::delete::SystemRemover;

    /// An app on `root` that has not handled any scan result yet.
    pub(crate) fn app(root: &Path) -> App {
        let root = root.canonicalize().unwrap();
        App::new(AppConfig {
            home: Some(root.clone()),
            root,
            classify: ClassifyConfig::default(),
            scan: ScanOptions::default(),
            dry_run: true,
            allow_shared_folders: false,
            remover: Arc::new(SystemRemover),
        })
        .unwrap()
    }

    /// Waits for the scan and the disks.
    pub(crate) fn settle(app: &mut App) {
        let start = Instant::now();
        while app.is_busy() {
            assert!(start.elapsed() < Duration::from_secs(30), "stayed busy");
            app.pump(Duration::from_millis(20));
            std::thread::sleep(Duration::from_millis(1));
        }
        app.pump(Duration::from_millis(20));
    }

    #[test]
    fn ages_on_screen_are_redrawn_when_a_minute_passes() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app(dir.path());
        settle(&mut app);
        assert!(!app.pump(Duration::ZERO), "nothing changed");

        let earlier = |seconds| Instant::now().checked_sub(Duration::from_secs(seconds));
        app.scanned_at = earlier(61);
        assert!(app.pump(Duration::ZERO));
        assert_eq!(app.scanned_ago().as_deref(), Some("1 min ago"));
        assert!(!app.pump(Duration::ZERO), "redrawn once a minute only");

        app.disks_read = earlier(125);
        assert!(app.pump(Duration::ZERO));
        assert_eq!(app.disks_ago().as_deref(), Some("2 min ago"));
        assert!(!app.pump(Duration::ZERO));
    }
}
