// Some helpers are only used by tests that need Unix permissions or links.
#![cfg_attr(not(unix), allow(unused_imports, dead_code))]

//! Drives the terminal interface against fixtures in temporary directories.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use disklet::app::{App, AppConfig};
use disklet::classify::ClassifyConfig;
use disklet::delete::{Remover, SystemRemover};
use disklet::fmt::human_size;
use disklet::scan::ScanOptions;
use disklet::ui;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Terminal;
use tempfile::TempDir;

/// A fake home inside a temporary directory; the home is also the scan root.
struct Fixture {
    dir: TempDir,
    home: PathBuf,
}

impl Fixture {
    fn new() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        std::fs::create_dir(&home).unwrap();
        let home = home.canonicalize().unwrap();
        Fixture { dir, home }
    }

    /// Writes `len` bytes of `fill` to a path below the home.
    fn file(&self, path: &str, len: usize, fill: u8) {
        let path = self.home.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, vec![fill; len]).unwrap();
    }

    /// A home with a project, some folders and a protected preferences file.
    fn standard() -> Fixture {
        let f = Fixture::new();
        f.file("project/package.json", 20, 1);
        f.file("project/node_modules/pkg/index.js", 60_000, 2);
        f.file("media/clip.bin", 300_000, 3);
        f.file("media/small.bin", 5_000, 4);
        f.file("Documents/notes.txt", 10_000, 5);
        f.file("Library/Preferences/app.plist", 100, 6);
        f
    }

    fn app(&self, remover: Arc<dyn Remover>) -> App {
        App::new(AppConfig {
            root: self.home.clone(),
            home: Some(self.home.clone()),
            classify: ClassifyConfig {
                large_file_min: 100_000,
                home: Some(self.home.clone()),
                ..ClassifyConfig::default()
            },
            scan: ScanOptions::default(),
            dry_run: false,
            allow_shared_folders: false,
            remover,
        })
        .unwrap()
    }

    /// An app that has finished scanning and refuses to remove anything.
    fn scanned(&self) -> App {
        let mut app = self.app(Arc::new(Untouchable));
        settle(&mut app);
        app
    }
}

/// A remover that must never be called.
struct Untouchable;

impl Remover for Untouchable {
    fn trash(&self, path: &Path) -> io::Result<()> {
        panic!("trash called for {}", path.display())
    }
    fn delete_permanently(&self, path: &Path) -> io::Result<()> {
        panic!("delete called for {}", path.display())
    }
}

#[derive(Default)]
struct Recording {
    trashed: Mutex<Vec<PathBuf>>,
    deleted: Mutex<Vec<PathBuf>>,
}

impl Remover for Recording {
    fn trash(&self, path: &Path) -> io::Result<()> {
        self.trashed.lock().unwrap().push(path.to_path_buf());
        Ok(())
    }
    fn delete_permanently(&self, path: &Path) -> io::Result<()> {
        self.deleted.lock().unwrap().push(path.to_path_buf());
        Ok(())
    }
}

fn settle(app: &mut App) {
    let start = Instant::now();
    loop {
        app.pump(Duration::from_millis(20));
        if !app.is_busy() {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(30), "stayed busy");
        std::thread::sleep(Duration::from_millis(1));
    }
    app.pump(Duration::from_millis(20));
}

fn press(app: &mut App, code: KeyCode) {
    app.on_key(KeyEvent::new(code, KeyModifiers::NONE));
}

fn key(app: &mut App, c: char) {
    press(app, KeyCode::Char(c));
}

fn screen_at(app: &mut App, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| ui::draw(frame, app)).unwrap();
    ui::buffer_to_text(terminal.backend().buffer())
}

fn screen(app: &mut App) -> String {
    screen_at(app, 100, 30)
}

/// The second header line, which ends its breadcrumb with the cursor row.
fn crumbs(app: &mut App) -> String {
    screen(app).lines().nth(1).unwrap().to_string()
}

fn status(app: &mut App) -> String {
    screen(app).lines().nth(27).unwrap().to_string()
}

/// Moves the cursor to the row called `name`.
fn select(app: &mut App, name: &str) {
    let wanted = format!("▸ {name} ");
    key(app, 'g');
    for _ in 0..50 {
        let line = format!("{} ", crumbs(app));
        if line.contains(&wanted) {
            return;
        }
        key(app, 'j');
    }
    panic!("no row {name}:\n{}", screen(app));
}

#[track_caller]
fn assert_has(text: &str, part: &str) {
    assert!(text.contains(part), "missing {part:?} in:\n{text}");
}

#[test]
fn overview_lists_views_and_sorted_children() {
    let f = Fixture::standard();
    let mut app = f.scanned();
    let text = screen(&mut app);
    for view in [
        "1 Folders",
        "2 Large files",
        "3 Caches",
        "4 Build artifacts",
        "5 Old downloads",
        "6 Duplicates",
        "7 Marked",
    ] {
        assert_has(&text, view);
    }
    assert_has(&text, "kB");
    assert_has(&text, "none");
    let at = |name: &str| text.find(&format!("[ ] {name} ")).expect(name);
    assert!(at("media") < at("project"), "{text}");
    assert_has(&text, "space mark  x review  / filter");
    assert_has(&text, "? help  q quit");
}

#[test]
fn narrow_and_too_small_layouts() {
    let f = Fixture::standard();
    let mut app = f.scanned();
    let text = screen_at(&mut app, 80, 24);
    assert_has(&text, "[1 Folders");
    assert_has(&text, "2 Large  3 Caches  4 Build");
    assert!(!text.contains("┌─ View"), "{text}");
    assert!(text.lines().all(|l| l.chars().count() <= 80), "{text}");
    let text = screen_at(&mut app, 60, 20);
    assert_has(&text, "Disklet needs at least 80 × 24");
    assert_has(&text, "(now 60 × 20)");
    assert!(!text.contains("Folders"), "{text}");
}

