//! Decides which paths may be removed.
//!
//! Every rule here errs on the side of refusing. [`SafetyContext::is_markable`]
//! is a cheap lexical test for the UI; [`SafetyContext::check`] is the full test
//! that must pass immediately before anything is removed.

use std::path::{Component, Path, PathBuf, Prefix};

/// Why a path may not be removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The path is not absolute.
    NotAbsolute,
    /// The path has a `..` or `.` component, or ends with a separator (which means the same as `/.`).
    ParentTraversal,
    /// The path is not inside the scan root.
    OutsideRoot,
    /// The path is the scan root itself.
    IsRoot,
    /// The path is protected, with a human-readable reason.
    Protected(&'static str),
    /// Nothing exists at the path.
    Missing,
    /// The real location of the item's parent is outside the real root.
    EscapesViaSymlink,
    /// The folder is where another filesystem is mounted.
    MountPoint,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refusal::NotAbsolute => f.write_str("path is not absolute"),
            Refusal::ParentTraversal => {
                f.write_str("path contains `.` or `..`, or ends with a separator")
            }
            Refusal::OutsideRoot => f.write_str("path is outside the scan root"),
            Refusal::IsRoot => f.write_str("path is the scan root"),
            Refusal::Protected(reason) => write!(f, "protected: {reason}"),
            Refusal::Missing => f.write_str("nothing exists at this path"),
            Refusal::EscapesViaSymlink => {
                f.write_str("a symlink leads this path outside the scan root")
            }
            Refusal::MountPoint => f.write_str("this folder is a mount point"),
        }
    }
}

impl std::error::Error for Refusal {}

const SYSTEM: &str = "system folder";
const HOME: &str = "your home folder";
const HOLDS_HOME: &str = "contains your home folder";
const STANDARD: &str = "a standard folder in your home";
const SECRETS: &str = "keys and credentials";
const SETTINGS: &str = "application settings";
const CLOUD: &str = "cloud-synced documents";
const TRASH: &str = "the Trash";

/// Folders protected together with everything inside them. `/usr` is handled separately.
const SYSTEM_SUBTREES: &[&str] = &[
    "System",
    "bin",
    "sbin",
    "etc",
    "private/etc",
    "dev",
    "proc",
    "sys",
    "boot",
    "lib",
    "lib32",
    "lib64",
    "Library",
    "var/lib",
    "var/db",
    "var/root",
    "private/var/db",
    "private/var/root",
];

/// Folders that are protected themselves, while their contents may be removed.
const SYSTEM_EXACT: &[&str] = &[
    "Applications",
    "Users",
    "home",
    "root",
    "Volumes",
    "private",
    "private/var",
    "var",
    "tmp",
    "private/tmp",
    "opt",
    "cores",
    "mnt",
    "media",
    "snap",
    "usr/local",
];

/// Windows folders (under any drive) protected together with everything inside them.
const WINDOWS_SUBTREES: &[&str] = &["Windows", "Program Files", "Program Files (x86)"];

/// Windows folders (under any drive) that are protected themselves only.
const WINDOWS_EXACT: &[&str] = &["Users"];

/// Home-relative folders that are protected themselves only.
const HOME_EXACT: &[&str] = &[
    "Library",
    "Documents",
    "Desktop",
    "Downloads",
    "Pictures",
    "Music",
    "Movies",
    "Videos",
    "Applications",
    "Public",
    ".config",
    ".local",
    ".local/share",
    "Library/Application Support",
];

/// Home-relative folders protected together with everything inside them.
const HOME_SUBTREES: &[(&str, &str)] = &[
    (".ssh", SECRETS),
    (".gnupg", SECRETS),
    ("Library/Keychains", SECRETS),
    ("Library/Preferences", SETTINGS),
    ("Library/Mobile Documents", CLOUD),
    ("Library/CloudStorage", CLOUD),
    (".Trash", TRASH),
    (".local/share/Trash", TRASH),
];

/// A path broken into comparable pieces.
struct Parts {
    /// Windows drive or share; empty elsewhere.
    prefix: Vec<u8>,
    rooted: bool,
    names: Vec<Vec<u8>>,
}

/// Lowercases ASCII on platforms whose filesystems usually ignore case.
fn fold(bytes: &[u8]) -> Vec<u8> {
    if cfg!(any(target_os = "macos", windows)) {
        bytes.to_ascii_lowercase()
    } else {
        bytes.to_vec()
    }
}

