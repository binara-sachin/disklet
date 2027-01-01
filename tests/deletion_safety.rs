// Some helpers are only used by tests that need Unix permissions or links.
#![cfg_attr(not(unix), allow(unused_imports, dead_code))]

//! End-to-end deletion-safety tests. Every test works only on its own temporary fixture.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use disklet::delete::{execute, Method, Outcome, Plan, PlanItem, Remover, Report, SystemRemover};
use disklet::safety::{Refusal, SafetyContext};
use disklet::scan::EntryKind;
use tempfile::TempDir;

fn fixture() -> (TempDir, SafetyContext) {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = SafetyContext::new(tmp.path(), None).unwrap();
    (tmp, ctx)
}

fn write(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, b"data").unwrap();
}

fn item(path: PathBuf) -> PlanItem {
    let kind = match path.symlink_metadata().map(|m| m.file_type()) {
        Ok(t) if t.is_symlink() => EntryKind::Symlink,
        Ok(t) if t.is_dir() => EntryKind::Dir,
        _ => EntryKind::File,
    };
    PlanItem {
        id: 0,
        kind,
        path,
        size: 4,
        files: 1,
    }
}

fn run(
    ctx: &SafetyContext,
    paths: Vec<PathBuf>,
    method: Method,
    dry_run: bool,
    remover: &dyn Remover,
) -> Report {
    let plan = Plan::new(paths.into_iter().map(item).collect(), method, dry_run);
    execute(&plan, ctx, remover, &mut |_| {})
}

fn outcome<'a>(report: &'a Report, path: &Path) -> &'a Outcome {
    &report
        .results
        .iter()
        .find(|r| r.item.path == path)
        .unwrap()
        .outcome
}

struct Panicking;

impl Remover for Panicking {
    fn trash(&self, path: &Path) -> io::Result<()> {
        panic!("trash called for {}", path.display());
    }
    fn delete_permanently(&self, path: &Path) -> io::Result<()> {
        panic!("delete called for {}", path.display());
    }
}

#[derive(Default)]
struct Recording(Mutex<Vec<(Method, PathBuf)>>);

impl Remover for Recording {
    fn trash(&self, path: &Path) -> io::Result<()> {
        self.0.lock().unwrap().push((Method::Trash, path.into()));
        Ok(())
    }
    fn delete_permanently(&self, path: &Path) -> io::Result<()> {
        self.0
            .lock()
            .unwrap()
            .push((Method::Permanent, path.into()));
        Ok(())
    }
}

#[test]
fn dry_run_never_calls_the_remover() {
    let (_tmp, ctx) = fixture();
    let paths = [ctx.root().join("a.txt"), ctx.root().join("dir/b.txt")];
    paths.iter().for_each(|p| write(p));

    for method in [Method::Trash, Method::Permanent] {
        let report = run(&ctx, paths.to_vec(), method, true, &Panicking);
        assert!(report
            .results
            .iter()
            .all(|r| r.outcome == Outcome::WouldRemove));
        assert_eq!(report.removed_count(), 2);
        assert_eq!(report.freed_bytes(), 8);
        assert!(paths.iter().all(|p| p.exists()));
    }
}

#[test]
fn each_method_calls_only_its_own_remover_once_per_item() {
    let (_tmp, ctx) = fixture();
    let paths = [ctx.root().join("a"), ctx.root().join("b")];
    paths.iter().for_each(|p| write(p));

    for method in [Method::Trash, Method::Permanent] {
        let remover = Recording::default();
        run(&ctx, paths.to_vec(), method, false, &remover);
        let calls = remover.0.into_inner().unwrap();
        assert_eq!(calls, paths.clone().map(|p| (method, p)));
    }
}

#[test]
fn permanent_delete_of_a_nested_folder() {
    let (_tmp, ctx) = fixture();
    let dir = ctx.root().join("project/target");
    write(&dir.join("debug/deps/x"));
    write(&dir.join("y"));
    let plan = Plan::new(vec![item(dir.clone())], Method::Permanent, false);

    let report = execute(&plan, &ctx, &SystemRemover, &mut |_| {});

    assert!(!dir.exists());
    assert!(ctx.root().join("project").exists());
    assert_eq!(report.freed_bytes(), plan.total_size());
    assert_eq!(report.removed_count(), plan.items.len());
    assert_eq!(report.failed_count(), 0);
}

#[test]
fn bad_items_are_refused_and_the_good_one_is_removed() {
    let (_tmp, ctx) = fixture();
    let other = tempfile::tempdir().unwrap();
    let valid = ctx.root().join("valid");
    let outside = other.path().canonicalize().unwrap().join("outside");
    let missing = ctx.root().join("missing");
    write(&valid);
    write(&outside);

    let report = run(
        &ctx,
        vec![valid.clone(), outside.clone(), missing.clone()],
        Method::Permanent,
        false,
        &SystemRemover,
    );

    assert_eq!(outcome(&report, &valid), &Outcome::Removed);
    assert_eq!(
        outcome(&report, &outside),
        &Outcome::Refused(Refusal::OutsideRoot)
    );
    assert_eq!(
        outcome(&report, &missing),
        &Outcome::Refused(Refusal::Missing)
    );
    assert_eq!(report.failed_count(), 2);
    assert!(!valid.exists());
    assert!(outside.exists());
}

