//! Removes the items of a [`Plan`], each one only after [`SafetyContext::check`] passes.

use std::io;
use std::path::{Path, PathBuf};

use crate::safety::{Refusal, SafetyContext};
use crate::scan::EntryKind;

/// How items are removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    /// Move to the system trash.
    Trash,
    /// Delete for good.
    Permanent,
}

/// A folder inside an item that is deleted on its own, so that progress shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    /// Path under the item's path.
    pub path: PathBuf,
    /// Size in bytes.
    pub size: u64,
}

/// What [`execute`] reports while it runs.
#[derive(Debug, Clone, Copy)]
pub enum Progress<'a> {
    /// This many bytes of the current item are gone.
    Part(u64),
    /// The current item is finished.
    Item(&'a Outcome),
}

/// One file, folder or link to remove.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanItem {
    /// Opaque tag the caller gets back with the result.
    pub id: u32,
    /// Kind of entry that was scanned; anything else found at `path` is refused.
    pub kind: EntryKind,
    /// Path under the canonical scan root.
    pub path: PathBuf,
    /// Size in bytes.
    pub size: u64,
    /// Number of files covered.
    pub files: u64,
    /// Folders inside to delete first, one at a time. Only used by a permanent delete.
    pub parts: Vec<Part>,
}

/// What to remove, and how.
#[derive(Debug, Clone)]
pub struct Plan {
    /// Items in the order they are removed.
    pub items: Vec<PlanItem>,
    /// How to remove them.
    pub method: Method,
    /// If set, nothing is removed.
    pub dry_run: bool,
}

impl Plan {
    /// Builds a plan: drops duplicate and nested paths, then sorts largest first (ties by path).
    pub fn new(mut items: Vec<PlanItem>, method: Method, dry_run: bool) -> Plan {
        // Paths order by component, so everything inside a folder directly follows it.
        items.sort_by(|a, b| a.path.cmp(&b.path));
        // `dedup_by` passes the later item first, then the last one kept.
        items.dedup_by(|later, kept| later.path.starts_with(&kept.path));
        items.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.path.cmp(&b.path)));
        Plan {
            items,
            method,
            dry_run,
        }
    }

    /// Total size of all items in bytes.
    pub fn total_size(&self) -> u64 {
        self.items
            .iter()
            .fold(0, |sum, item| sum.saturating_add(item.size))
    }

    /// Total number of files in all items.
    pub fn total_files(&self) -> u64 {
        self.items
            .iter()
            .fold(0, |sum, item| sum.saturating_add(item.files))
    }
}

/// Performs the actual removal; replaceable in tests.
pub trait Remover: Send + Sync {
    /// Moves `path` to the trash. An [`io::ErrorKind::Unsupported`] error means
    /// it was not attempted, because the item cannot go there safely.
    fn trash(&self, path: &Path) -> io::Result<()>;
    /// Deletes `path` for good.
    fn delete_permanently(&self, path: &Path) -> io::Result<()>;
}

/// The real [`Remover`], acting on the filesystem.
pub struct SystemRemover;

impl Remover for SystemRemover {
    #[cfg(target_os = "macos")]
    fn trash(&self, path: &Path) -> io::Result<()> {
        use trash::macos::{DeleteMethod, TrashContextExtMacos};

        // The default method scripts Finder, which needs extra permissions.
        let mut ctx = trash::TrashContext::default();
        ctx.set_delete_method(DeleteMethod::NsFileManager);
        ctx.delete(path).map_err(io::Error::other)
    }

    #[cfg(not(target_os = "macos"))]
    fn trash(&self, path: &Path) -> io::Result<()> {
        #[cfg(windows)]
        let path = &{
            if changes_without_verbatim(path) {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "this name cannot be moved to the Recycle Bin safely; use permanent delete (D)",
                ));
            }
            crate::fmt::strip_verbatim(path.to_path_buf())
        };
        #[cfg(unix)]
        {
            let data = dirs::data_dir().or_else(dirs::home_dir);
            check_trash_volume(path, data.as_deref())?;
        }
        trash::delete(path).map_err(io::Error::other)
    }

    fn delete_permanently(&self, path: &Path) -> io::Result<()> {
        let kind = path.symlink_metadata()?.file_type();
        // `is_dir` is false for a symlink, and `remove_dir_all` never follows links inside.
        if kind.is_dir() {
            return std::fs::remove_dir_all(path);
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::FileTypeExt;
            if kind.is_symlink_dir() {
                return std::fs::remove_dir(path);
            }
        }
        std::fs::remove_file(path)
    }
}