#[test]
fn navigation_and_sorting_keep_the_place() {
    let f = Fixture::standard();
    let mut app = f.scanned();
    select(&mut app, "media");
    press(&mut app, KeyCode::Right);
    assert_has(&crumbs(&mut app), "~ ▸ media ▸ clip.bin");
    press(&mut app, KeyCode::Left);
    assert_has(&crumbs(&mut app), "~ ▸ media");
    press(&mut app, KeyCode::Left);
    assert_has(&crumbs(&mut app), "~ ▸ media");

    select(&mut app, "project");
    key(&mut app, 's');
    let line = crumbs(&mut app);
    assert_has(&line, "~ ▸ project");
    assert_has(&line, "sorted by name");
    key(&mut app, 's');
    let line = crumbs(&mut app);
    assert_has(&line, "~ ▸ project");
    assert_has(&line, "sorted by last used");
}

#[test]
fn build_artifacts_can_be_marked() {
    let f = Fixture::standard();
    let mut app = f.scanned();
    key(&mut app, '4');
    // Wide enough for the whole label.
    assert_has(&screen_at(&mut app, 120, 30), "[ ] project/node_modules");
    key(&mut app, ' ');
    let line = status(&mut app);
    assert_has(&line, "Marked 1 item ");
    assert_has(&line, "kB will be freed");
    key(&mut app, '7');
    let text = screen_at(&mut app, 120, 30);
    assert_has(&text, "[x] project/node_modules");
    assert_has(&text, "7 Marked  1");
    key(&mut app, ' ');
    assert_has(&status(&mut app), "Nothing marked.");
}

#[test]
fn marks_absorb_and_are_inherited() {
    let f = Fixture::standard();
    let mut app = f.scanned();
    select(&mut app, "media");
    press(&mut app, KeyCode::Right);
    select(&mut app, "clip.bin");
    key(&mut app, ' ');
    press(&mut app, KeyCode::Left);
    select(&mut app, "media");
    key(&mut app, ' ');
    assert_has(&status(&mut app), "Marked 1 item ");
    select(&mut app, "media");
    press(&mut app, KeyCode::Right);
    select(&mut app, "small.bin");
    key(&mut app, ' ');
    assert_has(&status(&mut app), "Already marked as part of media");
    assert_has(&screen(&mut app), "[x] small.bin");
    key(&mut app, 'u');
    assert_has(&status(&mut app), "Unmarked 1 item");
}

#[test]
fn protected_rows_cannot_be_marked() {
    let f = Fixture::standard();
    let mut app = f.scanned();
    select(&mut app, "Documents");
    let text = screen(&mut app);
    assert_has(&text, " -  Documents");
    assert_has(&text, "Protected: a standard folder in");
    key(&mut app, ' ');
    assert_has(
        &status(&mut app),
        "Can't mark Documents: it is a standard folder in your home. Open it to mark items inside.",
    );

    select(&mut app, "Library");
    press(&mut app, KeyCode::Right);
    select(&mut app, "Preferences");
    press(&mut app, KeyCode::Right);
    assert_has(&screen(&mut app), " -  app.plist");
    key(&mut app, ' ');
    assert_has(
        &status(&mut app),
        "Can't mark app.plist: it is application settings.",
    );
    key(&mut app, 'x');
    assert_has(&status(&mut app), "Nothing marked.");
}

#[test]
fn dry_run_removes_nothing() {
    let f = Fixture::standard();
    let mut app = f.scanned();
    key(&mut app, 'n');
    assert_has(screen(&mut app).lines().next().unwrap(), "DRY RUN");
    select(&mut app, "media");
    key(&mut app, ' ');
    key(&mut app, 'x');
    let text = screen(&mut app);
    assert_has(&text, "Would remove 1 item (Move to Trash)");
    assert_has(&text, "would be freed");
    press(&mut app, KeyCode::Enter);
    settle(&mut app);
    let text = screen(&mut app);
    assert_has(&text, "Dry run: 1 item would be moved to the Trash");
    assert_has(&text, "Nothing was removed.");
    press(&mut app, KeyCode::Enter);
    assert!(f.home.join("media/clip.bin").exists());
    assert_has(&status(&mut app), "Marked 1 item ");
}

#[test]
fn permanent_delete_needs_the_word() {
    let f = Fixture::standard();
    let mut app = f.app(Arc::new(SystemRemover));
    settle(&mut app);
    let tree = app.tree();
    let total = tree.node(tree.root()).size;
    let media = tree
        .node(tree.root())
        .children
        .iter()
        .map(|&id| tree.node(id))
        .find(|n| &*n.name == "media")
        .unwrap()
        .size;

    select(&mut app, "media");
    key(&mut app, ' ');
    key(&mut app, 'x');
    key(&mut app, 'D');
    assert_has(&screen(&mut app), "Delete 1 item permanently");
    key(&mut app, 'n');
    key(&mut app, 'd');
    key(&mut app, 'x');
    key(&mut app, 'e');
    press(&mut app, KeyCode::Enter);
    assert!(!app.is_busy());
    let text = screen(&mut app);
    assert_has(&text, "to confirm:  de_");
    assert_has(&text, "Dry run is off.");
    assert!(f.home.join("media").exists());
    for c in "lete".chars() {
        key(&mut app, c);
    }
    press(&mut app, KeyCode::Enter);
    settle(&mut app);
    assert_has(&screen(&mut app), "Deleted 1 item permanently");
    press(&mut app, KeyCode::Esc);
    assert!(!f.home.join("media").exists());
    assert!(f.home.join("project/node_modules").exists());
    let tree = app.tree();
    assert_eq!(tree.node(tree.root()).size, total - media);
    assert_has(&status(&mut app), "Nothing marked.");
    assert_has(&screen(&mut app), &human_size(total - media));
}