fn parts(path: &Path) -> Parts {
    let mut parts = Parts {
        prefix: Vec::new(),
        rooted: false,
        names: Vec::new(),
    };
    for component in path.components() {
        match component {
            Component::Prefix(p) => {
                // `C:` and `\\?\C:` name the same drive.
                parts.prefix = match p.kind() {
                    Prefix::Disk(d) | Prefix::VerbatimDisk(d) => fold(&[d, b':']),
                    Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => {
                        let mut unc = b"\\\\".to_vec();
                        unc.extend_from_slice(server.as_encoded_bytes());
                        unc.push(b'\\');
                        unc.extend_from_slice(share.as_encoded_bytes());
                        fold(&unc)
                    }
                    _ => fold(p.as_os_str().as_encoded_bytes()),
                };
            }
            Component::RootDir => parts.rooted = true,
            other => parts.names.push(fold(other.as_os_str().as_encoded_bytes())),
        }
    }
    parts
}

/// Splits a `/`-separated rule into folded names.
fn rule(spec: &str) -> Vec<Vec<u8>> {
    spec.split('/').map(|name| fold(name.as_bytes())).collect()
}

fn is_exactly(names: &[Vec<u8>], spec: &str) -> bool {
    names == rule(spec).as_slice()
}

fn is_within(names: &[Vec<u8>], spec: &str) -> bool {
    names.starts_with(&rule(spec))
}

fn home_reason(path: &Parts, home: &Parts) -> Option<&'static str> {
    if !home.rooted || path.prefix != home.prefix {
        return None;
    }
    if path.names == home.names {
        return Some(HOME);
    }
    if home.names.starts_with(&path.names) {
        return Some(HOLDS_HOME);
    }
    let relative = path.names.strip_prefix(home.names.as_slice())?;
    if let Some((_, reason)) = HOME_SUBTREES
        .iter()
        .find(|(spec, _)| is_within(relative, spec))
    {
        return Some(reason);
    }
    HOME_EXACT
        .iter()
        .any(|spec| is_exactly(relative, spec))
        .then_some(STANDARD)
}

fn system_reason(path: &Parts) -> Option<&'static str> {
    let names = path.names.as_slice();
    if names.is_empty() {
        return Some("filesystem root");
    }
    // Only Windows paths have a prefix.
    if !path.prefix.is_empty()
        && (WINDOWS_SUBTREES.iter().any(|s| is_within(names, s))
            || WINDOWS_EXACT.iter().any(|s| is_exactly(names, s)))
    {
        return Some(SYSTEM);
    }
    // Everything under `/usr` is protected except the contents of `/usr/local`.
    if is_within(names, "usr") && !is_within(names, "usr/local") {
        return Some(SYSTEM);
    }
    (SYSTEM_SUBTREES.iter().any(|s| is_within(names, s))
        || SYSTEM_EXACT.iter().any(|s| is_exactly(names, s)))
    .then_some(SYSTEM)
}

/// Returns why `path` must never be removed, if so. Lexical only; `path` should be absolute.
pub fn protected_reason(path: &Path, home: Option<&Path>) -> Option<&'static str> {
    let path = parts(path);
    if !path.rooted {
        return None;
    }
    home.and_then(|home| home_reason(&path, &parts(home)))
        .or_else(|| system_reason(&path))
}

/// True if the path has a `.` or `..` component, or a trailing separator.
///
/// [`Path::components`] silently drops `.` and trailing separators, so this
/// looks at the raw bytes. A trailing separator matters: `link/` makes the OS
/// follow `link`, which would act on the target and not on the link.
fn has_dot_components(path: &Path) -> bool {
    let is_separator = |b: &u8| *b == b'/' || (cfg!(windows) && *b == b'\\');
    let bytes = path.as_os_str().as_encoded_bytes();
    let trailing = path.file_name().is_some() && bytes.last().is_some_and(is_separator);
    trailing
        || bytes
            .split(is_separator)
            .any(|segment| segment == b"." || segment == b"..")
}

/// The scan root and home folder that removals are judged against.
#[derive(Debug, Clone)]
pub struct SafetyContext {
    root: PathBuf,
    /// The home folder as given and, if different, its canonical form.
    homes: Vec<PathBuf>,
}

