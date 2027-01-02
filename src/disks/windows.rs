//! Mounted volumes on Windows: drive letters, network drives, and volumes mounted on
//! a folder.

use std::io;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::Storage::FileSystem::{
    FindFirstVolumeW, FindNextVolumeW, FindVolumeClose, GetDiskFreeSpaceExW, GetLogicalDrives,
    GetVolumeInformationW, GetVolumePathNamesForVolumeNameW, QueryDosDeviceW,
};
use windows_sys::Win32::System::Diagnostics::Debug::{SetThreadErrorMode, SEM_FAILCRITICALERRORS};

use crate::fmt::strip_verbatim;

use super::{share_of_device, share_of_path, Answer, Mount, Space};

pub(super) fn mounts(root: PathBuf) -> (Vec<Mount>, PathBuf) {
    let mut mounts = letters();
    mounts.extend(folders());
    // A folder on a network drive is named by its share, not by the drive's letter.
    let Some(share) = share_of_path(&root.to_string_lossy()) else {
        return (mounts, strip_verbatim(root));
    };
    let drive = mounts
        .iter()
        .find(|m| m.device.eq_ignore_ascii_case(&share));
    let path = drive.map_or_else(|| PathBuf::from(&share), |m| m.path.clone());
    if drive.is_none() {
        mounts.push(Mount {
            name: share.rsplit('\\').next().unwrap_or_default().into(),
            device: share.clone(),
            id: share,
            path: path.clone(),
            hidden: false,
        });
    }
    (mounts, path)
}

/// The drives with a letter, network drives included.
fn letters() -> Vec<Mount> {
    // SAFETY: the call takes nothing and returns a bit per letter.
    let drives = unsafe { GetLogicalDrives() };
    (b'A'..=b'Z')
        .enumerate()
        .filter(|(i, _)| drives & (1 << i) != 0)
        .filter_map(|(_, letter)| {
            let drive = format!("{}:", char::from(letter));
            let target = device_of(&drive)?;
            // A folder that `subst` gave a letter.
            if target.starts_with(r"\??\") {
                return None;
            }
            let device = share_of_device(&target)
                .unwrap_or_else(|| target.trim_start_matches(r"\Device\").to_string());
            Some(Mount {
                path: format!(r"{drive}\").into(),
                name: drive,
                device,
                id: target,
                ..Mount::default()
            })
        })
        .collect()
}

/// The local volumes mounted on a folder.
fn folders() -> Vec<Mount> {
    let mut found = Vec::new();
    let mut name = [0u16; 128];
    // SAFETY: the buffer is as long as the call is told.
    let search = unsafe { FindFirstVolumeW(name.as_mut_ptr(), name.len() as u32) };
    if search == INVALID_HANDLE_VALUE {
        return found;
    }
    loop {
        let volume = text(&name);
        for path in folders_of(&name) {
            // Drives with a letter are listed already.
            if path.components().count() <= 2 {
                continue;
            }
            let id = device_of(volume.trim_start_matches(r"\\?\").trim_end_matches('\\'));
            let id = id.unwrap_or_else(|| volume.clone());
            found.push(Mount {
                name: path
                    .file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
                device: id.trim_start_matches(r"\Device\").to_string(),
                id,
                path,
                ..Mount::default()
            });
        }
        // SAFETY: the search is open and the buffer is as long as the call is told.
        if unsafe { FindNextVolumeW(search, name.as_mut_ptr(), name.len() as u32) } == 0 {
            break;
        }
    }
    // SAFETY: the search is open and not used again.
    unsafe { FindVolumeClose(search) };
    found
}

/// The folders, drive roots included, that the volume called `name` is mounted on.
fn folders_of(name: &[u16]) -> Vec<PathBuf> {
    let mut list = vec![0u16; 4096];
    let mut length = 0;
    // SAFETY: the name ends in a zero, and the buffer is as long as the call is told.
    let found = unsafe {
        GetVolumePathNamesForVolumeNameW(
            name.as_ptr(),
            list.as_mut_ptr(),
            list.len() as u32,
            &mut length,
        )
    };
    if found == 0 {
        return Vec::new();
    }
    list.split(|&unit| unit == 0)
        .take_while(|path| !path.is_empty())
        .map(|path| PathBuf::from(String::from_utf16_lossy(path)))
        .collect()
}

/// What a drive such as `C:` stands for, as in `\Device\HarddiskVolume3`.
fn device_of(name: &str) -> Option<String> {
    let mut target = vec![0u16; 2048];
    // SAFETY: the name ends in a zero, and the buffer is as long as the call is told.
    let length = unsafe {
        QueryDosDeviceW(
            wide(name).as_ptr(),
            target.as_mut_ptr(),
            target.len() as u32,
        )
    };
    (length != 0).then(|| text(&target))
}

pub(super) fn ask(path: &Path) -> io::Result<Answer> {
    // SAFETY: the call changes this thread only. Without it, a drive without a disk can
    // open a dialog that asks for one.
    unsafe { SetThreadErrorMode(SEM_FAILCRITICALERRORS, null_mut()) };
    let mut root = path.to_string_lossy().into_owned();
    if !root.ends_with('\\') {
        root.push('\\');
    }
    let root = wide(&root);
    let (mut available, mut total, mut free) = (0u64, 0u64, 0u64);
    // SAFETY: the path ends in a zero, and the numbers outlive the call.
    let found =
        unsafe { GetDiskFreeSpaceExW(root.as_ptr(), &mut available, &mut total, &mut free) };
    if found == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut label = [0u16; 261];
    // SAFETY: the path ends in a zero, the buffer is as long as the call is told, and
    // the results that are not wanted may be null.
    let labelled = unsafe {
        GetVolumeInformationW(
            root.as_ptr(),
            label.as_mut_ptr(),
            label.len() as u32,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
            0,
        )
    };
    let label = text(&label);
    Ok(Answer {
        space: Space {
            total,
            used: total.saturating_sub(free),
            available,
        },
        label: (labelled != 0 && !label.is_empty()).then_some(label),
    })
}

/// `text` as the system takes it, with a zero at the end.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// The text in `buffer` up to the first zero.
fn text(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|&unit| unit == 0);
    String::from_utf16_lossy(&buffer[..end.unwrap_or(buffer.len())])
}