#[test]
fn protected_items_inside_the_root_survive() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let ctx = SafetyContext::new(tmp.path(), {
        fs::create_dir(&home).unwrap();
        Some(home)
    })
    .unwrap();
    let home = ctx.root().join("home");
    let key = home.join("Library/Preferences/app.plist");
    let documents = home.join("Documents");
    let old = documents.join("old.txt");
    write(&key);
    write(&old);

    // `old.txt` lies inside `Documents`, so it needs a plan of its own.
    let report = run(
        &ctx,
        vec![key.clone(), documents.clone()],
        Method::Permanent,
        false,
        &SystemRemover,
    );
    for path in [&key, &documents] {
        assert!(matches!(
            outcome(&report, path),
            Outcome::Refused(Refusal::Protected(_))
        ));
        assert!(path.exists());
    }
    assert!(old.exists());

    let report = run(
        &ctx,
        vec![old.clone()],
        Method::Permanent,
        false,
        &SystemRemover,
    );
    assert_eq!(outcome(&report, &old), &Outcome::Removed);
    assert!(!old.exists());
    assert!(documents.exists());
}

#[cfg(unix)]
mod symlinks {
    use super::*;
    use std::os::unix::fs::symlink;

    /// An outside folder holding one file.
    fn outside() -> (TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().canonicalize().unwrap().join("file.txt");
        write(&file);
        (tmp, file)
    }

    #[test]
    fn item_reached_through_a_link_out_of_the_root_is_refused() {
        let (_tmp, ctx) = fixture();
        let (_other, file) = outside();
        let link = ctx.root().join("link");
        symlink(file.parent().unwrap(), &link).unwrap();
        let through = link.join("file.txt");

        assert_eq!(ctx.check(&through), Err(Refusal::EscapesViaSymlink));
        let report = run(
            &ctx,
            vec![through.clone()],
            Method::Permanent,
            false,
            &SystemRemover,
        );
        assert_eq!(
            outcome(&report, &through),
            &Outcome::Refused(Refusal::EscapesViaSymlink)
        );
        assert!(file.exists());
    }

    #[test]
    fn a_link_with_a_trailing_slash_is_refused() {
        let (_tmp, ctx) = fixture();
        let (_other, file) = outside();
        let link = ctx.root().join("link");
        symlink(file.parent().unwrap(), &link).unwrap();
        let slashed = PathBuf::from(format!("{}/", link.display()));

        let report = run(
            &ctx,
            vec![slashed],
            Method::Permanent,
            false,
            &SystemRemover,
        );
        assert_eq!(
            report.results[0].outcome,
            Outcome::Refused(Refusal::ParentTraversal)
        );
        assert!(file.exists());
    }

    #[test]
    fn deleting_a_link_keeps_its_target() {
        let (_tmp, ctx) = fixture();
        let (_other, file) = outside();
        let link = ctx.root().join("link");
        symlink(file.parent().unwrap(), &link).unwrap();

        let report = run(
            &ctx,
            vec![link.clone()],
            Method::Permanent,
            false,
            &SystemRemover,
        );
        assert_eq!(outcome(&report, &link), &Outcome::Removed);
        assert!(link.symlink_metadata().is_err());
        assert!(file.exists());
    }

    #[test]
    fn deleting_a_folder_with_a_link_inside_keeps_the_target() {
        let (_tmp, ctx) = fixture();
        let (_other, file) = outside();
        let dir = ctx.root().join("dir");
        write(&dir.join("own.txt"));
        symlink(file.parent().unwrap(), dir.join("to_dir")).unwrap();
        symlink(&file, dir.join("to_file")).unwrap();

        let report = run(
            &ctx,
            vec![dir.clone()],
            Method::Permanent,
            false,
            &SystemRemover,
        );
        assert_eq!(outcome(&report, &dir), &Outcome::Removed);
        assert!(!dir.exists());
        assert!(file.exists());
    }

    #[test]
    fn a_link_to_a_protected_folder_does_not_unlock_its_contents() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let home = root.join("home");
        let key = home.join("Library/Preferences/app.plist");
        write(&key);
        symlink(home.join("Library/Preferences"), root.join("alias")).unwrap();
        let ctx = SafetyContext::new(&root, Some(home)).unwrap();

        assert!(matches!(
            ctx.check(&root.join("alias/app.plist")),
            Err(Refusal::Protected(_))
        ));
    }
}

/// Puts a real file in the user's Trash, so it only runs when explicitly requested.
#[test]
fn real_trash_moves_the_file_away() {
    if std::env::var("DISKLET_TEST_REAL_TRASH").as_deref() != Ok("1") {
        return;
    }
    let (_tmp, ctx) = fixture();
    let path = ctx.root().join("disklet-trash-test.txt");
    write(&path);

    let report = run(
        &ctx,
        vec![path.clone()],
        Method::Trash,
        false,
        &SystemRemover,
    );

    assert_eq!(outcome(&report, &path), &Outcome::Removed);
    assert!(!path.exists());
}
