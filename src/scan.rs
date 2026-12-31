//! Parallel filesystem walker that streams one batch per directory.

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs::{self, Metadata};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crossbeam_channel::{Receiver, Sender};
use rayon::{Scope, ThreadPool, ThreadPoolBuilder};

pub use std::time::Duration;

/// Identifies one walked directory for the lifetime of a [`Scanner`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct DirKey(pub u32);

/// What kind of filesystem entry was seen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EntryKind {
    /// A directory.
    Dir,
    /// A regular file.
    File,
    /// A symbolic link; never followed.
    Symlink,
    /// Sockets, pipes, devices and the like.
    Other,
}

/// One entry of a listed directory.
#[derive(Debug)]
pub struct RawEntry {
    /// File name within the parent directory.
    pub name: OsString,
    /// Kind of entry.
    pub kind: EntryKind,
    /// Disk usage of this entry itself.
    pub size: u64,
    /// Modification time in unix seconds, 0 if unknown.
    pub mtime: i64,
    /// Access time in unix seconds, 0 if unknown.
    pub atime: i64,
    /// Present only for directories that will be walked.
    pub dir_key: Option<DirKey>,
}

/// The listing of one directory.
#[derive(Debug)]
pub struct DirBatch {
    /// The directory that was listed.
    pub dir: DirKey,
    /// Its entries.
    pub entries: Vec<RawEntry>,
    /// True when the directory could not be read.
    pub error: bool,
}

/// A message from the walker threads.
#[derive(Debug)]
pub enum ScanEvent {
    /// One directory was listed.
    Batch(DirBatch),
    /// A walk started with [`Scanner::start`] has ended.
    Finished {
        /// Key returned by `start`.
        key: DirKey,
        /// Time the walk took.
        elapsed: Duration,
    },
}

/// Settings for a [`Scanner`].
#[derive(Clone, Copy, Debug, Default)]
pub struct ScanOptions {
    /// Number of walker threads; 0 picks automatically.
    pub threads: usize,
    /// Whether to descend into other filesystems.
    pub cross_filesystems: bool,
}

struct Shared {
    tx: Sender<ScanEvent>,
    next_key: AtomicU32,
    cancelled: AtomicBool,
    active: AtomicUsize,
    cross_filesystems: bool,
    /// `(dev, ino)` of multiply-linked files, mapped to the path that counted it.
    #[cfg_attr(not(unix), allow(dead_code))]
    hard_links: Mutex<HashMap<(u64, u64), PathBuf>>,
}

impl Shared {
    fn new_key(&self) -> DirKey {
        DirKey(self.next_key.fetch_add(1, Ordering::Relaxed))
    }

    /// Size to report for a non-directory entry: zero for repeat hard links.
    #[cfg(unix)]
    fn file_size(&self, meta: &Metadata, path: impl FnOnce() -> PathBuf) -> u64 {
        use std::collections::hash_map::Entry;
        use std::os::unix::fs::MetadataExt;

        if meta.is_file() && meta.nlink() > 1 {
            let mut links = self
                .hard_links
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            match links.entry((meta.dev(), meta.ino())) {
                Entry::Occupied(_) => return 0,
                Entry::Vacant(slot) => {
                    slot.insert(path());
                }
            }
        }
        disk_usage(meta)
    }

    #[cfg(not(unix))]
    fn file_size(&self, meta: &Metadata, _path: impl FnOnce() -> PathBuf) -> u64 {
        disk_usage(meta)
    }
}

/// Walks directory trees on its own thread pool.
pub struct Scanner {
    pool: ThreadPool,
    shared: Arc<Shared>,
}

impl Scanner {
    /// Creates a scanner and the channel its events arrive on.
    pub fn new(opts: ScanOptions) -> (Scanner, Receiver<ScanEvent>) {
        let threads = if opts.threads == 0 {
            std::thread::available_parallelism().map_or(4, |n| n.get())
        } else {
            opts.threads
        };
        let pool = ThreadPoolBuilder::new()
            .num_threads(threads)
            .thread_name(|i| format!("disklet-scan-{i}"))
            .build()
            .expect("failed to start scanner threads");
        let (tx, rx) = crossbeam_channel::unbounded();
        let shared = Arc::new(Shared {
            tx,
            next_key: AtomicU32::new(0),
            cancelled: AtomicBool::new(false),
            active: AtomicUsize::new(0),
            cross_filesystems: opts.cross_filesystems,
            hard_links: Mutex::new(HashMap::new()),
        });
        (Scanner { pool, shared }, rx)
    }