#[test]
fn trash_mode_calls_trash_once_per_item() {
    let f = Fixture::standard();
    let remover = Arc::new(Recording::default());
    let mut app = f.app(remover.clone());
    settle(&mut app);
    for name in ["media", "project"] {
        select(&mut app, name);
        key(&mut app, ' ');
    }
    key(&mut app, 'x');
    assert_has(&screen(&mut app), "Move 2 items to Trash");
    press(&mut app, KeyCode::Enter);
    settle(&mut app);
    assert_has(&screen(&mut app), "Moved 2 items to the Trash");
    let mut trashed = remover.trashed.lock().unwrap().clone();
    trashed.sort();
    assert_eq!(trashed, [f.home.join("media"), f.home.join("project")]);
    assert!(remover.deleted.lock().unwrap().is_empty());
}

#[test]
fn escape_cancels_the_review() {
    let f = Fixture::standard();
    let mut app = f.scanned();
    select(&mut app, "media");
    key(&mut app, ' ');
    for permanent in [false, true] {
        key(&mut app, 'x');
        if permanent {
            key(&mut app, 'D');
        }
        press(&mut app, KeyCode::Esc);
        let text = screen(&mut app);
        for gone in ["to confirm", "1 item to Trash", "1 item permanently"] {
            assert!(!text.contains(gone), "{gone}:\n{text}");
        }
        assert_has(&status(&mut app), "Marked 1 item ");
    }
    assert!(f.home.join("media/clip.bin").exists());
}

#[test]
fn unfinished_marks_cannot_be_confirmed() {
    let f = Fixture::new();
    f.file("big/inner/data.bin", 10_000, 1);
    let mut app = f.app(Arc::new(Recording::default()));
    // A zero budget applies one event: the root listing, which leaves `big` queued.
    let start = Instant::now();
    while !app.pump(Duration::ZERO) {
        assert!(start.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(1));
    }
    key(&mut app, ' ');
    key(&mut app, 'x');
    assert_has(&screen(&mut app), "Still scanning 1 of the marked items.");
    press(&mut app, KeyCode::Enter);
    key(&mut app, 'D');
    let text = screen(&mut app);
    assert_has(&text, "Move 1 item to Trash");
    assert!(!text.contains("to confirm"), "{text}");
    settle(&mut app);
    assert!(!screen(&mut app).contains("Still scanning"));
}

#[test]
fn duplicates_are_grouped_and_copies_listed() {
    let f = Fixture::new();
    for path in ["a/copy.bin", "b/copy.bin", "c/copy.bin"] {
        f.file(path, 20_000, 7);
    }
    f.file("d/other.bin", 20_000, 8);
    let mut app = f.scanned();
    app.set_duplicate_min_size(1);
    key(&mut app, '6');
    settle(&mut app);
    let text = screen(&mut app);
    assert_has(&text, "copy.bin  ×3");
    // No copy is marked, so the group has no box.
    assert!(!text.contains("[ ] copy.bin"), "{text}");
    assert!(!text.contains("other.bin  ×"), "{text}");
    key(&mut app, ' ');
    assert_has(
        &status(&mut app),
        "Open the group and choose which copies to remove",
    );
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Up);
    assert_has(
        &status(&mut app),
        "Open a group and choose which copies to remove",
    );
    press(&mut app, KeyCode::Right);
    let text = screen(&mut app);
    // Each copy is labelled with the folder it is in.
    for dir in ["a", "b", "c"] {
        assert_has(&text, &format!("[ ] {dir} "));
    }
    for _ in 0..3 {
        key(&mut app, ' ');
    }
    assert_has(
        &status(&mut app),
        "All copies of copy.bin are marked; none will be kept.",
    );
}

#[test]
fn filter_narrows_and_escape_restores() {
    let f = Fixture::standard();
    let mut app = f.scanned();
    key(&mut app, '/');
    for c in "MED".chars() {
        key(&mut app, c);
    }
    let text = screen(&mut app);
    assert_has(&text, "filter: MED_");
    assert_has(&text, "[ ] media");
    assert!(!text.contains("[ ] project"), "{text}");
    press(&mut app, KeyCode::Enter);
    assert!(!screen(&mut app).contains("[ ] project"));
    press(&mut app, KeyCode::Esc);
    let text = screen(&mut app);
    assert_has(&text, "[ ] project");
    assert!(!text.contains("filter:"), "{text}");
}

#[test]
fn help_opens_and_closes() {
    let f = Fixture::standard();
    let mut app = f.scanned();
    for close in [KeyCode::Char('?'), KeyCode::Esc] {
        key(&mut app, '?');
        let text = screen(&mut app);
        assert_has(&text, "┠─ Help ");
        assert_has(&text, "Rescan everything / this folder");
        press(&mut app, close);
        assert!(!screen(&mut app).contains("┠─ Help "));
    }
    assert!(!app.should_quit());
    key(&mut app, '?');
    key(&mut app, 'q');
    assert!(app.should_quit());
}

