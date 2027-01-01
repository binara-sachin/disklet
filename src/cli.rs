//! Command-line arguments.

use std::path::PathBuf;

use clap::Parser;

use crate::classify::ClassifyConfig;
use crate::fmt::parse_size;
use crate::scan::ScanOptions;

/// Parsed command line.
#[derive(Parser, Debug)]
#[command(
    name = "disklet",
    version,
    about = "A fast terminal disk-space cleaner"
)]
pub struct Args {
    /// Folder to scan [default: your home directory]
    pub path: Option<PathBuf>,

    /// Start with dry run on
    #[arg(long)]
    pub dry_run: bool,

    /// Scan, print a plain-text summary and exit
    #[arg(long)]
    pub summary: bool,

    /// Rows in the summary
    #[arg(long, value_name = "N", default_value_t = 10)]
    pub top: usize,

    /// Smallest file listed as large
    #[arg(long, value_name = "SIZE", default_value = "100MB", value_parser = parse_size)]
    pub large_file_min: u64,

    /// Days before a download counts as old
    #[arg(long, value_name = "DAYS", default_value_t = 180)]
    pub old_download_days: u32,

    /// Scanner threads (0 = auto, at most 256)
    #[arg(long, value_name = "N", default_value_t = 0)]
    pub threads: usize,

    /// Also scan other filesystems mounted below the folder
    #[arg(long)]
    pub cross_filesystems: bool,

    /// Allow removing items in folders other users can write to
    #[arg(long)]
    pub allow_shared_folders: bool,

    /// Overrides the home directory used by cache and download rules
    #[arg(long, value_name = "DIR", hide = true)]
    pub home: Option<PathBuf>,

    /// Draw one frame of the given size as text and exit
    #[arg(long, value_name = "COLSxROWS", value_parser = parse_screen, hide = true)]
    pub render_once: Option<(u16, u16)>,

    /// Keys to apply before drawing with --render-once
    #[arg(
        long,
        value_name = "STRING",
        requires = "render_once",
        hide = true,
        allow_hyphen_values = true
    )]
    pub keys: Option<String>,
}

/// Parses `100x30`.
fn parse_screen(s: &str) -> Result<(u16, u16), String> {
    s.split_once('x')
        .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
        .filter(|&(w, h)| w > 0 && h > 0)
        .ok_or_else(|| format!("invalid size '{s}' (try 100x30)"))
}

impl Args {
    /// Parses the process arguments, exiting on error.
    pub fn parse() -> Args {
        <Args as Parser>::parse()
    }

    /// Classification settings implied by the arguments.
    pub fn classify_config(&self) -> ClassifyConfig {
        ClassifyConfig {
            large_file_min: self.large_file_min,
            old_download_secs: i64::from(self.old_download_days) * 86_400,
            home: self.home(),
            ..ClassifyConfig::default()
        }
    }

    /// Scanner settings implied by the arguments.
    pub fn scan_options(&self) -> ScanOptions {
        ScanOptions {
            threads: self.threads.min(256),
            cross_filesystems: self.cross_filesystems,
        }
    }

    /// The folder to scan.
    pub fn root(&self) -> PathBuf {
        self.path
            .clone()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."))
    }

    /// The home directory, canonicalized so it compares with scanned paths.
    pub fn home(&self) -> Option<PathBuf> {
        self.home
            .clone()
            .or_else(dirs::home_dir)
            .map(|h| h.canonicalize().unwrap_or(h))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_overrides() {
        let args = Args::try_parse_from(["disklet"]).unwrap();
        assert_eq!(args.top, 10);
        assert_eq!(args.large_file_min, 100_000_000);
        assert_eq!(args.classify_config().old_download_secs, 180 * 86_400);
        let args = Args::try_parse_from([
            "disklet",
            "/x",
            "--large-file-min",
            "1.5GB",
            "--threads",
            "3",
        ])
        .unwrap();
        assert_eq!(args.root(), PathBuf::from("/x"));
        assert_eq!(args.large_file_min, 1_500_000_000);
        assert_eq!(args.scan_options().threads, 3);
    }

    #[test]
    fn command_is_consistent() {
        <Args as clap::CommandFactory>::command().debug_assert();
    }
}
