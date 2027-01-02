//! Lists the mounted disks, off the interface thread.
//!
//! Listing what is mounted never waits for a disk. Asking a disk for its space can:
//! a network share that is gone may not answer for minutes. So each disk is asked on a
//! thread of its own, and the list goes out without the ones that take too long.

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, TryRecvError};

use crate::fmt::display_name;

#[cfg(any(target_os = "linux", test))]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
use other as platform;
#[cfg(windows)]
use windows as platform;

/// How long the list waits for the disks to answer.
const PATIENCE: Duration = Duration::from_secs(2);

/// A mounted disk, as `df` lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct Disk {
    /// Name shown to the user.
    pub name: String,
    /// Device or share it is mounted from.
    pub device: String,
    /// Folder it is mounted on.
    pub mount: PathBuf,
    /// Its space; none when the disk did not answer.
    pub space: Option<Space>,
    /// The scanned folder is on this disk.
    pub scanned: bool,
}

/// The space of a disk, in bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Space {
    /// Size of the disk.
    pub total: u64,
    /// Bytes in use.
    pub used: u64,
    /// Bytes the user can still write.
    pub available: u64,
}

impl Space {
    /// The part of the disk in use, from 0 to 1. Blocks kept for the system count in
    /// neither part, as in `df`.
    pub(crate) fn share(&self) -> f64 {
        let usable = u128::from(self.used) + u128::from(self.available);
        self.used as f64 / usable.max(1) as f64
    }
}

/// A mounted filesystem, as the system lists it.
#[derive(Clone, Debug, Default)]
struct Mount {
    name: String,
    device: String,
    path: PathBuf,
    /// The same for every mount of one filesystem.
    id: String,
    /// Not a disk, or one the system keeps out of the user's sight.
    hidden: bool,
}

// Each platform has two functions: `mounts` lists what is mounted, without waiting for
// any disk, and returns the scanned folder as those mounts name it. `ask` asks one disk
// for its space, and may take as long as the disk does.

/// What a disk answered.
struct Answer {
    space: Space,
    /// The disk's label, where only the disk itself knows it.
    label: Option<String>,
}

type Ask = fn(&Path) -> io::Result<Answer>;

/// Reads the disks in the background, one reading at a time.
pub(crate) struct Reader {
    root: PathBuf,
    rx: Option<Receiver<Vec<Disk>>>,
    /// Read once more after the current reading, which may have missed a change.
    again: bool,
    /// Disks that have not answered an earlier question yet. They are not asked
    /// again, so that a dead share cannot collect threads.
    waiting: Waiting,
}

type Waiting = Arc<Mutex<HashSet<PathBuf>>>;

impl Reader {
    /// A reader that lists the disk holding `root` first.
    pub fn new(root: PathBuf) -> Reader {
        Reader {
            root,
            rx: None,
            again: false,
            waiting: Waiting::default(),
        }
    }

    /// Starts a reading, or queues one if one is running.
    pub fn start(&mut self) {
        if self.rx.is_some() {
            self.again = true;
            return;
        }
        let (tx, rx) = crossbeam_channel::bounded(1);
        let (root, waiting) = (self.root.clone(), Arc::clone(&self.waiting));
        std::thread::spawn(move || {
            let (mounts, root) = platform::mounts(root);
            let mounts = choose(mounts, &root);
            let _ = tx.send(ask_all(mounts, &waiting, PATIENCE, platform::ask));
        });
        self.rx = Some(rx);
    }

    pub fn is_reading(&self) -> bool {
        self.rx.is_some()
    }

    /// The disks, once a reading is complete.
    pub fn poll(&mut self) -> Option<Vec<Disk>> {
        let disks = match self.rx.as_ref()?.try_recv() {
            Ok(disks) => Some(disks),
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => None,
        };
        self.rx = None;
        if std::mem::take(&mut self.again) {
            self.start();
        }
        disks
    }
}