#[cfg(unix)]
#[test]
fn symlinks_are_listed_but_never_followed() {
    let f = Fixture::standard();
    let outside = f.dir.path().join("outside");
    std::fs::create_dir(&outside).unwrap();
    std::fs::write(outside.join("keep.txt"), "keep").unwrap();
    std::os::unix::fs::symlink(&outside, f.home.join("shortcut")).unwrap();
    let mut app = f.app(Arc::new(SystemRemover));
    settle(&mut app);
    select(&mut app, "shortcut");
    press(&mut app, KeyCode::Right);
    assert_has(&crumbs(&mut app), "~ ▸ shortcut");
    assert!(!screen(&mut app).contains("keep.txt"));
    key(&mut app, ' ');
    // The cursor may have moved on; the review lists exactly what was marked.
    key(&mut app, 'x');
    assert_has(&screen(&mut app), "~/shortcut");
    key(&mut app, 'D');
    for c in "delete".chars() {
        key(&mut app, c);
    }
    press(&mut app, KeyCode::Enter);
    settle(&mut app);
    assert_has(&screen(&mut app), "Deleted 1 item permanently");
    assert!(f.home.join("shortcut").symlink_metadata().is_err());
    assert_eq!(
        std::fs::read_to_string(outside.join("keep.txt")).unwrap(),
        "keep"
    );
}

/// Makes a folder unreadable until dropped.
#[cfg(unix)]
struct Sealed(PathBuf);

#[cfg(unix)]
impl Sealed {
    /// `None` if the folder can be read anyway, e.g. when running as root.
    fn new(path: PathBuf) -> Option<Sealed> {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
        let sealed = Sealed(path);
        std::fs::read_dir(&sealed.0).is_err().then_some(sealed)
    }
}

#[cfg(unix)]
impl Drop for Sealed {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
    }
}

#[cfg(unix)]
#[test]
fn unreadable_folders_and_their_parents_cannot_be_marked() {
    let f = Fixture::new();
    f.file("top/sealed/data.bin", 10_000, 1);
    let Some(_sealed) = Sealed::new(f.home.join("top/sealed")) else {
        return;
    };
    let mut app = f.scanned();
    key(&mut app, ' ');
    assert_has(
        &status(&mut app),
        "Can't mark top: it contains a folder that could not be scanned",
    );
    assert_has(&screen(&mut app), " -  top");
    press(&mut app, KeyCode::Right);
    assert_has(&screen(&mut app), " -  sealed");
    assert_has(
        &screen_at(&mut app, 140, 30),
        "Unreadable; contents unknown",
    );
    key(&mut app, ' ');
    assert_has(&status(&mut app), "Can't mark sealed: it could not be read");
    key(&mut app, 'x');
    assert_has(&status(&mut app), "Nothing marked.");
}

#[cfg(unix)]
#[test]
fn a_mark_is_dropped_when_the_scan_finds_unknown_contents() {
    let f = Fixture::new();
    f.file("top/sealed/data.bin", 10_000, 1);
    let Some(_sealed) = Sealed::new(f.home.join("top/sealed")) else {
        return;
    };
    let mut app = f.app(Arc::new(Untouchable));
    // A zero budget applies one event: the root listing.
    let start = Instant::now();
    while !app.pump(Duration::ZERO) {
        assert!(start.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(1));
    }
    key(&mut app, ' ');
    assert_has(&status(&mut app), "Marked 1 item ");
    settle(&mut app);
    key(&mut app, 'x');
    assert_has(
        &status(&mut app),
        "1 marked item was unmarked: its contents are not fully known",
    );
    assert!(!screen(&mut app).contains("to Trash"));
}

/// Deletes one file of the folder, or all of it, and then reports failure.
struct HalfRemover {
    everything: bool,
}

impl Remover for HalfRemover {
    fn trash(&self, path: &Path) -> io::Result<()> {
        if self.everything {
            std::fs::remove_dir_all(path)?;
        } else {
            std::fs::remove_file(path.join("clip.bin"))?;
        }
        Err(io::Error::other("stopped part-way"))
    }
    fn delete_permanently(&self, path: &Path) -> io::Result<()> {
        self.trash(path)
    }
}

#[test]
fn a_failed_removal_leaves_no_stale_rows() {
    for everything in [false, true] {
        let f = Fixture::standard();
        let mut app = f.app(Arc::new(HalfRemover { everything }));
        settle(&mut app);
        select(&mut app, "media");
        key(&mut app, ' ');
        // Open it, so that the level shown is the one being removed.
        select(&mut app, "media");
        press(&mut app, KeyCode::Right);
        key(&mut app, 'x');
        press(&mut app, KeyCode::Enter);
        settle(&mut app);
        press(&mut app, KeyCode::Esc);
        let text = screen(&mut app);
        assert!(!text.contains("clip.bin"), "{text}");
        assert_eq!(text.contains("media"), !everything, "{text}");
        assert_eq!(text.contains("small.bin"), !everything, "{text}");
        key(&mut app, 'x');
        assert_has(&status(&mut app), "Nothing marked.");
    }
}

#[test]
fn a_duplicate_changed_since_comparing_is_unmarked() {
    let f = Fixture::new();
    for path in ["a/copy.bin", "b/copy.bin"] {
        f.file(path, 20_000, 7);
    }
    let mut app = f.scanned();
    app.set_duplicate_min_size(1);
    key(&mut app, '6');
    settle(&mut app);
    press(&mut app, KeyCode::Right);
    f.file("a/copy.bin", 30_000, 9);
    select(&mut app, "a");
    key(&mut app, ' ');
    key(&mut app, 'x');
    assert_has(
        &status(&mut app),
        "copy.bin changed since it was compared and was unmarked",
    );
    assert!(!screen(&mut app).contains("to Trash"));
    assert!(f.home.join("a/copy.bin").exists());
}

fn modified(app: &mut App, c: char, modifiers: KeyModifiers) {
    app.on_key(KeyEvent::new(KeyCode::Char(c), modifiers));
}