    /// Allocates a key for `path` and starts walking it in the background.
    pub fn start(&self, path: PathBuf) -> DirKey {
        let key = self.shared.new_key();
        let shared = Arc::clone(&self.shared);
        // A rescan must count the hard links it claimed the first time again.
        shared
            .hard_links
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|_, counted| !counted.starts_with(&path));
        shared.active.fetch_add(1, Ordering::SeqCst);
        self.pool.spawn(move || {
            let started = Instant::now();
            // The start path itself must be a real directory, not a symlink to one.
            match fs::symlink_metadata(&path) {
                Ok(meta) if meta.is_dir() => {
                    let dev = device(&meta);
                    let shared = &*shared;
                    rayon::scope(|s| walk(s, shared, path, key, dev));
                }
                _ => {
                    let _ = shared.tx.send(ScanEvent::Batch(DirBatch {
                        dir: key,
                        entries: Vec::new(),
                        error: true,
                    }));
                }
            }
            shared.active.fetch_sub(1, Ordering::SeqCst);
            let _ = shared.tx.send(ScanEvent::Finished {
                key,
                elapsed: started.elapsed(),
            });
        });
        key
    }

    /// Stops all walkers from descending further; this scanner stays cancelled.
    pub fn cancel(&self) {
        self.shared.cancelled.store(true, Ordering::SeqCst);
    }

    /// True when no walk is in progress.
    pub fn is_idle(&self) -> bool {
        self.shared.active.load(Ordering::SeqCst) == 0
    }
}

impl Drop for Scanner {
    fn drop(&mut self) {
        self.cancel();
    }
}

fn walk<'s>(s: &Scope<'s>, shared: &'s Shared, path: PathBuf, key: DirKey, root_dev: u64) {
    if shared.cancelled.load(Ordering::Relaxed) {
        return;
    }
    let mut entries = Vec::new();
    let mut subdirs = Vec::new();
    let mut error = false;
    match fs::read_dir(&path) {
        Ok(listing) => {
            for entry in listing.flatten() {
                // `DirEntry::metadata` never follows symlinks.
                let Ok(meta) = entry.metadata() else {
                    continue;
                };
                let file_type = meta.file_type();
                let kind = if file_type.is_symlink() {
                    EntryKind::Symlink
                } else if file_type.is_dir() {
                    EntryKind::Dir
                } else if file_type.is_file() {
                    EntryKind::File
                } else {
                    EntryKind::Other
                };
                let name = entry.file_name();
                let mut dir_key = None;
                let size = if kind == EntryKind::Dir {
                    if shared.cross_filesystems || device(&meta) == root_dev {
                        let child = shared.new_key();
                        dir_key = Some(child);
                        subdirs.push((path.join(&name), child));
                    }
                    disk_usage(&meta)
                } else {
                    shared.file_size(&meta, || path.join(&name))
                };
                entries.push(RawEntry {
                    name,
                    kind,
                    size,
                    mtime: unix_secs(meta.modified()),
                    atime: unix_secs(meta.accessed()),
                    dir_key,
                });
            }
        }
        Err(_) => error = true,
    }
    // The batch goes out before any child is walked, so parents arrive first.
    let _ = shared.tx.send(ScanEvent::Batch(DirBatch {
        dir: key,
        entries,
        error,
    }));
    for (child, child_key) in subdirs {
        s.spawn(move |s| walk(s, shared, child, child_key, root_dev));
    }
}

/// Bytes the entry occupies on disk.
#[cfg(unix)]
pub(crate) fn disk_usage(meta: &Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    meta.blocks() * 512
}

/// Bytes the entry occupies on disk.
#[cfg(not(unix))]
pub(crate) fn disk_usage(meta: &Metadata) -> u64 {
    meta.len()
}

#[cfg(unix)]
fn device(meta: &Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    meta.dev()
}

#[cfg(not(unix))]
fn device(_meta: &Metadata) -> u64 {
    0
}

/// Converts a metadata timestamp to unix seconds, 0 if unknown.
pub(crate) fn unix_secs(time: std::io::Result<SystemTime>) -> i64 {
    time.ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs() as i64)
}

/// Reads size and times of a scan root, which no batch describes.
pub(crate) fn root_stat(path: &Path) -> (u64, i64, i64) {
    fs::symlink_metadata(path).map_or((0, 0, 0), |m| {
        (
            disk_usage(&m),
            unix_secs(m.modified()),
            unix_secs(m.accessed()),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_unique_and_scanner_becomes_idle() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("sub")).unwrap();
        let (scanner, rx) = Scanner::new(ScanOptions::default());
        let mut keys = Vec::new();
        for _ in 0..2 {
            let root = scanner.start(dir.path().to_path_buf());
            keys.push(root);
            loop {
                match rx.recv().unwrap() {
                    ScanEvent::Batch(b) => keys.extend(b.entries.iter().filter_map(|e| e.dir_key)),
                    ScanEvent::Finished { key, .. } => {
                        assert_eq!(key, root);
                        break;
                    }
                }
            }
        }
        assert!(scanner.is_idle());
        let unique: std::collections::HashSet<_> = keys.iter().collect();
        assert_eq!(unique.len(), 4);
    }

    #[test]
    fn missing_start_path_reports_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let (scanner, rx) = Scanner::new(ScanOptions {
            threads: 1,
            cross_filesystems: false,
        });
        scanner.start(dir.path().join("nope"));
        match rx.recv().unwrap() {
            ScanEvent::Batch(b) => assert!(b.error && b.entries.is_empty()),
            other => panic!("unexpected {other:?}"),
        }
    }
}