impl SafetyContext {
    /// Canonicalizes `root`; `home` is used for the home-relative rules.
    pub fn new(root: &Path, home: Option<PathBuf>) -> std::io::Result<SafetyContext> {
        let root = root.canonicalize()?;
        let mut homes = Vec::new();
        if let Some(home) = home {
            if let Ok(real) = home.canonicalize() {
                if real != home {
                    homes.push(real);
                }
            }
            homes.push(home);
        }
        Ok(SafetyContext { root, homes })
    }

    /// The canonical scan root. Paths given to this context must be under it.
    pub fn root(&self) -> &Path {
        &self.root
    }

    fn protected(&self, path: &Path) -> Result<(), Refusal> {
        let reason = self
            .homes
            .iter()
            .find_map(|home| protected_reason(path, Some(home)))
            .or_else(|| protected_reason(path, None));
        match reason {
            Some(reason) => Err(Refusal::Protected(reason)),
            None => Ok(()),
        }
    }

    /// Lexical test without filesystem access, cheap enough to call per row when drawing.
    ///
    /// `path` must be expressed under [`SafetyContext::root`], the canonical root.
    pub fn is_markable(&self, path: &Path) -> Result<(), Refusal> {
        if !path.is_absolute() {
            return Err(Refusal::NotAbsolute);
        }
        if has_dot_components(path) {
            return Err(Refusal::ParentTraversal);
        }
        if path == self.root {
            return Err(Refusal::IsRoot);
        }
        if !path.starts_with(&self.root) {
            return Err(Refusal::OutsideRoot);
        }
        self.protected(path)
    }

    /// The full test, to run immediately before removing `path`.
    ///
    /// `path` itself may be a symlink: removing it removes the link only.
    pub fn check(&self, path: &Path) -> Result<(), Refusal> {
        self.is_markable(path)?;
        if path.symlink_metadata().is_err() {
            return Err(Refusal::Missing);
        }
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return Err(Refusal::OutsideRoot);
        };
        // A parent that cannot be resolved cannot be shown to be inside the root.
        let real_parent = parent
            .canonicalize()
            .map_err(|_| Refusal::EscapesViaSymlink)?;
        if !real_parent.starts_with(&self.root) {
            return Err(Refusal::EscapesViaSymlink);
        }
        let real = real_parent.join(name);
        if real == self.root {
            return Err(Refusal::IsRoot);
        }
        self.protected(&real)?;
        check_mount_point(&real_parent, &real)
    }
}

/// Refuses a real directory that is on a different filesystem from its parent.
#[cfg(unix)]
fn check_mount_point(parent: &Path, path: &Path) -> Result<(), Refusal> {
    use std::os::unix::fs::MetadataExt;

    let stat = |p: &Path| p.symlink_metadata().map_err(|_| Refusal::Missing);
    let item = stat(path)?;
    if item.is_dir() && item.dev() != stat(parent)?.dev() {
        return Err(Refusal::MountPoint);
    }
    Ok(())
}