#[test]
fn only_control_c_quits_among_modified_keys() {
    let f = Fixture::standard();
    let mut app = f.scanned();
    modified(&mut app, 'c', KeyModifiers::ALT);
    assert!(!app.should_quit());
    modified(&mut app, 'c', KeyModifiers::CONTROL);
    assert!(app.should_quit());
}

#[test]
fn rescanning_reads_the_folder_again_and_drops_marks_inside() {
    let f = Fixture::standard();
    let mut app = f.scanned();
    select(&mut app, "project");
    press(&mut app, KeyCode::Right);
    select(&mut app, "node_modules");
    key(&mut app, ' ');
    press(&mut app, KeyCode::Left);
    select(&mut app, "project");
    let before = app.tree().node(app.tree().root()).size;
    f.file("project/added.bin", 500_000, 8);
    key(&mut app, 'R');
    assert_has(
        &status(&mut app),
        "Rescanning project; 1 marked item inside it was unmarked",
    );
    assert_has(screen(&mut app).lines().next().unwrap(), "rescanning…");
    settle(&mut app);
    let total = app.tree().node(app.tree().root()).size;
    assert!(total > before);
    let header = screen(&mut app).lines().next().unwrap().to_string();
    assert_has(&header, &human_size(total));
    assert_has(&header, "scanned just now");
    key(&mut app, 'x');
    assert_has(&status(&mut app), "Nothing marked.");

    select(&mut app, "media");
    press(&mut app, KeyCode::Right);
    key(&mut app, 'R');
    assert_has(&status(&mut app), "Only folders can be rescanned");
}

#[test]
fn an_item_already_gone_leaves_the_list_and_the_count() {
    let f = Fixture::standard();
    let mut app = f.scanned();
    select(&mut app, "media");
    key(&mut app, ' ');
    key(&mut app, 'x');
    std::fs::remove_dir_all(f.home.join("media")).unwrap();
    press(&mut app, KeyCode::Enter);
    settle(&mut app);
    press(&mut app, KeyCode::Esc);
    let text = screen(&mut app);
    assert!(!text.contains("media"), "{text}");
    assert_has(&status(&mut app), "Nothing marked.");
}

/// Removes the item, then takes the removal thread down.
struct Crashing;

impl Remover for Crashing {
    fn trash(&self, path: &Path) -> io::Result<()> {
        std::fs::remove_dir_all(path)?;
        panic!("removal thread stopped on purpose");
    }
    fn delete_permanently(&self, path: &Path) -> io::Result<()> {
        self.trash(path)
    }
}

#[test]
fn a_removal_that_stops_without_a_report_leaves_no_stale_rows() {
    let f = Fixture::standard();
    let mut app = f.app(Arc::new(Crashing));
    settle(&mut app);
    select(&mut app, "media");
    key(&mut app, ' ');
    key(&mut app, 'x');
    press(&mut app, KeyCode::Enter);
    settle(&mut app);
    let text = screen(&mut app);
    assert_has(&text, "Removal stopped unexpectedly");
    assert!(!text.contains("[x] media"), "{text}");
    assert!(!text.contains("[ ] media"), "{text}");
}

/// A scanned app showing the copies of one duplicate group.
fn opened_group(f: &Fixture) -> App {
    let mut app = f.scanned();
    app.set_duplicate_min_size(1);
    key(&mut app, '6');
    settle(&mut app);
    press(&mut app, KeyCode::Right);
    app
}

#[test]
fn the_review_warns_when_no_copy_is_kept() {
    let f = Fixture::new();
    for path in ["a/copy.bin", "b/copy.bin"] {
        f.file(path, 20_000, 7);
    }
    let mut app = opened_group(&f);
    key(&mut app, ' ');
    key(&mut app, ' ');
    key(&mut app, 'x');
    let text = screen(&mut app);
    assert_has(
        &text,
        "!!  All copies of copy.bin are marked. No copy will be kept.",
    );
    assert!(!text.contains("none protected"), "{text}");
}

#[test]
fn duplicates_are_unmarked_when_the_kept_copy_changed() {
    let f = Fixture::new();
    for path in ["a/copy.bin", "b/copy.bin"] {
        f.file(path, 20_000, 7);
    }
    // Before the review opens, and between the review and confirming.
    for while_reviewing in [false, true] {
        f.file("a/copy.bin", 20_000, 7);
        f.file("b/copy.bin", 20_000, 7);
        let mut app = opened_group(&f);
        select(&mut app, "a");
        key(&mut app, ' ');
        if while_reviewing {
            key(&mut app, 'x');
            f.file("b/copy.bin", 30_000, 9);
            press(&mut app, KeyCode::Enter);
        } else {
            f.file("b/copy.bin", 30_000, 9);
            key(&mut app, 'x');
        }
        assert!(!app.is_busy());
        assert_has(
            &status(&mut app),
            "The copy of copy.bin being kept changed; its duplicates were unmarked",
        );
        assert!(!screen(&mut app).contains("to Trash"));
    }
}

#[test]
fn copies_with_different_names_show_them() {
    let f = Fixture::new();
    f.file("a/one.bin", 20_000, 7);
    f.file("b/two.bin", 20_000, 7);
    f.file("c/two.bin", 20_000, 7);
    let mut app = f.scanned();
    app.set_duplicate_min_size(1);
    key(&mut app, '6');
    settle(&mut app);
    assert_has(&screen(&mut app), "two.bin  ×3");
    press(&mut app, KeyCode::Right);
    let text = screen(&mut app);
    for label in ["a", "b", "c"] {
        assert_has(&text, &format!("[ ] {label}"));
    }
}

