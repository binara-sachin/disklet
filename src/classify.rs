//! Decides which entries are reclaimable and why.

use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use crate::scan::{EntryKind, RawEntry};

/// A group of reclaimable entries.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Category {
    /// Files at or above the large-file threshold.
    LargeFiles,
    /// Caches that are refilled on demand.
    Caches,
    /// Output that a build or install recreates.
    BuildArtifacts,
    /// Downloads untouched for a long time.
    OldDownloads,
    /// Files with identical contents.
    Duplicates,
}

impl Category {
    /// Every category, in display order.
    pub const ALL: [Category; 5] = [
        Category::LargeFiles,
        Category::Caches,
        Category::BuildArtifacts,
        Category::OldDownloads,
        Category::Duplicates,
    ];

    /// Human-readable name.
    pub fn label(self) -> &'static str {
        match self {
            Category::LargeFiles => "Large files",
            Category::Caches => "Caches",
            Category::BuildArtifacts => "Build artifacts",
            Category::OldDownloads => "Old downloads",
            Category::Duplicates => "Duplicates",
        }
    }
}

/// Why a node is a cache or build-artifact item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tag {
    /// Caches or build artifacts.
    pub category: Category,
    /// Tool that owns it.
    pub tool: &'static str,
    /// How to get it back.
    pub hint: Option<&'static str>,
}

/// Inputs to the classification rules.
#[derive(Clone, Debug)]
pub struct ClassifyConfig {
    /// Smallest file counted as large, in bytes.
    pub large_file_min: u64,
    /// Age after which a download is old.
    pub old_download_secs: i64,
    /// Current time in unix seconds.
    pub now: i64,
    /// Home directory, for cache rules.
    pub home: Option<PathBuf>,
    /// Downloads directory; defaults to `home/Downloads`.
    pub downloads: Option<PathBuf>,
}

impl Default for ClassifyConfig {
    fn default() -> Self {
        ClassifyConfig {
            large_file_min: 100_000_000,
            old_download_secs: 180 * 86_400,
            now: crate::scan::unix_secs(Ok(std::time::SystemTime::now())),
            home: None,
            downloads: None,
        }
    }
}

/// The classification of one entry.
#[derive(Clone, Copy, Debug, Default)]
pub struct Verdict {
    /// Set when the entry is a cache or build-artifact item.
    pub tag: Option<Tag>,
    /// The entry is a large file.
    pub large: bool,
    /// The entry is an old download.
    pub old_download: bool,
}

/// Directories whose every child is an item, relative to home.
const CONTAINERS: &[(&str, Category, &str)] = &[
    ("Library/Caches", Category::Caches, "cache"),
    (".cache", Category::Caches, "cache"),
    (
        "Library/Developer/CoreSimulator/Caches",
        Category::Caches,
        "cache",
    ),
    (
        "Library/Developer/Xcode/DerivedData",
        Category::BuildArtifacts,
        "xcode",
    ),
];

/// Directories that are cache items themselves, relative to home.
const CACHE_DIRS: &[(&str, &str)] = &[
    (".npm/_cacache", "npm"),
    (".cargo/registry", "cargo"),
    (".cargo/git", "cargo"),
    (".gradle/caches", "gradle"),
    (".pnpm-store", "pnpm"),
    ("Library/pnpm/store", "pnpm"),
    (".yarn/cache", "yarn"),
    (".bun/install/cache", "bun"),
    ("go/pkg/mod", "go"),
    (".nuget/packages", "nuget"),
    (".cocoapods/repos", "pods"),
];

/// A build-artifact directory name and the sibling files that confirm it.
struct Artifact {
    name: &'static str,
    /// Any one of these must sit beside the directory; empty means none needed.
    markers: &'static [&'static str],
    /// Sibling name suffixes that also count as markers.
    suffixes: &'static [&'static str],
    tool: &'static str,
    hint: Option<&'static str>,
}

const fn artifact(
    name: &'static str,
    markers: &'static [&'static str],
    tool: &'static str,
    hint: Option<&'static str>,
) -> Artifact {
    Artifact {
        name,
        markers,
        suffixes: &[],
        tool,
        hint,
    }
}

const PACKAGE_JSON: &[&str] = &["package.json"];

