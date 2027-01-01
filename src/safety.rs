//! Decides which paths may be removed.
//!
//! Every rule here errs on the side of refusing. [`SafetyContext::is_markable`]
//! is a cheap lexical test for the UI; [`SafetyContext::check`] is the full test
//! that must pass immediately before anything is removed.

use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::LazyLock;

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
    /// Another user could swap a folder on the way to the item.
    SharedFolder,
    /// The item is no longer the kind of entry that was scanned.
    Changed,
    /// There is no safe way to move the item to the Trash.
    NoTrash,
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
            Refusal::SharedFolder => {
                f.write_str("others can write to this folder; see --allow-shared-folders")
            }
            Refusal::NoTrash => {
                f.write_str("it cannot go to the Trash from here; use permanent delete (D)")
            }
            Refusal::Changed => f.write_str("it changed since the scan; rescan and try again"),
        }
    }
}

impl std::error::Error for Refusal {}

/// Reason given for system folders.
pub const SYSTEM: &str = "system folder";
/// Reason given for the root of a filesystem.
pub const FILESYSTEM_ROOT: &str = "filesystem root";
const HOME: &str = "your home folder";
/// Reason given for the folders above the home folder.
pub const HOLDS_HOME: &str = "contains your home folder";
/// Reason given for home folders whose contents can still be removed.
pub const STANDARD: &str = "a standard folder in your home";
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
    "var/log",
    "private/var/log",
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
    "Users/Shared",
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
    "efi",
    "run",
    "srv",
    "nix",
];

/// Windows folders (under any drive) protected together with everything inside them.
const WINDOWS_SUBTREES: &[&str] = &[
    "Windows",
    "Program Files",
    "Program Files (x86)",
    "ProgramData",
    "$Recycle.Bin",
    "System Volume Information",
];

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
    "AppData",
    "AppData/Roaming",
    "AppData/Local",
    "AppData/LocalLow",
    "OneDrive",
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

/// A `/`-separated rule split into folded names.
type Rule = Vec<Vec<u8>>;

fn rule(spec: &str) -> Rule {
    spec.split('/').map(|name| fold(name.as_bytes())).collect()
}

fn split(specs: &[&str]) -> Vec<Rule> {
    specs.iter().map(|spec| rule(spec)).collect()
}

/// The rule tables above, split once.
struct Rules {
    system_subtrees: Vec<Rule>,
    system_exact: Vec<Rule>,
    windows_subtrees: Vec<Rule>,
    windows_exact: Vec<Rule>,
    home_exact: Vec<Rule>,
    home_subtrees: Vec<(Rule, &'static str)>,
    usr: Rule,
    usr_local: Rule,
    users: Rule,
    home: Rule,
}

static RULES: LazyLock<Rules> = LazyLock::new(|| Rules {
    system_subtrees: split(SYSTEM_SUBTREES),
    system_exact: split(SYSTEM_EXACT),
    windows_subtrees: split(WINDOWS_SUBTREES),
    windows_exact: split(WINDOWS_EXACT),
    home_exact: split(HOME_EXACT),
    home_subtrees: HOME_SUBTREES
        .iter()
        .map(|&(spec, reason)| (rule(spec), reason))
        .collect(),
    usr: rule("usr"),
    usr_local: rule("usr/local"),
    users: rule("Users"),
    home: rule("home"),
});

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
    if let Some((_, reason)) = RULES
        .home_subtrees
        .iter()
        .find(|(rule, _)| relative.starts_with(rule))
    {
        return Some(reason);
    }
    RULES
        .home_exact
        .iter()
        .any(|rule| relative == rule.as_slice())
        .then_some(STANDARD)
}

/// The home folder of whichever user `path` is in, going by the usual layouts:
/// `/Users/<name>`, `/home/<name>` and `<drive>:\Users\<name>`.
fn user_home(path: &Parts) -> Option<Parts> {
    let names = path.names.get(..2)?;
    let parent = &names[..1];
    let users = parent == RULES.users.as_slice();
    let found = if path.prefix.is_empty() {
        users || parent == RULES.home.as_slice()
    } else {
        users && path.prefix.ends_with(b":")
    };
    found.then(|| Parts {
        prefix: path.prefix.clone(),
        rooted: true,
        names: names.to_vec(),
    })
}