#[test]
fn help_keeps_keys_apart_from_descriptions() {
    let f = Fixture::standard();
    let mut app = f.scanned();
    key(&mut app, '?');
    let text = screen_at(&mut app, 80, 24);
    for row in [
        "PgUp/PgDn  Move a page",
        "↑ ↓   k j  Move in the column",
        "tab        Next view",
        "Cancel, nothing is removed",
        "-          Protected or unknown",
        "contents: can't be marked",
        "Quit, nothing is removed",
    ] {
        assert_has(&text, row);
    }
}

#[test]
fn a_kept_filter_does_not_hide_the_marked_summary() {
    let f = Fixture::standard();
    let mut app = f.scanned();
    select(&mut app, "media");
    key(&mut app, ' ');
    key(&mut app, '/');
    key(&mut app, 'm');
    press(&mut app, KeyCode::Enter);
    let line = status(&mut app);
    assert_has(&line, "Marked 1 item ");
    assert_has(&line, "filter: m (esc clears)");
}

#[test]
fn the_duplicates_view_says_how_to_start() {
    let f = Fixture::standard();
    let mut app = f.scanned();
    assert_has(&screen(&mut app), "press 6");
}

#[test]
fn the_review_list_scrolls() {
    let f = Fixture::new();
    for i in 0..30 {
        f.file(&format!("file{i:02}.bin"), 1_000 * (40 - i), 1);
    }
    let mut app = f.scanned();
    screen(&mut app);
    for _ in 0..30 {
        key(&mut app, ' ');
    }
    key(&mut app, 'x');
    let text = screen(&mut app);
    assert_has(&text, &format!("~{}file00.bin", std::path::MAIN_SEPARATOR));
    assert_has(&text, "more");
    assert_has(&text, "↑↓  scroll");
    assert!(!text.contains("above"), "{text}");
    press(&mut app, KeyCode::Down);
    let text = screen(&mut app);
    assert_has(&text, "… 2 above");
    assert!(
        !text.contains(&format!("~{}file00.bin", std::path::MAIN_SEPARATOR)),
        "{text}"
    );
    for _ in 0..40 {
        key(&mut app, 'j');
    }
    let text = screen(&mut app);
    assert_has(&text, &format!("~{}file29.bin", std::path::MAIN_SEPARATOR));
    assert!(!text.contains(" more"), "{text}");
    // Arrows still scroll while the word is typed.
    key(&mut app, 'D');
    for _ in 0..40 {
        press(&mut app, KeyCode::Up);
    }
    let text = screen(&mut app);
    assert_has(&text, &format!("~{}file00.bin", std::path::MAIN_SEPARATOR));
    assert_has(&text, "↑↓ scroll");
}

#[test]
fn items_directly_under_the_root_are_named_alone() {
    let f = Fixture::new();
    f.file("huge.bin", 200_000, 1);
    let mut app = f.scanned();
    key(&mut app, '2');
    assert_has(&screen(&mut app), "[ ] huge.bin");
    assert_has(&crumbs(&mut app), "Large files ▸ huge.bin");
    key(&mut app, ' ');
    key(&mut app, '7');
    assert_has(&screen(&mut app), "[x] huge.bin");
    assert_has(&crumbs(&mut app), "Marked ▸ huge.bin");
}

#[test]
fn a_group_row_shows_a_box_only_once_a_copy_is_marked() {
    let f = Fixture::new();
    for path in ["a/copy.bin", "b/copy.bin"] {
        f.file(path, 20_000, 7);
    }
    let mut app = opened_group(&f);
    press(&mut app, KeyCode::Left);
    let text = screen(&mut app);
    assert_has(&text, "    copy.bin  ×2");
    assert!(!text.contains("] copy.bin  ×2"), "{text}");
    press(&mut app, KeyCode::Right);
    key(&mut app, ' ');
    press(&mut app, KeyCode::Left);
    assert_has(&screen(&mut app), "[x] copy.bin  ×2");
}

#[test]
fn rescanning_unmarks_duplicates_that_must_be_compared_again() {
    let f = Fixture::new();
    for path in ["a/copy.bin", "b/copy.bin"] {
        f.file(path, 20_000, 7);
    }
    f.file("c/other.bin", 1_000, 8);
    let mut app = opened_group(&f);
    key(&mut app, ' ');
    key(&mut app, ' ');
    assert_has(&status(&mut app), "All copies of copy.bin are marked");
    key(&mut app, '1');
    select(&mut app, "c");
    key(&mut app, 'R');
    assert_has(
        &status(&mut app),
        "Rescanning c; 2 marked duplicates were unmarked because duplicates must be",
    );
    settle(&mut app);
    key(&mut app, 'x');
    assert_has(&status(&mut app), "Nothing marked.");
}

#[cfg(unix)]
#[test]
fn the_review_shows_refused_items_and_lost_copies_together() {
    use std::os::unix::fs::PermissionsExt;

    let f = Fixture::new();
    for path in ["a/copy.bin", "b/copy.bin"] {
        f.file(path, 20_000, 7);
    }
    f.file("open/item.bin", 5_000, 8);
    let open = f.home.join("open");
    let chmod =
        |mode| std::fs::set_permissions(&open, std::fs::Permissions::from_mode(mode)).unwrap();
    chmod(0o777);
    let mut app = opened_group(&f);
    key(&mut app, ' ');
    key(&mut app, ' ');
    key(&mut app, '1');
    select(&mut app, "open");
    press(&mut app, KeyCode::Right);
    key(&mut app, ' ');
    key(&mut app, 'x');
    let text = screen(&mut app);
    chmod(0o755);
    let tree = app.tree();
    // The files themselves: a folder's own size differs between filesystems.
    let copies: u64 = tree
        .node(tree.root())
        .children
        .iter()
        .map(|&id| tree.node(id))
        .filter(|node| &*node.name != "open")
        .flat_map(|node| node.children.iter())
        .map(|&id| tree.node(id).size)
        .sum();
    assert_has(&text, "1 item can't be removed and will be skipped");
    assert_has(&text, "All copies of copy.bin are marked.");
    assert_has(&text, " - ");
    assert!(!text.contains("none protected"), "{text}");
    // Only the two copies are counted.
    assert_has(&text, &format!("{}   will be freed", human_size(copies)));
    assert_has(&text, "2 files");
}

