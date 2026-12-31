use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use disklet::classify::{Category, Classifier};
use disklet::cli::Args;
use disklet::fmt::{human_count, human_size};
use disklet::model::Tree;
use disklet::scan::{Duration, ScanEvent, Scanner};

fn main() -> ExitCode {
    let args = Args::parse();
    let requested = args.root();
    let root = match requested.canonicalize() {
        Ok(path) if path.is_dir() => path,
        Ok(_) => {
            eprintln!("disklet: {} is not a directory", requested.display());
            return ExitCode::from(2);
        }
        Err(err) => {
            eprintln!("disklet: cannot open {}: {err}", requested.display());
            return ExitCode::from(2);
        }
    };
    if !args.summary {
        eprintln!("The interactive interface is not built yet. Use --summary.");
        return ExitCode::FAILURE;
    }
    match summary(&args, root, &mut io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        // The reader went away, e.g. `| head`.
        Err(err) if err.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("disklet: {err}");
            ExitCode::FAILURE
        }
    }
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
    writeln!(out, "{}", tree.root_path().display())?;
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
            "  {:<18}{:>8}   {} {}",
            cat.label(),
            human_size(tree.category_total(cat)),
            human_count(count as u64),
            if count == 1 { "item" } else { "items" }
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
            node.name.to_string_lossy()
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
