use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};

use disklet::app::{App, AppConfig};
use disklet::classify::{Category, Classifier};
use disklet::cli::Args;
use disklet::delete::{Remover, SystemRemover};
use disklet::fmt::{display_name, display_path, human_count, human_size, items_text};
use disklet::model::Tree;
use disklet::scan::{ScanEvent, Scanner};
use disklet::ui;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::Terminal;

/// Time spent applying scan results between two looks at the keyboard.
const PUMP_BUDGET: Duration = Duration::from_millis(8);

fn main() -> ExitCode {
    let args = Args::parse();
    let requested = args.root();
    let root = match requested.canonicalize() {
        Ok(path) if path.is_dir() => path,
        Ok(_) => {
            eprintln!("disklet: {} is not a directory", display_path(&requested));
            return ExitCode::from(2);
        }
        Err(err) => {
            eprintln!("disklet: cannot open {}: {err}", display_path(&requested));
            return ExitCode::from(2);
        }
    };
    let result = if args.summary {
        summary(&args, root, &mut io::stdout().lock())
    } else if let Some((width, height)) = args.render_once {
        render_once(&args, root, width, height, &mut io::stdout().lock())
    } else {
        interactive(&args, root)
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        // The reader went away, e.g. `| head`.
        Err(err) if err.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("disklet: {err}");
            ExitCode::FAILURE
        }
    }
}

/// Set to `1` to let `--render-once` remove files, in debug builds only.
const ALLOW_SCRIPTED_REMOVAL: &str = "DISKLET_ALLOW_SCRIPTED_REMOVAL";

/// The remover of a scripted run that may not remove anything.
struct NoRemoval;

impl Remover for NoRemoval {
    fn trash(&self, _: &Path) -> io::Result<()> {
        Err(io::Error::other("scripted runs cannot remove files"))
    }

    fn delete_permanently(&self, path: &Path) -> io::Result<()> {
        self.trash(path)
    }
}

fn new_app(args: &Args, root: PathBuf, remover: Arc<dyn Remover>) -> io::Result<App> {
    App::new(AppConfig {
        root,
        home: args.home(),
        classify: args.classify_config(),
        scan: args.scan_options(),
        dry_run: args.dry_run,
        allow_shared_folders: args.allow_shared_folders,
        remover,
    })
}

/// Runs the terminal interface until the user quits.
fn interactive(args: &Args, root: PathBuf) -> io::Result<()> {
    let mut app = new_app(args, root, Arc::new(SystemRemover))?;
    // `try_init` also restores the terminal if the program panics.
    let mut terminal = ratatui::try_init()?;
    let result = run(&mut terminal, &mut app);
    ratatui::restore();
    result
}

fn run(terminal: &mut ratatui::DefaultTerminal, app: &mut App) -> io::Result<()> {
    let mut redraw = true;
    while !app.should_quit() {
        redraw |= app.pump(PUMP_BUDGET);
        if redraw {
            terminal.draw(|frame| ui::draw(frame, app))?;
            redraw = false;
        }
        // Come straight back while results are still queueing up.
        let wait = Duration::from_millis(if app.is_busy() { 10 } else { 50 });
        if !event::poll(wait)? {
            continue;
        }
        loop {
            match event::read()? {
                // Windows also reports releases.
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    app.on_key(key);
                    redraw = true;
                }
                Event::Resize(..) => redraw = true,
                _ => {}
            }
            if app.should_quit() || !event::poll(Duration::ZERO)? {
                break;
            }
        }
    }
    Ok(())
}