#[cfg(not(unix))]
fn check_mount_point(_parent: &Path, _path: &Path) -> Result<(), Refusal> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn protected(path: &str) -> bool {
        protected_reason(Path::new(path), Some(Path::new("/Users/sam"))).is_some()
    }

    #[test]
    fn protected_table() {
        let refused = [
            "/",
            "/System",
            "/System/Library/x",
            "/bin/sh",
            "/sbin/x",
            "/usr",
            "/usr/bin/ls",
            "/usr/local",
            "/etc/hosts",
            "/private/etc/hosts",
            "/dev/null",
            "/proc/1",
            "/sys/x",
            "/boot/x",
            "/lib/x",
            "/lib32/x",
            "/lib64/x",
            "/Library/x",
            "/Applications",
            "/Users",
            "/home",
            "/root",
            "/Volumes",
            "/private",
            "/private/var",
            "/var",
            "/tmp",
            "/private/tmp",
            "/opt",
            "/cores",
            "/mnt",
            "/media",
            "/snap",
            "/Users/sam",
            "/Users/sam/Library",
            "/Users/sam/Documents",
            "/Users/sam/Desktop",
            "/Users/sam/Downloads",
            "/Users/sam/Pictures",
            "/Users/sam/Music",
            "/Users/sam/Movies",
            "/Users/sam/Videos",
            "/Users/sam/Applications",
            "/Users/sam/Public",
            "/Users/sam/.config",
            "/Users/sam/.local",
            "/Users/sam/.local/share",
            "/Users/sam/Library/Application Support",
            "/Users/sam/.ssh",
            "/Users/sam/.ssh/id_ed25519",
            "/Users/sam/.gnupg/x",
            "/Users/sam/Library/Keychains/login.keychain-db",
            "/Users/sam/Library/Preferences/x.plist",
            "/Users/sam/Library/Mobile Documents/x",
            "/Users/sam/Library/CloudStorage",
            "/Users/sam/Library/CloudStorage/x",
            "/var/lib/x",
            "/var/db/x",
            "/var/root/x",
            "/private/var/db/x",
            "/private/var/root/x",
            "/Users/sam/.Trash/x",
            "/Users/sam/.local/share/Trash/x",
        ];
        for path in refused {
            assert!(protected(path), "{path} should be protected");
        }
        let allowed = [
            "/usr/local/foo",
            "/tmp/x",
            "/private/tmp/x",
            "/var/folders/ab/T/x",
            "/private/var/folders/ab/T/x",
            "/Applications/Foo.app",
            "/Volumes/disk/x",
            "/opt/x",
            "/usrx",
            "/Users/other",
            "/Users/sam/Documents/a.txt",
            "/Users/sam/Library/Caches/foo",
            "/Users/sam/Library/Application Support/app",
            "/Users/sam/.local/share/app",
            "/Users/sam/.sshx",
        ];
        for path in allowed {
            assert!(!protected(path), "{path} should be removable");
        }
    }

    #[test]
    fn home_and_its_ancestors_have_reasons() {
        let home = Some(Path::new("/data/people/sam"));
        let reason = |p: &str| protected_reason(Path::new(p), home);
        assert_eq!(reason("/data/people/sam"), Some(HOME));
        assert_eq!(reason("/data/people"), Some(HOLDS_HOME));
        assert_eq!(reason("/data"), Some(HOLDS_HOME));
        assert_eq!(reason("/data/other"), None);
    }

    #[test]
    fn case_sensitivity_follows_the_platform() {
        let insensitive = cfg!(any(target_os = "macos", windows));
        assert_eq!(protected("/system/Library"), insensitive);
        assert_eq!(protected("/users/SAM/documents"), insensitive);
    }

    #[cfg(windows)]
    #[test]
    fn windows_folders() {
        for path in [
            r"C:\",
            r"C:\Windows\System32",
            r"d:\program files\x",
            r"\\?\C:\Program Files (x86)",
            r"C:\Users",
        ] {
            assert!(protected_reason(Path::new(path), None).is_some(), "{path}");
        }
        assert!(protected_reason(Path::new(r"C:\Users\sam\x"), None).is_none());
    }

    #[test]
    fn markable() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = SafetyContext::new(tmp.path(), None).unwrap();
        let root = ctx.root().to_path_buf();
        let sep = std::path::MAIN_SEPARATOR;
        let raw = |tail: &str| PathBuf::from(format!("{}{sep}{tail}", root.display()));

        assert_eq!(ctx.is_markable(Path::new("a/b")), Err(Refusal::NotAbsolute));
        for tail in [
            format!("a{sep}..{sep}b"),
            format!("a{sep}.{sep}b"),
            format!("a{sep}."),
            format!("a{sep}"),
        ] {
            assert_eq!(
                ctx.is_markable(&raw(&tail)),
                Err(Refusal::ParentTraversal),
                "{tail}"
            );
        }
        let mut sibling = root.clone().into_os_string();
        sibling.push("-sibling");
        assert_eq!(
            ctx.is_markable(Path::new(&sibling)),
            Err(Refusal::OutsideRoot)
        );
        assert_eq!(
            ctx.is_markable(root.parent().unwrap()),
            Err(Refusal::OutsideRoot)
        );
        assert_eq!(ctx.is_markable(&root), Err(Refusal::IsRoot));
        assert_eq!(ctx.is_markable(&root.join("file.txt")), Ok(()));
    }

    #[test]
    fn check_reports_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = SafetyContext::new(tmp.path(), None).unwrap();
        assert_eq!(ctx.check(&ctx.root().join("nope")), Err(Refusal::Missing));
    }
}