/// True if Windows would read some name in `path` differently without the `\\?\` prefix.
#[cfg_attr(not(windows), allow(dead_code))]
fn changes_without_verbatim(path: &Path) -> bool {
    path.to_string_lossy().split(['\\', '/']).any(|name| {
        let stem = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
        let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || matches!(
                stem.as_bytes(),
                [b'C', b'O', b'M', b'1'..=b'9'] | [b'L', b'P', b'T', b'1'..=b'9']
            );
        device || name.ends_with(['.', ' '])
    })
}

/// The mount point `path` is under, going by the text of `/proc/self/mountinfo`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn mount_point_of(mountinfo: &str, path: &Path) -> Option<PathBuf> {
    mountinfo
        .lines()
        .filter_map(|line| line.split(' ').nth(4))
        .map(|field| PathBuf::from(unescape_octal(field)))
        .filter(|mount| path.starts_with(mount))
        .max_by_key(|mount| mount.components().count())
}

/// Undoes the `\040` style escapes of the mount table.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn unescape_octal(field: &str) -> String {
    let mut out = Vec::with_capacity(field.len());
    let mut rest = field.as_bytes();
    while let Some((&byte, tail)) = rest.split_first() {
        if let (b'\\', [a @ b'0'..=b'3', b @ b'0'..=b'7', c @ b'0'..=b'7', after @ ..]) =
            (byte, tail)
        {
            out.push((a - b'0') * 64 + (b - b'0') * 8 + (c - b'0'));
            rest = after;
        } else {
            out.push(byte);
            rest = tail;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Refuses to trash an item whose volume is not the one the home Trash is on.
#[cfg(unix)]
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn check_trash_volume(item: &Path, data_dir: Option<&Path>) -> io::Result<()> {
    use std::os::unix::fs::MetadataExt;

    // The data folder may not exist yet; it will be made on its ancestor's volume.
    let existing = data_dir
        .and_then(|dir| dir.ancestors().find(|dir| dir.metadata().is_ok()))
        .ok_or_else(other_volume_error)?;
    let parent = item.parent().unwrap_or(item);
    same_volume(existing.metadata()?.dev(), parent.symlink_metadata()?.dev())?;
    // Bind mounts share a device number, yet nothing can be renamed across them.
    #[cfg(target_os = "linux")]
    same_mount(existing, parent)?;
    Ok(())
}

/// Refuses two paths that lie under different mount points.
#[cfg(target_os = "linux")]
fn same_mount(trash: &Path, parent: &Path) -> io::Result<()> {
    // Without the table, the device comparison has to do.
    let Ok(table) = std::fs::read_to_string("/proc/self/mountinfo") else {
        return Ok(());
    };
    let mount = |path: &Path| {
        let real = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        mount_point_of(&table, &real)
    };
    if mount(trash) == mount(parent) {
        Ok(())
    } else {
        Err(other_volume_error())
    }
}

#[cfg(unix)]
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn same_volume(trash_dev: u64, item_dev: u64) -> io::Result<()> {
    if trash_dev == item_dev {
        Ok(())
    } else {
        Err(other_volume_error())
    }
}

#[cfg(unix)]
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn other_volume_error() -> io::Error {
    io::Error::new(
        io::ErrorKind::Unsupported,
        "no safe Trash on this volume; use permanent delete (D)",
    )
}

/// What happened to one item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// It was trashed or deleted.
    Removed,
    /// Dry run: it would have been removed.
    WouldRemove,
    /// The safety check refused it.
    Refused(Refusal),
    /// Removal was attempted and failed.
    Failed(String),
}

/// An item together with its outcome.
#[derive(Debug, Clone)]
pub struct ItemResult {
    /// The item from the plan.
    pub item: PlanItem,
    /// What happened to it.
    pub outcome: Outcome,
}

/// The results of running a plan.
#[derive(Debug, Clone)]
pub struct Report {
    /// One result per plan item, in plan order.
    pub results: Vec<ItemResult>,
    /// The method of the plan.
    pub method: Method,
    /// Whether this was a dry run.
    pub dry_run: bool,
}

impl Report {
    fn succeeded(&self) -> impl Iterator<Item = &ItemResult> {
        self.results
            .iter()
            .filter(|r| matches!(r.outcome, Outcome::Removed | Outcome::WouldRemove))
    }

    /// Bytes removed, or that would be removed in a dry run.
    pub fn freed_bytes(&self) -> u64 {
        self.succeeded()
            .fold(0, |sum, r| sum.saturating_add(r.item.size))
    }

    /// Number of items removed, or that would be removed in a dry run.
    pub fn removed_count(&self) -> usize {
        self.succeeded().count()
    }

    /// Number of items refused or failed.
    pub fn failed_count(&self) -> usize {
        self.results.len().saturating_sub(self.removed_count())
    }
}

/// Runs the plan, calling `on_progress` as parts and items finish.
pub fn execute(
    plan: &Plan,
    ctx: &SafetyContext,
    remover: &dyn Remover,
    on_progress: &mut dyn FnMut(Progress),
) -> Report {
    let mut results = Vec::with_capacity(plan.items.len());
    for item in &plan.items {
        let outcome = remove_one(item, plan, ctx, remover, on_progress);
        on_progress(Progress::Item(&outcome));
        results.push(ItemResult {
            item: item.clone(),
            outcome,
        });
    }
    Report {
        results,
        method: plan.method,
        dry_run: plan.dry_run,
    }
}

/// A [`Remover`] is called only here and in [`delete_in_parts`].
fn remove_one(
    item: &PlanItem,
    plan: &Plan,
    ctx: &SafetyContext,
    remover: &dyn Remover,
    on_progress: &mut dyn FnMut(Progress),
) -> Outcome {
    let path = item.path.as_path();
    if let Err(refusal) = ctx.check(path) {
        return Outcome::Refused(refusal);
    }
    match path.symlink_metadata() {
        Ok(meta) if EntryKind::of(meta.file_type()) == item.kind => {}
        Ok(_) => return Outcome::Refused(Refusal::Changed),
        Err(_) => return Outcome::Refused(Refusal::Missing),
    }
    if plan.dry_run {
        return Outcome::WouldRemove;
    }
    let removed = match plan.method {
        Method::Trash => remover.trash(path),
        Method::Permanent => delete_in_parts(item, ctx, remover, on_progress),
    };
    match removed {
        Ok(()) => Outcome::Removed,
        Err(error)
            if plan.method == Method::Trash && error.kind() == io::ErrorKind::Unsupported =>
        {
            Outcome::Refused(Refusal::NoTrash)
        }
        Err(error) => Outcome::Failed(error.to_string()),
    }
}

/// Deletes the parts of an item one by one, then the item with all that is left in it.
fn delete_in_parts(
    item: &PlanItem,
    ctx: &SafetyContext,
    remover: &dyn Remover,
    on_progress: &mut dyn FnMut(Progress),
) -> io::Result<()> {
    let refused = |refusal: Refusal| io::Error::other(refusal.to_string());
    let mut gone = 0u64;
    for part in &item.parts {
        match ctx.check_part(&item.path, &part.path) {
            Ok(()) => {}
            Err(Refusal::Missing) => continue,
            // Left to the single call below, which never follows a link inside the item.
            Err(Refusal::SharedFolder | Refusal::EscapesViaSymlink) => break,
            Err(refusal) => return Err(refused(refusal)),
        }
        // A part that is no longer a folder is also left to the call below.
        if !part.path.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
            continue;
        }
        remover.delete_permanently(&part.path)?;
        gone = gone.saturating_add(part.size);
        on_progress(Progress::Part(gone));
    }
    // The parts can take minutes, so the check made before them is out of date.
    if !item.parts.is_empty() {
        ctx.check(&item.path).map_err(refused)?;
    }
    remover.delete_permanently(&item.path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(path: &str, size: u64) -> PlanItem {
        PlanItem {
            id: 0,
            kind: EntryKind::File,
            path: PathBuf::from(path),
            size,
            files: 1,
            parts: Vec::new(),
        }
    }

    #[test]
    fn plan_drops_nested_and_duplicates_and_sorts() {
        let plan = Plan::new(
            vec![
                item("/r/a/b/c", 5),
                item("/r/ab", 20),
                item("/r/a", 10),
                item("/r/a", 10),
                item("/r/z", 20),
            ],
            Method::Trash,
            false,
        );
        let paths: Vec<_> = plan.items.iter().map(|i| i.path.clone()).collect();
        assert_eq!(paths, ["/r/ab", "/r/z", "/r/a"].map(PathBuf::from));
        assert_eq!(plan.total_size(), 50);
        assert_eq!(plan.total_files(), 3);
    }

    #[test]
    fn names_that_need_the_verbatim_prefix() {
        let needs = |p: &str| changes_without_verbatim(Path::new(p));
        for path in [
            r"\\?\C:\a\trailing.",
            r"C:\a \b",
            r"C:\a\con",
            r"C:\Nul.txt",
            r"C:\x\COM1\y",
            "/x/lpt9.log",
        ] {
            assert!(needs(path), "{path}");
        }
        for path in [
            r"\\?\C:\a\b.txt",
            r"C:\console",
            r"C:\COM0",
            r"C:\com10",
            "/a/.config",
        ] {
            assert!(!needs(path), "{path}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn trash_is_only_used_on_its_own_volume() {
        assert!(same_volume(1, 1).is_ok());
        let error = same_volume(1, 2).unwrap_err().to_string();
        assert!(error.starts_with("no safe Trash on this volume"), "{error}");

        let tmp = tempfile::tempdir().unwrap();
        let missing_data = tmp.path().join("fake/share");
        assert!(check_trash_volume(&tmp.path().join("item"), Some(&missing_data)).is_ok());
    }

    #[test]
    fn a_changed_kind_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = SafetyContext::new(tmp.path(), None).unwrap();
        let path = ctx.root().join("was_a_file");
        std::fs::create_dir(&path).unwrap();
        let item = PlanItem {
            id: 7,
            kind: EntryKind::File,
            path: path.clone(),
            size: 1,
            files: 1,
            parts: Vec::new(),
        };
        let plan = Plan::new(vec![item], Method::Permanent, false);
        let report = execute(&plan, &ctx, &SystemRemover, &mut |_| {});
        assert_eq!(report.results[0].item.id, 7);
        assert_eq!(
            report.results[0].outcome,
            Outcome::Refused(Refusal::Changed)
        );
        assert!(path.is_dir());
    }

    struct Failing;

    impl Remover for Failing {
        fn trash(&self, _: &Path) -> io::Result<()> {
            Err(io::Error::other("no trash here"))
        }
        fn delete_permanently(&self, _: &Path) -> io::Result<()> {
            Err(io::Error::other("no delete here"))
        }
    }

    struct NoTrashHere;

    impl Remover for NoTrashHere {
        fn trash(&self, _: &Path) -> io::Result<()> {
            Err(io::Error::new(io::ErrorKind::Unsupported, "no"))
        }
        fn delete_permanently(&self, path: &Path) -> io::Result<()> {
            panic!("delete called for {}", path.display())
        }
    }

    #[test]
    fn an_unsupported_trash_is_a_refusal() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = SafetyContext::new(tmp.path(), None).unwrap();
        let path = ctx.root().join("one");
        std::fs::write(&path, b"x").unwrap();
        let item = PlanItem {
            id: 0,
            kind: EntryKind::File,
            path: path.clone(),
            size: 1,
            files: 1,
            parts: Vec::new(),
        };
        let plan = Plan::new(vec![item], Method::Trash, false);
        let report = execute(&plan, &ctx, &NoTrashHere, &mut |_| {});
        assert_eq!(
            report.results[0].outcome,
            Outcome::Refused(Refusal::NoTrash)
        );
        assert!(path.exists());
    }

    #[test]
    fn mount_points_come_from_the_mount_table() {
        let table = "22 1 8:1 / / rw - ext4 /dev/sda1 rw\n\
                     40 22 8:1 /data /home/sam/data rw shared:1 - ext4 /dev/sda1 rw\n\
                     41 22 0:5 / /mnt/my\\040disk rw - tmpfs tmpfs rw\n";
        let mount = |path: &str| mount_point_of(table, Path::new(path));
        assert_eq!(mount("/home/sam/x"), Some(PathBuf::from("/")));
        assert_eq!(
            mount("/home/sam/data/x"),
            Some(PathBuf::from("/home/sam/data"))
        );
        assert_eq!(mount("/home/sam/database"), Some(PathBuf::from("/")));
        assert_eq!(mount("/mnt/my disk/a"), Some(PathBuf::from("/mnt/my disk")));
        assert_eq!(mount_point_of("", Path::new("/a")), None);
    }

    #[test]
    fn a_failure_does_not_stop_the_rest() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = SafetyContext::new(tmp.path(), None).unwrap();
        let items = ["one", "two"].map(|name| {
            let path = ctx.root().join(name);
            std::fs::write(&path, b"x").unwrap();
            PlanItem {
                id: 0,
                kind: EntryKind::File,
                path,
                size: 1,
                files: 1,
                parts: Vec::new(),
            }
        });
        let plan = Plan::new(items.to_vec(), Method::Trash, false);
        let mut finished = 0;
        let report = execute(&plan, &ctx, &Failing, &mut |progress| {
            if matches!(progress, Progress::Item(_)) {
                finished += 1;
            }
        });
        assert_eq!(finished, 2);
        assert_eq!(report.failed_count(), 2);
        assert_eq!(report.freed_bytes(), 0);
        assert_eq!(
            report.results[0].outcome,
            Outcome::Failed("no trash here".into())
        );
    }
}