/// The mounts worth listing, each filesystem once: the one holding `root` first, the
/// others by folder.
fn choose(mounts: Vec<Mount>, root: &Path) -> Vec<(Mount, bool)> {
    let depth = |mount: &Mount| mount.path.components().count();
    // A later mount covers an earlier one on the same folder.
    let holder = mounts
        .iter()
        .filter(|m| root.starts_with(&m.path))
        .max_by_key(|m| depth(m))
        .cloned();
    let mut rest: Vec<Mount> = Vec::new();
    for mount in mounts.into_iter().filter(|m| !m.hidden) {
        rest.retain(|m| m.path != mount.path);
        rest.push(mount);
    }
    rest.sort_by(|a, b| depth(a).cmp(&depth(b)).then_with(|| a.path.cmp(&b.path)));
    let mut seen = HashSet::new();
    rest.retain(|m| seen.insert(m.id.clone()));
    rest.sort_by(|a, b| a.path.cmp(&b.path));

    let mut out = Vec::new();
    if let Some(holder) = holder {
        // The filesystem may be better known by another of its folders.
        let known = rest.iter().position(|m| m.id == holder.id);
        out.push((known.map_or(holder, |i| rest.remove(i)), true));
    }
    out.extend(rest.into_iter().map(|m| (m, false)));
    out
}

/// Asks every disk for its space at the same time, for up to `patience`.
fn ask_all(
    mounts: Vec<(Mount, bool)>,
    waiting: &Waiting,
    patience: Duration,
    ask: Ask,
) -> Vec<Disk> {
    let deadline = Instant::now() + patience;
    let (tx, rx) = crossbeam_channel::unbounded();
    for (i, (mount, _)) in mounts.iter().enumerate() {
        let path = mount.path.clone();
        if !lock(waiting).insert(path.clone()) {
            continue;
        }
        let (tx, asked) = (tx.clone(), Arc::clone(waiting));
        let spawned = std::thread::Builder::new().spawn(move || {
            let answer = ask(&path);
            lock(&asked).remove(&path);
            let _ = tx.send((i, answer));
        });
        if spawned.is_err() {
            lock(waiting).remove(&mount.path);
        }
    }
    // The loop below ends when every thread has answered.
    drop(tx);
    let mut answers: Vec<Option<io::Result<Answer>>> = mounts.iter().map(|_| None).collect();
    while let Ok((i, answer)) = rx.recv_deadline(deadline) {
        answers[i] = Some(answer);
    }

    let mut disks = Vec::new();
    for ((mount, scanned), answer) in mounts.into_iter().zip(answers) {
        let (space, label) = match answer {
            // Without any space it is no disk, whatever the system calls it.
            Some(Ok(answer)) if answer.space.total == 0 && !scanned => continue,
            Some(Ok(answer)) => (Some(answer.space), answer.label),
            Some(Err(err)) if is_empty_drive(&err) => continue,
            Some(Err(_)) | None => (None, None),
        };
        disks.push(Disk {
            name: display_name(label.unwrap_or(mount.name).as_ref()),
            device: display_name(mount.device.as_ref()),
            mount: mount.path,
            space,
            scanned,
        });
    }
    disks
}

fn lock(waiting: &Waiting) -> std::sync::MutexGuard<'_, HashSet<PathBuf>> {
    waiting.lock().unwrap_or_else(PoisonError::into_inner)
}

/// True for a Windows drive letter without a disk in it, such as a card reader.
fn is_empty_drive(err: &io::Error) -> bool {
    const ERROR_NOT_READY: i32 = 21;
    cfg!(windows) && err.raw_os_error() == Some(ERROR_NOT_READY)
}

/// A name for a disk without a label: the last part of its folder.
#[cfg(any(not(windows), test))]
fn name_from(path: &Path) -> String {
    path.file_name()
        .map_or_else(|| "System".into(), |n| n.to_string_lossy().into_owned())
}

/// `//me@nas/media` without the user's name.
#[cfg(any(not(windows), test))]
fn without_user(device: &str) -> String {
    if let Some((host, rest)) = device.strip_prefix("//").and_then(|d| d.split_once('/')) {
        if let Some((_, host)) = host.rsplit_once('@') {
            return format!("//{host}/{rest}");
        }
    }
    device.to_string()
}

