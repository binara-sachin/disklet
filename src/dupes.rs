//! Finds duplicate files on demand: by size, then a prefix hash, then a full hash.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::hash::Hash;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crossbeam_channel::Receiver;
use rayon::prelude::*;

use crate::model::{NodeId, Tree};
use crate::scan::EntryKind;

/// Files smaller than this are never compared.
pub const DEFAULT_MIN_SIZE: u64 = 1_000_000;

const PREFIX_LEN: u64 = 16 * 1024;
const BUFFER_LEN: usize = 1024 * 1024;
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

/// A file that may have duplicates.
#[derive(Debug, Clone)]
pub struct Candidate {
    /// Node of the file in the tree.
    pub id: NodeId,
    /// Full path of the file.
    pub path: PathBuf,
}

/// A set of files with identical content. `ids` has at least two entries, in path order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// The identical files.
    pub ids: Vec<NodeId>,
    /// Length in bytes of each file.
    pub file_len: u64,
}

/// A message from a search started with [`spawn`].
#[derive(Debug)]
pub enum DupeEvent {
    /// Bytes hashed so far and the total that may need hashing.
    Progress {
        /// Bytes dealt with so far.
        hashed: u64,
        /// Bytes that may need hashing.
        total: u64,
    },
    /// The search has ended.
    Done(Vec<Group>),
}

/// Every live regular file of at least `min_size` (by `node.size`) that is not inside a
/// cache or build-artifact item. Cheap; runs on the caller's thread.
pub fn candidates(tree: &Tree, min_size: u64) -> Vec<Candidate> {
    (0..tree.len())
        .map(|i| NodeId(i as u32))
        .filter(|&id| {
            let node = tree.node(id);
            node.kind == EntryKind::File && !node.removed && !node.in_item && node.size >= min_size
        })
        .map(|id| Candidate {
            id,
            path: tree.path(id),
        })
        .collect()
}

/// Finds groups of identical files. Blocking. `progress(hashed, total)` is called at most
/// about 10 times a second. Returns early with what it has (possibly empty) once `cancel` is set.
pub fn find(
    candidates: Vec<Candidate>,
    cancel: &AtomicBool,
    progress: &(dyn Fn(u64, u64) + Sync),
) -> Vec<Group> {
    let mut sized = Vec::with_capacity(candidates.len());
    for candidate in candidates {
        if cancel.load(Ordering::Relaxed) {
            return Vec::new();
        }
        match fs::symlink_metadata(&candidate.path) {
            Ok(meta) if meta.is_file() && meta.len() > 0 => sized.push((meta.len(), candidate)),
            _ => {}
        }
    }

    let by_len = shared_keys(sized);
    let total = by_len.iter().fold(0u64, |sum, (len, files)| {
        sum.saturating_add(len.saturating_mul(files.len() as u64))
    });
    let meter = Meter {
        hashed: AtomicU64::new(0),
        total,
        last: Mutex::new(None),
        report: progress,
    };

    let mut found: Vec<(u64, Vec<Candidate>)> = by_len
        .into_par_iter()
        .flat_map(|(len, files)| identical(len, files, cancel, &meter))
        .collect();

    for (_, files) in &mut found {
        files.sort_by(|a, b| a.path.cmp(&b.path));
    }
    found.sort_by(|(a_len, a), (b_len, b)| {
        let reclaimable = |len: u64, files: &[Candidate]| {
            Reverse(len.saturating_mul((files.len() as u64).saturating_sub(1)))
        };
        reclaimable(*a_len, a)
            .cmp(&reclaimable(*b_len, b))
            .then_with(|| a[0].path.cmp(&b[0].path))
    });

    if !cancel.load(Ordering::Relaxed) {
        progress(total, total);
    }
    found
        .into_iter()
        .map(|(file_len, files)| Group {
            ids: files.into_iter().map(|c| c.id).collect(),
            file_len,
        })
        .collect()
}

/// Runs `find` on a new thread and reports through a channel; the last event is always `Done`.
pub fn spawn(candidates: Vec<Candidate>, cancel: Arc<AtomicBool>) -> Receiver<DupeEvent> {
    let (tx, rx) = crossbeam_channel::unbounded();
    std::thread::spawn(move || {
        let groups = find(candidates, &cancel, &|hashed, total| {
            let _ = tx.send(DupeEvent::Progress { hashed, total });
        });
        let _ = tx.send(DupeEvent::Done(groups));
    });
    rx
}

