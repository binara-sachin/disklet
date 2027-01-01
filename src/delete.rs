//! Removes the items of a [`Plan`], each one only after [`SafetyContext::check`] passes.

use std::io;
use std::path::{Path, PathBuf};

use crate::safety::{Refusal, SafetyContext};

/// How items are removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    /// Move to the system trash.
    Trash,
    /// Delete for good.
    Permanent,
}

/// One file, folder or link to remove.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanItem {
    /// Path under the canonical scan root.
    pub path: PathBuf,
    /// Size in bytes.
    pub size: u64,
    /// Number of files covered.
    pub files: u64,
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
    /// Moves `path` to the trash.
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
        let path = &strip_verbatim(path.to_path_buf());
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

/// Turns `\\?\C:\...` into `C:\...`, which the Windows trash understands.
#[cfg_attr(not(windows), allow(dead_code))]
fn strip_verbatim(path: PathBuf) -> PathBuf {
    if let Some(rest) = path.to_str().and_then(|p| p.strip_prefix(r"\\?\")) {
        if matches!(rest.as_bytes(), [drive, b':', b'\\', ..] if drive.is_ascii_alphabetic()) {
            return PathBuf::from(rest);
        }
    }
    path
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
        self.results.len() - self.removed_count()
    }
}

/// Runs the plan, calling `on_progress(done_so_far, result)` after each item.
pub fn execute(
    plan: &Plan,
    ctx: &SafetyContext,
    remover: &dyn Remover,
    on_progress: &mut dyn FnMut(usize, &ItemResult),
) -> Report {
    let mut results = Vec::with_capacity(plan.items.len());
    for item in &plan.items {
        let result = ItemResult {
            item: item.clone(),
            outcome: remove_one(&item.path, plan, ctx, remover),
        };
        on_progress(results.len() + 1, &result);
        results.push(result);
    }
    Report {
        results,
        method: plan.method,
        dry_run: plan.dry_run,
    }
}

/// The only place a [`Remover`] is called.
fn remove_one(path: &Path, plan: &Plan, ctx: &SafetyContext, remover: &dyn Remover) -> Outcome {
    if let Err(refusal) = ctx.check(path) {
        return Outcome::Refused(refusal);
    }
    if plan.dry_run {
        return Outcome::WouldRemove;
    }
    let removed = match plan.method {
        Method::Trash => remover.trash(path),
        Method::Permanent => remover.delete_permanently(path),
    };
    match removed {
        Ok(()) => Outcome::Removed,
        Err(error) => Outcome::Failed(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(path: &str, size: u64) -> PlanItem {
        PlanItem {
            path: PathBuf::from(path),
            size,
            files: 1,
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
    fn verbatim_prefix_is_stripped_only_from_drive_paths() {
        let strip = |p: &str| strip_verbatim(PathBuf::from(p));
        assert_eq!(strip(r"\\?\C:\a\b"), PathBuf::from(r"C:\a\b"));
        for kept in [r"\\?\UNC\server\share\a", r"\\?\Volume{1}\a", r"C:\a", "/a"] {
            assert_eq!(strip(kept), PathBuf::from(kept));
        }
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

    #[test]
    fn a_failure_does_not_stop_the_rest() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = SafetyContext::new(tmp.path(), None).unwrap();
        let items = ["one", "two"].map(|name| {
            let path = ctx.root().join(name);
            std::fs::write(&path, b"x").unwrap();
            PlanItem {
                path,
                size: 1,
                files: 1,
            }
        });
        let plan = Plan::new(items.to_vec(), Method::Trash, false);
        let mut progress = Vec::new();
        let report = execute(&plan, &ctx, &Failing, &mut |done, _| progress.push(done));
        assert_eq!(progress, [1, 2]);
        assert_eq!(report.failed_count(), 2);
        assert_eq!(report.freed_bytes(), 0);
        assert_eq!(
            report.results[0].outcome,
            Outcome::Failed("no trash here".into())
        );
    }
}