const ARTIFACTS: &[Artifact] = &[
    artifact("node_modules", &[], "npm", Some("npm install")),
    artifact("target", &["Cargo.toml"], "cargo", Some("cargo build")),
    artifact(".venv", &[], "venv", Some("python -m venv .venv")),
    artifact(
        "venv",
        &["requirements.txt", "pyproject.toml", "setup.py"],
        "venv",
        Some("python -m venv venv"),
    ),
    artifact(".next", PACKAGE_JSON, "next", Some("next build")),
    artifact(".nuxt", PACKAGE_JSON, "nuxt", Some("nuxt build")),
    artifact(".svelte-kit", PACKAGE_JSON, "svelte", None),
    artifact(".angular", PACKAGE_JSON, "angular", None),
    artifact("dist", PACKAGE_JSON, "npm", Some("npm run build")),
    artifact(
        "build",
        &["build.gradle", "build.gradle.kts", "CMakeLists.txt"],
        "build",
        None,
    ),
    Artifact {
        name: "DerivedData",
        markers: &["Package.swift"],
        suffixes: &[".xcodeproj", ".xcworkspace"],
        tool: "xcode",
        hint: None,
    },
    artifact("Pods", &["Podfile"], "pods", Some("pod install")),
    artifact(".terraform", &[], "tf", Some("terraform init")),
    artifact("__pycache__", &[], "python", None),
    artifact(".pytest_cache", &[], "python", None),
    artifact(".mypy_cache", &[], "python", None),
    artifact(".ruff_cache", &[], "python", None),
    artifact(".tox", &[], "python", None),
    artifact(
        ".gradle",
        &[
            "build.gradle",
            "build.gradle.kts",
            "settings.gradle",
            "settings.gradle.kts",
        ],
        "gradle",
        None,
    ),
    artifact(".turbo", &[], "npm", None),
    artifact(".parcel-cache", &[], "npm", None),
    artifact(".astro", PACKAGE_JSON, "astro", None),
    artifact(
        ".dart_tool",
        &["pubspec.yaml"],
        "dart",
        Some("dart pub get"),
    ),
    artifact(".zig-cache", &["build.zig"], "zig", Some("zig build")),
    artifact("zig-cache", &["build.zig"], "zig", Some("zig build")),
    artifact("_build", &["mix.exs"], "mix", Some("mix compile")),
    artifact("dist-newstyle", &[], "haskell", None),
    artifact(".stack-work", &[], "haskell", None),
];