/// The share behind a Windows network drive, as `\\nas\media`, from the name of its
/// device: `\Device\LanmanRedirector\;Z:0000000000012345\nas\media`.
#[cfg(any(windows, test))]
fn share_of_device(device: &str) -> Option<String> {
    let (_, rest) = device.split_once(r"\;")?;
    let (_, share) = rest.split_once('\\')?;
    Some(format!(r"\\{share}"))
}

/// The share holding a canonical Windows path such as `\\?\UNC\nas\media\films`.
#[cfg(any(windows, test))]
fn share_of_path(path: &str) -> Option<String> {
    let rest = path.strip_prefix(r"\\?\UNC\")?;
    let mut parts = rest.split('\\');
    Some(format!(r"\\{}\{}", parts.next()?, parts.next()?))
}

/// Systems without a list of their own: only the disk that holds `root`.
#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
mod other {
    use super::{name_from, Mount, PathBuf};

    pub(super) use super::ask_statvfs as ask;

    pub(super) fn mounts(root: PathBuf) -> (Vec<Mount>, PathBuf) {
        let mount = Mount {
            name: name_from(&root),
            path: root.clone(),
            ..Mount::default()
        };
        (vec![mount], root)
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
fn ask_statvfs(path: &Path) -> io::Result<Answer> {
    let stats = fs4::statvfs(path)?;
    Ok(Answer {
        space: Space {
            total: stats.total_space(),
            used: stats.total_space().saturating_sub(stats.free_space()),
            available: stats.available_space(),
        },
        label: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mount(path: &str, id: &str) -> Mount {
        Mount {
            name: name_from(path.as_ref()),
            device: format!("/dev/{id}"),
            path: path.into(),
            id: id.into(),
            hidden: false,
        }
    }

    fn chosen(mounts: Vec<Mount>, root: &str) -> Vec<String> {
        let line = |(m, scanned): (Mount, bool)| {
            let mark = if scanned { "*" } else { "" };
            format!("{}{mark}", m.path.display())
        };
        choose(mounts, root.as_ref())
            .into_iter()
            .map(line)
            .collect()
    }

    #[test]
    fn the_disk_of_the_scanned_folder_comes_first() {
        let mounts = || vec![mount("/", "a"), mount("/mnt/z", "z"), mount("/mnt/b", "b")];
        assert_eq!(chosen(mounts(), "/home/me"), ["/*", "/mnt/b", "/mnt/z"]);
        assert_eq!(chosen(mounts(), "/mnt/z/films"), ["/mnt/z*", "/", "/mnt/b"]);
        // Only whole folder names count.
        assert_eq!(chosen(mounts(), "/mnt/zoo"), ["/*", "/mnt/b", "/mnt/z"]);
        assert!(chosen(Vec::new(), "/").is_empty());
    }

    #[test]
    fn each_filesystem_is_listed_once_under_its_shortest_folder() {
        let mounts = || {
            vec![
                mount("/srv/data/copy", "b"),
                mount("/", "a"),
                mount("/data", "b"),
            ]
        };
        assert_eq!(chosen(mounts(), "/home"), ["/*", "/data"]);
        // The scanned folder is below the other mount of the same filesystem.
        assert_eq!(chosen(mounts(), "/srv/data/copy/x"), ["/data*", "/"]);
    }

    #[test]
    fn a_later_mount_covers_an_earlier_one() {
        let mounts = vec![mount("/", "a"), mount("/mnt", "b"), mount("/mnt", "c")];
        let listed = choose(mounts, "/mnt/x".as_ref());
        let ids: Vec<_> = listed.iter().map(|(m, _)| m.id.as_str()).collect();
        assert_eq!(ids, ["c", "a"]);
    }

    #[test]
    fn hidden_mounts_are_left_out_unless_they_are_scanned() {
        let mounts = || {
            let mut tmp = mount("/tmp", "t");
            tmp.hidden = true;
            vec![mount("/", "a"), tmp]
        };
        assert_eq!(chosen(mounts(), "/home"), ["/*"]);
        assert_eq!(chosen(mounts(), "/tmp/x"), ["/tmp*", "/"]);
    }

    fn answer(total: u64) -> io::Result<Answer> {
        Ok(Answer {
            space: Space {
                total,
                used: total / 4,
                available: total / 2,
            },
            label: None,
        })
    }

    #[test]
    fn a_silent_or_unreadable_disk_does_not_hide_the_others() {
        fn ask(path: &Path) -> io::Result<Answer> {
            match path.to_str() {
                Some("/silent") => {
                    std::thread::sleep(Duration::from_millis(1500));
                    answer(1)
                }
                Some("/broken") => Err(io::Error::other("input/output error")),
                Some("/empty") => answer(0),
                _ => answer(400),
            }
        }
        let list = ["/", "/broken", "/empty", "/good", "/silent"];
        let mounts = || list.map(|p| (mount(p, p), p == "/")).to_vec();
        let waiting = Waiting::default();
        let start = Instant::now();
        let disks = ask_all(mounts(), &waiting, Duration::from_millis(300), ask);
        let found: Vec<_> = disks
            .iter()
            .map(|d| (d.mount.to_str().unwrap(), d.space.map(|s| s.total)))
            .collect();
        let expected = [
            ("/", Some(400)),
            ("/broken", None),
            ("/good", Some(400)),
            ("/silent", None),
        ];
        assert_eq!(found, expected);
        // The silent disk is not asked again while it still owes an answer, so the
        // others arrive without the wait.
        let again = Instant::now();
        assert_eq!(
            ask_all(mounts(), &waiting, Duration::from_secs(20), ask),
            disks
        );
        assert!(again.elapsed() < Duration::from_secs(10));
        assert!(start.elapsed() >= Duration::from_millis(300));
        assert_eq!(lock(&waiting).len(), 1);
    }

    #[test]
    fn a_reading_asked_for_during_another_one_follows_it() {
        let dir = tempfile::tempdir().unwrap();
        let mut reader = Reader::new(dir.path().canonicalize().unwrap());
        reader.start();
        reader.start();
        for _ in 0..2 {
            assert!(reader.is_reading());
            let start = Instant::now();
            let disks = loop {
                if let Some(disks) = reader.poll() {
                    break disks;
                }
                assert!(start.elapsed() < Duration::from_secs(30));
                std::thread::sleep(Duration::from_millis(1));
            };
            assert!(disks[0].scanned, "{disks:?}");
            assert!(disks[1..].iter().all(|d| !d.scanned), "{disks:?}");
            let space = disks[0].space.expect("the disk of the temporary folder");
            assert!(space.total > 0 && space.used <= space.total);
        }
        assert!(!reader.is_reading());
    }

    #[test]
    fn devices_are_shown_without_noise() {
        assert_eq!(without_user("//me@nas/media"), "//nas/media");
        assert_eq!(without_user("//nas/media"), "//nas/media");
        assert_eq!(without_user("/dev/disk3s5"), "/dev/disk3s5");
        assert_eq!(without_user("me@host:/srv"), "me@host:/srv");
        let drive = r"\Device\LanmanRedirector\;Z:0000000000012345\nas\media";
        assert_eq!(share_of_device(drive).as_deref(), Some(r"\\nas\media"));
        assert_eq!(share_of_device(r"\Device\HarddiskVolume3"), None);
        let path = r"\\?\UNC\nas\media\films";
        assert_eq!(share_of_path(path).as_deref(), Some(r"\\nas\media"));
        assert_eq!(share_of_path(r"\\?\C:\Users"), None);
    }

    #[test]
    fn blocks_kept_for_the_system_do_not_count_as_used() {
        let space = Space {
            total: 1000,
            used: 450,
            available: 450,
        };
        assert!((space.share() - 0.5).abs() < 1e-9);
        assert!(Space::default().share().abs() < 1e-9);
    }
}