/// Holds every call until the test lets it go.
struct Gate(Mutex<mpsc::Receiver<io::Result<()>>>);

impl Gate {
    fn new() -> (mpsc::Sender<io::Result<()>>, Arc<Gate>) {
        let (tx, rx) = mpsc::channel();
        (tx, Arc::new(Gate(Mutex::new(rx))))
    }

    fn wait(&self) -> io::Result<()> {
        let answer = self.0.lock().unwrap().recv();
        answer.unwrap_or_else(|_| Err(io::Error::other("the test ended")))
    }
}

impl Remover for Gate {
    fn trash(&self, _: &Path) -> io::Result<()> {
        self.wait()
    }
    fn delete_permanently(&self, _: &Path) -> io::Result<()> {
        self.wait()
    }
}

/// Pumps until the screen holds `part`.
fn pump_until(app: &mut App, part: &str) -> String {
    let start = Instant::now();
    loop {
        app.pump(Duration::from_millis(20));
        let text = screen_at(app, 80, 24);
        if text.contains(part) {
            return text;
        }
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "no {part:?} in:\n{text}"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// The line of the checklist that names `path`, which is written with `/` on every system.
fn row<'a>(text: &'a str, path: &str) -> &'a str {
    let path = path.replace('/', std::path::MAIN_SEPARATOR_STR);
    let wanted = format!("{path} ");
    text.lines()
        .find(|line| line.contains(&wanted))
        .unwrap_or_else(|| panic!("no row {path} in:\n{text}"))
}

/// An app that is moving `media` and then `project` to the Trash.
fn removing_two(f: &Fixture) -> (mpsc::Sender<io::Result<()>>, App) {
    let (gate, remover) = Gate::new();
    let mut app = f.app(remover);
    settle(&mut app);
    for name in ["media", "project"] {
        select(&mut app, name);
        key(&mut app, ' ');
    }
    key(&mut app, 'x');
    press(&mut app, KeyCode::Enter);
    (gate, app)
}

#[test]
fn removal_shows_each_item_as_it_goes() {
    let f = Fixture::standard();
    let (gate, mut app) = removing_two(&f);
    let text = screen_at(&mut app, 80, 24);
    println!("{text}");
    assert_has(&text, "Moving 2 items to the Trash");
    assert_has(&text, "0 of 2 items");
    assert_has(row(&text, "~/media"), "│  ▸ ");

    gate.send(Ok(())).unwrap();
    let text = pump_until(&mut app, "1 of 2 items");
    assert_has(row(&text, "~/media"), "│  ok ");
    assert_has(row(&text, "~/project"), "│  ▸ ");

    gate.send(Ok(())).unwrap();
    settle(&mut app);
    assert_has(&screen(&mut app), "Moved 2 items to the Trash");
}

#[test]
fn removal_shows_a_failed_item() {
    let f = Fixture::standard();
    let (gate, mut app) = removing_two(&f);

    gate.send(Err(io::Error::other("no"))).unwrap();
    let text = pump_until(&mut app, "1 of 2 items");
    assert_has(row(&text, "~/media"), "│  !! ");
    assert_has(&text, "1 failed");

    gate.send(Ok(())).unwrap();
    settle(&mut app);
}

#[test]
fn a_long_removal_list_follows_the_current_item() {
    let f = Fixture::new();
    for i in 0..40 {
        f.file(&format!("many/f{i:02}"), 10, 1);
    }
    let (gate, remover) = Gate::new();
    let mut app = f.app(remover);
    settle(&mut app);
    select(&mut app, "many");
    press(&mut app, KeyCode::Right);
    for _ in 0..40 {
        key(&mut app, ' ');
    }
    key(&mut app, 'x');
    press(&mut app, KeyCode::Enter);

    for _ in 0..20 {
        gate.send(Ok(())).unwrap();
    }
    let text = pump_until(&mut app, "20 of 40 items");
    println!("{text}");
    assert_has(row(&text, "~/many/f20"), "│  ▸ ");
    assert_has(&text, " above");
    assert_has(&text, " more");

    for _ in 0..20 {
        gate.send(Ok(())).unwrap();
    }
    settle(&mut app);
    assert_has(&screen(&mut app), "Moved 40 items to the Trash");
}

#[test]
fn a_large_folder_is_deleted_in_parts() {
    let f = Fixture::new();
    for dir in ["a", "b"] {
        for i in 0..600 {
            f.file(&format!("big/{dir}/f{i}"), 1, 1);
        }
    }
    let remover = Arc::new(Recording::default());
    let mut app = f.app(remover.clone());
    settle(&mut app);
    select(&mut app, "big");
    key(&mut app, ' ');
    key(&mut app, 'x');
    key(&mut app, 'D');
    for c in "delete".chars() {
        key(&mut app, c);
    }
    press(&mut app, KeyCode::Enter);
    settle(&mut app);

    let mut calls = remover.deleted.lock().unwrap().clone();
    assert_eq!(calls.len(), 3, "{calls:?}");
    assert_eq!(calls.pop(), Some(f.home.join("big")));
    calls.sort();
    assert_eq!(calls, [f.home.join("big/a"), f.home.join("big/b")]);
}