/// Applies the rules to directory listings.
pub struct Classifier {
    config: ClassifyConfig,
    containers: HashMap<PathBuf, Tag>,
    /// Parent directory to the cache directories expected inside it.
    cache_dirs: HashMap<PathBuf, Vec<(OsString, &'static str)>>,
    downloads: Option<PathBuf>,
}

fn under(home: &Path, relative: &str) -> PathBuf {
    let mut path = home.to_path_buf();
    path.extend(relative.split('/'));
    path
}

impl Classifier {
    /// Precomputes the path sets for a configuration.
    pub fn new(config: ClassifyConfig) -> Classifier {
        let mut containers = HashMap::new();
        let mut cache_dirs: HashMap<PathBuf, Vec<(OsString, &'static str)>> = HashMap::new();
        if let Some(home) = &config.home {
            for &(relative, category, tool) in CONTAINERS {
                let tag = Tag {
                    category,
                    tool,
                    hint: None,
                };
                containers.insert(under(home, relative), tag);
            }
            for &(relative, tool) in CACHE_DIRS {
                let path = under(home, relative);
                if let (Some(parent), Some(name)) = (path.parent(), path.file_name()) {
                    cache_dirs
                        .entry(parent.to_path_buf())
                        .or_default()
                        .push((name.to_os_string(), tool));
                }
            }
        }
        let downloads = config
            .downloads
            .clone()
            .or_else(|| config.home.as_ref().map(|h| h.join("Downloads")));
        Classifier {
            config,
            containers,
            cache_dirs,
            downloads,
        }
    }

    /// Returns one verdict per entry of the directory at `dir_path`.
    pub fn classify_dir(
        &self,
        dir_path: &Path,
        dir_in_item: bool,
        entries: &[RawEntry],
    ) -> Vec<Verdict> {
        if dir_in_item {
            return vec![Verdict::default(); entries.len()];
        }
        let container = self.containers.get(dir_path).copied();
        let cache_dirs = self.cache_dirs.get(dir_path);
        let in_downloads = self.downloads.as_deref() == Some(dir_path);
        let cutoff = self
            .config
            .now
            .saturating_sub(self.config.old_download_secs);
        // Built only if some entry needs a marker.
        let mut siblings: Option<HashSet<&OsStr>> = None;

        entries
            .iter()
            .map(|entry| {
                let is_dir = entry.kind == EntryKind::Dir;
                let mut tag = container.filter(|_| is_dir || entry.kind == EntryKind::File);
                if tag.is_none() && is_dir {
                    tag = cache_dirs
                        .and_then(|dirs| dirs.iter().find(|(name, _)| *name == entry.name))
                        .map(|&(_, tool)| Tag {
                            category: Category::Caches,
                            tool,
                            hint: None,
                        });
                }
                if tag.is_none() && is_dir {
                    tag = ARTIFACTS
                        .iter()
                        .find(|a| entry.name == a.name)
                        .filter(|a| {
                            a.markers.is_empty() || {
                                let names = siblings.get_or_insert_with(|| {
                                    entries.iter().map(|e| e.name.as_os_str()).collect()
                                });
                                has_marker(names, a)
                            }
                        })
                        .map(|a| Tag {
                            category: Category::BuildArtifacts,
                            tool: a.tool,
                            hint: a.hint,
                        });
                }
                let large = tag.is_none()
                    && entry.kind == EntryKind::File
                    && entry.size >= self.config.large_file_min;
                let used = entry.mtime.max(entry.atime);
                let old_download = tag.is_none() && in_downloads && used > 0 && used < cutoff;
                Verdict {
                    tag,
                    large,
                    old_download,
                }
            })
            .collect()
    }
}

fn has_marker(siblings: &HashSet<&OsStr>, artifact: &Artifact) -> bool {
    artifact
        .markers
        .iter()
        .any(|m| siblings.contains(OsStr::new(m)))
        || (!artifact.suffixes.is_empty()
            && siblings.iter().any(|name| {
                let name = name.to_string_lossy();
                artifact.suffixes.iter().any(|s| name.ends_with(s))
            }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, kind: EntryKind) -> RawEntry {
        RawEntry {
            name: name.into(),
            kind,
            size: 1,
            mtime: 1,
            atime: 1,
            dir_key: None,
        }
    }

    fn classifier() -> Classifier {
        Classifier::new(ClassifyConfig {
            now: 1_000_000_000,
            home: Some(PathBuf::from("/h")),
            ..ClassifyConfig::default()
        })
    }

    fn tools(dir: &str, entries: &[RawEntry]) -> Vec<Option<&'static str>> {
        classifier()
            .classify_dir(Path::new(dir), false, entries)
            .iter()
            .map(|v| v.tag.map(|t| t.tool))
            .collect()
    }

    #[test]
    fn markers_and_suffixes() {
        let dir = |n| entry(n, EntryKind::Dir);
        assert_eq!(tools("/p", &[dir("DerivedData")]), [None]);
        assert_eq!(
            tools("/p", &[dir("DerivedData"), dir("App.xcodeproj")]),
            [Some("xcode"), None]
        );
        assert_eq!(
            tools("/p", &[entry("node_modules", EntryKind::File)]),
            [None]
        );
    }

    #[test]
    fn build_needs_more_than_package_json() {
        let dir = entry("build", EntryKind::Dir);
        let file = |n| entry(n, EntryKind::File);
        assert_eq!(tools("/p", &[dir, file("package.json")]), [None, None]);
        let dir = entry("build", EntryKind::Dir);
        assert_eq!(
            tools("/p", &[dir, file("CMakeLists.txt")]),
            [Some("build"), None]
        );
    }

    #[test]
    fn home_rules() {
        let dir = |n| entry(n, EntryKind::Dir);
        assert_eq!(tools("/h/.cargo", &[dir("registry")]), [Some("cargo")]);
        assert_eq!(
            tools("/h/.cache", &[entry("x", EntryKind::File)]),
            [Some("cache")]
        );
        assert_eq!(
            tools("/h/Library/Developer/Xcode/DerivedData", &[dir("App-abc")]),
            [Some("xcode")]
        );
        assert_eq!(tools("/other/.cargo", &[dir("registry")]), [None]);
    }

    #[test]
    fn old_downloads_and_items() {
        let c = classifier();
        let entries = [entry("a.zip", EntryKind::File)];
        let downloads = Path::new("/h/Downloads");
        assert!(c.classify_dir(downloads, false, &entries)[0].old_download);
        assert!(!c.classify_dir(downloads, true, &entries)[0].old_download);
        assert_eq!(Category::ALL[4].label(), "Duplicates");
    }
}