/// Pumps until nothing is running, or until `limit` has passed. False on timeout.
fn settle(app: &mut App, limit: Duration) -> bool {
    let start = Instant::now();
    loop {
        app.pump(PUMP_BUDGET);
        if !app.is_busy() || start.elapsed() >= limit {
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    app.pump(PUMP_BUDGET);
    !app.is_busy()
}

fn key_code(name: &str) -> Option<KeyCode> {
    Some(match name {
        "space" => KeyCode::Char(' '),
        "enter" => KeyCode::Enter,
        "esc" => KeyCode::Esc,
        "tab" => KeyCode::Tab,
        "backtab" => KeyCode::BackTab,
        "up" => KeyCode::Up,
        "down" => KeyCode::Down,
        "left" => KeyCode::Left,
        "right" => KeyCode::Right,
        "backspace" => KeyCode::Backspace,
        "pgup" => KeyCode::PageUp,
        "pgdn" => KeyCode::PageDown,
        _ => {
            let mut chars = name.chars();
            let c = chars.next()?;
            if chars.next().is_some() {
                return None;
            }
            KeyCode::Char(c)
        }
    })
}

/// Scans, applies `--keys`, and writes one frame as text.
fn render_once(
    args: &Args,
    root: PathBuf,
    width: u16,
    height: u16,
    out: &mut impl Write,
) -> io::Result<()> {
    let mut keys = Vec::new();
    for name in args.keys.as_deref().unwrap_or("").split_whitespace() {
        let code = key_code(name).ok_or_else(|| {
            let name = display_name(name.as_ref());
            io::Error::new(io::ErrorKind::InvalidInput, format!("unknown key '{name}'"))
        })?;
        keys.push(code);
    }
    let allowed = cfg!(debug_assertions)
        && std::env::var_os(ALLOW_SCRIPTED_REMOVAL).is_some_and(|v| v == "1");
    let mut app = if allowed {
        new_app(args, root, Arc::new(SystemRemover))?
    } else {
        let mut app = new_app(args, root, Arc::new(NoRemoval))?;
        app.lock_dry_run();
        app
    };
    let mut terminal = Terminal::new(TestBackend::new(width, height))?;
    if !settle(&mut app, Duration::from_secs(120)) {
        return Err(io::Error::other("scan did not finish"));
    }
    // Drawing between keys tells the app how many rows fit.
    terminal.draw(|frame| ui::draw(frame, &mut app))?;
    for code in keys {
        app.on_key(KeyEvent::new(code, KeyModifiers::NONE));
        if !settle(&mut app, Duration::from_secs(30)) {
            return Err(io::Error::other("scan did not finish"));
        }
        terminal.draw(|frame| ui::draw(frame, &mut app))?;
    }
    write!(out, "{}", ui::buffer_to_text(terminal.backend().buffer()))
}

/// Scans `root` to completion and writes the plain-text summary.
fn summary(args: &Args, root: PathBuf, out: &mut impl Write) -> io::Result<()> {
    let (scanner, events) = Scanner::new(args.scan_options());
    let key = scanner.start(root.clone());
    let mut tree = Tree::new(root, key, Classifier::new(args.classify_config()));
    let mut elapsed = Duration::ZERO;
    for event in events.iter() {
        match event {
            ScanEvent::Batch(batch) => tree.apply(batch),
            ScanEvent::Finished { elapsed: took, .. } => {
                elapsed = took;
                break;
            }
        }
    }

    let top = tree.node(tree.root());
    writeln!(out, "{}", display_path(tree.root_path()))?;
    writeln!(
        out,
        "  {} in {} files, scanned in {:.1}s",
        human_size(top.size),
        human_count(top.files),
        elapsed.as_secs_f64()
    )?;
    if top.error {
        writeln!(out, "  This folder could not be read.")?;
    }

    writeln!(out, "\nReclaimable")?;
    // Duplicates are only found on demand.
    for cat in Category::ALL
        .into_iter()
        .filter(|&c| c != Category::Duplicates)
    {
        let count = tree
            .items(cat)
            .iter()
            .filter(|&&id| !tree.node(id).removed)
            .count();
        writeln!(
            out,
            "  {:<18}{:>8}   {}",
            cat.label(),
            human_size(tree.category_total(cat)),
            items_text(count)
        )?;
    }

    writeln!(out, "\nLargest folders and files")?;
    let mut children = top.children.clone();
    children.sort_by(|&a, &b| {
        let (a, b) = (tree.node(a), tree.node(b));
        b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name))
    });
    for id in children.into_iter().take(args.top) {
        let node = tree.node(id);
        writeln!(
            out,
            "  {:>8}  {}",
            human_size(node.size),
            display_name(&node.name)
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_lists_categories_and_top_entries() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("node_modules")).unwrap();
        std::fs::write(dir.path().join("node_modules/a"), [1u8; 5000]).unwrap();
        std::fs::write(dir.path().join("small"), "x").unwrap();
        let mut args = <Args as clap::Parser>::parse_from(["disklet", "--summary", "--top", "1"]);
        args.home = Some(dir.path().to_path_buf());
        let mut out = Vec::new();
        summary(&args, dir.path().canonicalize().unwrap(), &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("in 2 files"), "{text}");
        assert!(text.contains("Build artifacts"), "{text}");
        assert!(text.contains("1 item\n"), "{text}");
        assert!(text.ends_with("node_modules\n"), "{text}");
        assert!(!text.contains("Duplicates"), "{text}");
    }
}