#[test]
fn rescanning_everything_keeps_marks() {
    let f = Fixture::standard();
    let mut app = f.scanned();
    select(&mut app, "project");
    key(&mut app, ' ');
    key(&mut app, 'r');
    assert_has(
        &status(&mut app),
        "Rescanning everything… 1 item will be marked again after it",
    );
    settle(&mut app);
    assert_has(&status(&mut app), "Marked 1 item ");
}

#[test]
fn rescanning_everything_reports_marks_that_are_gone() {
    let f = Fixture::standard();
    let mut app = f.scanned();
    select(&mut app, "project");
    key(&mut app, ' ');
    std::fs::remove_dir_all(f.home.join("project")).unwrap();
    key(&mut app, 'r');
    settle(&mut app);
    assert_has(
        &status(&mut app),
        "Rescanned. 1 item no longer there or can't be marked",
    );
}

#[test]
fn rescanning_everything_says_that_duplicates_were_unmarked() {
    let f = Fixture::new();
    for path in ["a/copy.bin", "b/copy.bin"] {
        f.file(path, 20_000, 7);
    }
    let mut app = opened_group(&f);
    key(&mut app, ' ');
    key(&mut app, '1');
    key(&mut app, 'r');
    settle(&mut app);
    assert_has(
        &status(&mut app),
        "Rescanned. 1 item unmarked, as duplicates must be compared again",
    );
    key(&mut app, 'x');
    assert_has(&status(&mut app), "Nothing marked.");
}

#[test]
fn a_folder_marked_during_a_rescan_replaces_the_mark_inside_it() {
    let f = Fixture::standard();
    let mut app = f.scanned();
    select(&mut app, "project");
    press(&mut app, KeyCode::Right);
    select(&mut app, "node_modules");
    key(&mut app, ' ');
    press(&mut app, KeyCode::Left);
    key(&mut app, 'r');
    // One scan event at a time, so that the folder can be marked before the end.
    for _ in 0..2000 {
        app.pump(Duration::ZERO);
        if screen(&mut app).contains("[ ] project") {
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(app.is_busy());
    select(&mut app, "project");
    key(&mut app, ' ');
    settle(&mut app);
    assert_has(&status(&mut app), "Marked 1 item ");
}

#[test]
fn the_disks_page_opens_and_closes() {
    let f = Fixture::standard();
    let mut app = f.scanned();
    select(&mut app, "media");
    key(&mut app, ' ');
    let place = crumbs(&mut app);
    for close in [KeyCode::Char('d'), KeyCode::Esc] {
        key(&mut app, 'd');
        let text = screen(&mut app);
        assert_has(&text, "[Disks]");
        assert_has(&text, " used ");
        assert_has(&text, "─ All disks ─");
        assert_has(&text, "read just now");
        // Keys of the other page do nothing here.
        key(&mut app, ' ');
        key(&mut app, 'x');
        assert_eq!(screen(&mut app), text);
        press(&mut app, close);
        let text = screen(&mut app);
        assert_has(&text, "[Clean up]");
        assert!(!text.contains("All disks"), "{text}");
        assert_eq!(crumbs(&mut app), place);
        assert_has(&status(&mut app), "Marked 1 item ");
    }
}

#[test]
fn the_disks_page_can_be_read_again_and_has_help() {
    let f = Fixture::standard();
    let mut app = f.scanned();
    key(&mut app, 'd');
    key(&mut app, 'r');
    // What is known stays on screen in the meantime.
    assert!(app.is_busy());
    assert_has(&screen(&mut app), " used ");
    settle(&mut app);
    assert_has(&screen(&mut app), " used ");
    key(&mut app, '?');
    assert_has(&screen(&mut app), "─ Help ─");
    press(&mut app, KeyCode::Esc);
    assert_has(&screen(&mut app), "[Disks]");
    key(&mut app, 'q');
    assert!(app.should_quit());
}

#[test]
fn the_window_takes_nine_tenths_of_a_large_terminal() {
    let f = Fixture::standard();
    let mut app = f.scanned();
    for (terminal, window) in [
        ((80, 24), (80, 24)),
        ((100, 30), (100, 30)),
        ((105, 32), (101, 30)),
        ((120, 34), (108, 32)),
        ((400, 120), (360, 108)),
    ] {
        for page in ["clean up", "disks"] {
            let text = screen_at(&mut app, terminal.0, terminal.1);
            let lines: Vec<&str> = text.lines().collect();
            let first = lines.iter().position(|l| l.contains('┏')).unwrap();
            let last = lines.iter().position(|l| l.contains('┗')).unwrap();
            let blank = |lines: &[&str]| lines.iter().all(|l| l.is_empty());
            let size = format!("{page} at {terminal:?}:\n{text}");
            assert_eq!(last - first + 1, window.1, "{size}");
            // The same margin above and below, and on the left and right.
            assert_eq!(first, lines.len() - 1 - last, "{size}");
            assert!(
                blank(&lines[..first]) && blank(&lines[last + 1..]),
                "{size}"
            );
            let margin = (usize::from(terminal.0) - window.0) / 2;
            for line in &lines[first..=last] {
                let cells: Vec<char> = line.chars().collect();
                assert_eq!(cells.len(), margin + window.0, "{size}");
                assert!(cells[..margin].iter().all(|&c| c == ' '), "{size}");
                assert!("┏┃┠┗".contains(cells[margin]), "{size}");
                assert!("┓┃┨┛".contains(cells[cells.len() - 1]), "{size}");
            }
            key(&mut app, 'd');
        }
    }
}