/// Throttled progress counter shared by the hashing threads.
struct Meter<'a> {
    hashed: AtomicU64,
    total: u64,
    last: Mutex<Option<Instant>>,
    report: &'a (dyn Fn(u64, u64) + Sync),
}

impl Meter<'_> {
    fn add(&self, bytes: u64) {
        let _ = self
            .hashed
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |hashed| {
                Some(hashed.saturating_add(bytes))
            });
        // A thread that finds the lock taken leaves the reporting to its holder.
        let Ok(mut last) = self.last.try_lock() else {
            return;
        };
        if !last.is_some_and(|at| at.elapsed() < PROGRESS_INTERVAL) {
            *last = Some(Instant::now());
            let hashed = self.hashed.load(Ordering::Relaxed).min(self.total);
            (self.report)(hashed, self.total);
        }
    }
}

/// Groups the files sharing a key, dropping keys seen only once.
fn shared_keys<K: Eq + Hash>(files: Vec<(K, Candidate)>) -> Vec<(K, Vec<Candidate>)> {
    let mut groups: HashMap<K, Vec<Candidate>> = HashMap::new();
    for (key, file) in files {
        groups.entry(key).or_default().push(file);
    }
    groups.into_iter().filter(|(_, g)| g.len() > 1).collect()
}

/// Splits files of one length into sets with identical content.
fn identical(
    len: u64,
    files: Vec<Candidate>,
    cancel: &AtomicBool,
    meter: &Meter<'_>,
) -> Vec<(u64, Vec<Candidate>)> {
    let prefixed: Vec<_> = files
        .into_par_iter()
        .filter_map(|file| match prefix_hash(&file.path, len, cancel) {
            Ok(hash) => Some((hash, file)),
            Err(_) => {
                meter.add(len);
                None
            }
        })
        .collect();

    let count = prefixed.len();
    let by_prefix = shared_keys(prefixed);
    let remaining: usize = by_prefix.iter().map(|(_, g)| g.len()).sum();
    meter.add(len.saturating_mul(count.saturating_sub(remaining) as u64));

    by_prefix
        .into_par_iter()
        .flat_map(|(_, files)| {
            let hashed: Vec<_> = files
                .into_par_iter()
                .filter_map(|file| {
                    let hash = full_hash(&file.path, len, cancel, meter).ok()?;
                    Some((hash, file))
                })
                .collect();
            shared_keys(hashed)
                .into_par_iter()
                .map(move |(_, files)| (len, files))
        })
        .collect()
}

fn check(cancel: &AtomicBool) -> io::Result<()> {
    if cancel.load(Ordering::Relaxed) {
        Err(io::ErrorKind::Interrupted.into())
    } else {
        Ok(())
    }
}

/// Opens a candidate, failing unless it is still a regular file of `len` bytes.
/// On unix a symlink is not followed and a pipe does not block.
fn open_candidate(path: &Path, len: u64) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(path)?;
    let meta = file.metadata()?;
    if meta.is_file() && meta.len() == len {
        Ok(file)
    } else {
        Err(io::ErrorKind::InvalidData.into())
    }
}

fn prefix_hash(path: &Path, len: u64, cancel: &AtomicBool) -> io::Result<blake3::Hash> {
    check(cancel)?;
    let mut prefix = Vec::with_capacity(PREFIX_LEN as usize);
    open_candidate(path, len)?
        .take(PREFIX_LEN)
        .read_to_end(&mut prefix)?;
    Ok(blake3::hash(&prefix))
}

/// Hashes a whole file, failing if it no longer holds `len` bytes.
fn full_hash(
    path: &Path,
    len: u64,
    cancel: &AtomicBool,
    meter: &Meter<'_>,
) -> io::Result<blake3::Hash> {
    let mut read = 0u64;
    let result = (|| {
        check(cancel)?;
        let mut file = open_candidate(path, len)?;
        let mut buffer = vec![0u8; BUFFER_LEN];
        let mut hasher = blake3::Hasher::new();
        loop {
            check(cancel)?;
            let n = match file.read(&mut buffer) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            };
            hasher.update(&buffer[..n]);
            read = read.saturating_add(n as u64);
            if read > len {
                break;
            }
            meter.add(n as u64);
        }
        if read == len {
            Ok(hasher.finalize())
        } else {
            Err(io::ErrorKind::InvalidData.into())
        }
    })();
    if result.is_err() {
        meter.add(len.saturating_sub(read));
    }
    result
}