fn system_reason(path: &Parts) -> Option<&'static str> {
    let names = path.names.as_slice();
    if names.is_empty() {
        return Some(FILESYSTEM_ROOT);
    }
    let within = |rules: &[Rule]| rules.iter().any(|rule| names.starts_with(rule));
    let exactly = |rules: &[Rule]| rules.iter().any(|rule| names == rule.as_slice());
    // Only Windows paths have a prefix.
    if !path.prefix.is_empty() && (within(&RULES.windows_subtrees) || exactly(&RULES.windows_exact))
    {
        return Some(SYSTEM);
    }
    // Everything under `/usr` is protected except the contents of `/usr/local`.
    if names.starts_with(&RULES.usr) && !names.starts_with(&RULES.usr_local) {
        return Some(SYSTEM);
    }
    (within(&RULES.system_subtrees) || exactly(&RULES.system_exact)).then_some(SYSTEM)
}

/// Returns why `path` must never be removed, if so. Lexical only; `path` should be absolute.
pub fn protected_reason(path: &Path, home: Option<&Path>) -> Option<&'static str> {
    let path = parts(path);
    if !path.rooted {
        return None;
    }
    home.and_then(|home| home_reason(&path, &parts(home)))
        .or_else(|| system_reason(&path))
        .or_else(|| user_home(&path).and_then(|home| home_reason(&path, &home)))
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
    allow_shared_folders: bool,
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
        Ok(SafetyContext {
            root,
            homes,
            allow_shared_folders: false,
        })
    }

    /// Lets [`SafetyContext::check`] pass items in folders other users can write to.
    pub fn allow_shared_folders(mut self, allow: bool) -> SafetyContext {
        self.allow_shared_folders = allow;
        self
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
        let (real_parent, real) = self.resolve(path)?;
        if self.allow_shared_folders {
            return Ok(());
        }
        check_shared_folders(&real_parent, &real)
    }

    /// The test for `part`, a folder inside `item`, before it is deleted on its own.
    ///
    /// Stricter than [`SafetyContext::check`]: nothing from `item` down to `part` may have
    /// become a link, and folders others can write to are refused even if allowed for items.
    pub fn check_part(&self, item: &Path, part: &Path) -> Result<(), Refusal> {
        let inside = part.strip_prefix(item).map_err(|_| Refusal::OutsideRoot)?;
        let (real_parent, real) = self.resolve(part)?;
        let (Some(parent), Some(name)) = (item.parent(), item.file_name()) else {
            return Err(Refusal::OutsideRoot);
        };
        // The item's own name is not resolved, so an item that is now a link does not match.
        let real_item = parent
            .canonicalize()
            .map_err(|_| Refusal::EscapesViaSymlink)?
            .join(name);
        if real != real_item.join(inside) {
            return Err(Refusal::EscapesViaSymlink);
        }
        check_shared_folders(&real_parent, &real)
    }

    /// Every test but the one for shared folders. Returns the canonical parent of
    /// `path`, and `path` under it.
    fn resolve(&self, path: &Path) -> Result<(PathBuf, PathBuf), Refusal> {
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
        check_mount_point(&real_parent, &real)?;
        Ok((real_parent, real))
    }
}

/// Refuses an item if another user could swap any part of the way to it between
/// this check and the removal. `parent` is the canonical parent of `item`.
#[cfg(unix)]
fn check_shared_folders(parent: &Path, item: &Path) -> Result<(), Refusal> {
    use std::os::unix::fs::MetadataExt;

    let stat = |p: &Path| p.symlink_metadata().map_err(|_| Refusal::Missing);
    let (euid, egid) = (effective_uid(), effective_gid());
    // Under sudo, the person who ran it is trusted too.
    let sudo_uid = (euid == 0)
        .then(|| std::env::var("SUDO_UID").ok()?.parse::<u32>().ok())
        .flatten();
    let trusted = |uid: u32| uid == euid || uid == 0 || Some(uid) == sudo_uid;
    let mut next = item;
    for dir in parent.ancestors() {
        let meta = stat(dir)?;
        if !trusted(meta.uid()) {
            return Err(Refusal::SharedFolder);
        }
        let mode = meta.mode();
        // Members of these groups are trusted: root's group, the macOS admin group (its
        // members can become root anyway), and, outside macOS, our own group unless we
        // are root. The latter assumes user-private groups on Linux.
        let gid = meta.gid();
        let trusted_group = gid == 0
            || (cfg!(target_os = "macos") && gid == 80)
            || (gid == egid && euid != 0 && !cfg!(target_os = "macos"));
        let open = mode & 0o002 != 0 || (mode & 0o020 != 0 && !trusted_group);
        // In a sticky folder only an entry's owner (or the folder's) can replace it.
        if open && (mode & 0o1000 == 0 || !trusted(stat(next)?.uid())) {
            return Err(Refusal::SharedFolder);
        }
        next = dir;
    }
    Ok(())
}

