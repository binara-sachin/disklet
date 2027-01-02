//! Mounted volumes on macOS, from `getfsstat`, which `getmntinfo` wraps.

use std::ffi::{CStr, CString, OsStr};
use std::io;
use std::mem::MaybeUninit;
use std::os::raw::{c_char, c_int};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use super::{name_from, without_user, Answer, Mount, Space};

/// The volume with the user's files. It shares its space with the system volume on
/// `/`, which shows its folders, so the two are one disk to the user.
const DATA_VOLUME: &str = "/System/Volumes/Data";

pub(super) fn mounts(root: PathBuf) -> (Vec<Mount>, PathBuf) {
    let mut mounts: Vec<Mount> = statfs_list()
        .iter()
        .map(|stat| {
            let path = PathBuf::from(OsStr::from_bytes(bytes(&stat.f_mntonname)));
            let device = String::from_utf8_lossy(bytes(&stat.f_mntfromname)).into_owned();
            Mount {
                name: name_from(&path),
                device: without_user(&device),
                path,
                id: device,
                hidden: stat.f_flags & libc::MNT_DONTBROWSE as u32 != 0,
            }
        })
        .collect();
    let data = mounts
        .iter()
        .position(|m| m.path == Path::new(DATA_VOLUME))
        .map(|i| mounts.remove(i));
    if let Some(system) = mounts.iter_mut().find(|m| m.path == Path::new("/")) {
        if let Some(name) = system_name() {
            system.name = name;
        }
        if let Some(data) = data {
            system.device = data.device;
        }
    }
    // The same folder by its path from `/`.
    let root = match root.strip_prefix(DATA_VOLUME) {
        Ok(rest) => Path::new("/").join(rest),
        Err(_) => root,
    };
    (mounts, root)
}

/// The name of the startup disk: `/Volumes` holds a link with that name to `/`.
fn system_name() -> Option<String> {
    let entries = std::fs::read_dir("/Volumes").ok()?;
    // Only links are looked at, so no volume is touched.
    let link = entries.flatten().find(|entry| {
        entry.file_type().is_ok_and(|t| t.is_symlink())
            && std::fs::read_link(entry.path()).is_ok_and(|to| to == Path::new("/"))
    })?;
    Some(link.file_name().to_string_lossy().into_owned())
}

/// Every mount, as the system last knew it. Does not wait for any disk.
fn statfs_list() -> Vec<libc::statfs> {
    // SAFETY: without a buffer the call only counts the mounts.
    let count = unsafe { libc::getfsstat(std::ptr::null_mut(), 0, libc::MNT_NOWAIT) };
    // Room for a few that are mounted in between.
    let room = usize::try_from(count).unwrap_or(0) + 8;
    let mut list: Vec<libc::statfs> = Vec::with_capacity(room);
    let size = c_int::try_from(room * size_of::<libc::statfs>()).unwrap_or(0);
    // SAFETY: the buffer holds `size` bytes, and the call writes whole entries.
    let filled = unsafe { libc::getfsstat(list.as_mut_ptr(), size, libc::MNT_NOWAIT) };
    let filled = usize::try_from(filled).unwrap_or(0).min(room);
    // SAFETY: the call filled this many entries, and there is room for them.
    unsafe { list.set_len(filled) };
    list
}

/// The bytes of a C string in a fixed buffer.
fn bytes(text: &[c_char]) -> &[u8] {
    // SAFETY: `c_char` and `u8` have the same size and any value is valid.
    let text = unsafe { std::slice::from_raw_parts(text.as_ptr().cast::<u8>(), text.len()) };
    CStr::from_bytes_until_nul(text).map_or(text, CStr::to_bytes)
}

// `statvfs` counts blocks in 32 bits here, too few for a large disk.
pub(super) fn ask(path: &Path) -> io::Result<Answer> {
    let path = CString::new(path.as_os_str().as_bytes())?;
    let mut stat = MaybeUninit::<libc::statfs>::uninit();
    // SAFETY: the path is a C string and `stat` has room for the result.
    if unsafe { libc::statfs(path.as_ptr(), stat.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the call succeeded, so it filled `stat`.
    let stat = unsafe { stat.assume_init() };
    let size = |blocks: u64| blocks.saturating_mul(u64::from(stat.f_bsize));
    Ok(Answer {
        space: Space {
            total: size(stat.f_blocks),
            used: size(stat.f_blocks.saturating_sub(stat.f_bfree)),
            available: size(stat.f_bavail),
        },
        label: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_startup_disk_stands_for_its_hidden_volumes() {
        let (mounts, root) = mounts("/System/Volumes/Data/Users".into());
        assert_eq!(root, Path::new("/Users"));
        let system = mounts.iter().find(|m| m.path == Path::new("/")).unwrap();
        assert!(system.device.starts_with("/dev/"), "{system:?}");
        assert!(!system.hidden);
        assert!(mounts.iter().all(|m| m.path != Path::new(DATA_VOLUME)));
        assert!(mounts
            .iter()
            .any(|m| m.hidden && m.path.starts_with("/dev")));
    }
}