#[cfg(not(unix))]
fn check_shared_folders(_parent: &Path, _item: &Path) -> Result<(), Refusal> {
    Ok(())
}

#[cfg(unix)]
fn effective_uid() -> u32 {
    // SAFETY: `geteuid` takes no arguments, cannot fail and touches no memory of ours.
    unsafe { libc::geteuid() }
}

#[cfg(unix)]
fn effective_gid() -> u32 {
    // SAFETY: `getegid` takes no arguments, cannot fail and touches no memory of ours.
    unsafe { libc::getegid() }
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
            "/Users/other",
            "/Users/Shared",
            "/efi",
            "/run",
            "/srv",
            "/nix",
            "/var/log",
            "/var/log/x",
            "/private/var/log/x",
            "/Users/sam/AppData",
            "/Users/sam/AppData/Roaming",
            "/Users/sam/AppData/Local",
            "/Users/sam/AppData/LocalLow",
            "/Users/sam/OneDrive",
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
            "/Users/Shared/x",
            "/Users/other/project",
            "/srv/x",
            "/Users/sam/AppData/Local/Temp",
            "/Users/sam/OneDrive/x",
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
    fn every_users_home_gets_the_home_rules() {
        let reason = |p: &str| protected_reason(Path::new(p), Some(Path::new("/root")));
        for path in [
            "/home/alice",
            "/home/alice/Documents",
            "/home/alice/.ssh/x",
            "/Users/other/Library/Keychains/x",
        ] {
            assert!(reason(path).is_some(), "{path}");
        }
        assert_eq!(reason("/home/alice/project/target"), None);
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
            r"C:\ProgramData\x",
            r"C:\$Recycle.Bin\x",
            r"C:\System Volume Information",
            r"C:\Users\other",
            r"C:\Users\other\AppData\Local",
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

    #[cfg(unix)]
    #[test]
    fn folders_others_can_write_to_are_refused() {
        use std::os::unix::fs::PermissionsExt;

        let tmp = tempfile::tempdir().unwrap();
        let ctx = SafetyContext::new(tmp.path(), None).unwrap();
        let shared = ctx.root().join("shared");
        std::fs::create_dir_all(shared.join("sub")).unwrap();
        let item = shared.join("sub/file");
        std::fs::write(&item, b"x").unwrap();
        let chmod = |mode| {
            std::fs::set_permissions(&shared, std::fs::Permissions::from_mode(mode)).unwrap()
        };

        chmod(0o755);
        assert_eq!(ctx.check(&item), Ok(()));
        chmod(0o777);
        let open = ctx.check(&item);
        let allowed = ctx.clone().allow_shared_folders(true).check(&item);
        chmod(0o1777);
        let sticky = ctx.check(&item);
        chmod(0o755);
        assert_eq!(allowed, Ok(()));
        assert_eq!(open, Err(Refusal::SharedFolder));
        assert_eq!(sticky, Ok(()));
    }

    #[test]
    fn parts_are_real_folders_inside_the_item() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = SafetyContext::new(tmp.path(), None).unwrap();
        let item = ctx.root().join("item");
        let part = item.join("a/b");
        std::fs::create_dir_all(&part).unwrap();
        let other = ctx.root().join("other");
        std::fs::create_dir(&other).unwrap();

        assert_eq!(ctx.check_part(&item, &part), Ok(()));
        assert_eq!(ctx.check_part(&item, &other), Err(Refusal::OutsideRoot));
    }

    #[cfg(unix)]
    #[test]
    fn a_part_of_an_item_that_became_a_link_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = SafetyContext::new(tmp.path(), None).unwrap();
        let other = ctx.root().join("other");
        std::fs::create_dir_all(other.join("sub")).unwrap();
        let item = ctx.root().join("item");
        std::os::unix::fs::symlink(&other, &item).unwrap();

        assert_eq!(
            ctx.check_part(&item, &item.join("sub")),
            Err(Refusal::EscapesViaSymlink)
        );
    }

    #[test]
    fn check_reports_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = SafetyContext::new(tmp.path(), None).unwrap();
        assert_eq!(ctx.check(&ctx.root().join("nope")), Err(Refusal::Missing));
    }
}
