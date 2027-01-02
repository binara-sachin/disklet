//! Mounted filesystems on Linux, from `/proc/self/mountinfo`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::{name_from, without_user, Mount};

#[cfg(target_os = "linux")]
pub(super) use super::ask_statvfs as ask;

/// Filesystems that are not disks: kernel interfaces, memory, and read-only images
/// such as snaps, which are always full.
const PSEUDO: [&str; 35] = [
    "autofs",
    "binfmt_misc",
    "bpf",
    "cgroup",
    "cgroup2",
    "configfs",
    "debugfs",
    "devfs",
    "devpts",
    "devtmpfs",
    "efivarfs",
    "erofs",
    "fuse.gvfsd-fuse",
    "fuse.lxcfs",
    "fuse.portal",
    "fuse.snapfuse",
    "fusectl",
    "hugetlbfs",
    "ima",
    "mqueue",
    "nsfs",
    "overlay",
    "proc",
    "pstore",
    "ramfs",
    "resctrl",
    "rootfs",
    "rpc_pipefs",
    "securityfs",
    "selinuxfs",
    "smackfs",
    "squashfs",
    "sysfs",
    "tmpfs",
    "tracefs",
];

#[cfg(target_os = "linux")]
pub(super) fn mounts(root: PathBuf) -> (Vec<Mount>, PathBuf) {
    let table = std::fs::read("/proc/self/mountinfo").unwrap_or_default();
    (parse(&table, &labels()), root)
}

/// The mounts in a `mountinfo` table, with names from `labels` by device.
fn parse(table: &[u8], labels: &HashMap<PathBuf, String>) -> Vec<Mount> {
    table
        .split(|&b| b == b'\n')
        .filter_map(|line| {
            // 36 35 98:0 /root /folder options optional... - type source options
            let mut fields = line.split(|&b| b == b' ');
            let id = fields.nth(2)?;
            let path = path_from(&unescape(fields.nth(1)?));
            let mut fields = fields.skip_while(|&f| f != b"-").skip(1);
            let kind = String::from_utf8_lossy(fields.next()?);
            let device = unescape(fields.next()?);
            let device = String::from_utf8_lossy(&device).into_owned();
            let label = labels.get(&resolved(Path::new(&device)));
            Some(Mount {
                name: label.cloned().unwrap_or_else(|| name_from(&path)),
                device: without_user(&device),
                path,
                id: String::from_utf8_lossy(id).into_owned(),
                hidden: PSEUDO.contains(&&*kind),
            })
        })
        .collect()
}

/// The device behind a link such as `/dev/mapper/home`. Other sources are left alone:
/// looking at them could touch the disk.
fn resolved(device: &Path) -> PathBuf {
    if device.starts_with("/dev") {
        if let Ok(path) = device.canonicalize() {
            return path;
        }
    }
    device.to_path_buf()
}

/// The labels of the disks, by device.
#[cfg(target_os = "linux")]
fn labels() -> HashMap<PathBuf, String> {
    use std::os::unix::ffi::OsStrExt;

    let Ok(entries) = std::fs::read_dir("/dev/disk/by-label") else {
        return HashMap::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let device = entry.path().canonicalize().ok()?;
            let label = unescape(entry.file_name().as_bytes());
            let label = String::from_utf8_lossy(&label).into_owned();
            Some((device, label))
        })
        .collect()
}

/// Undoes the escapes of `mountinfo`, as in `\040` for a space, and those of udev's
/// file names, as in `\x20`.
fn unescape(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut at = 0;
    while at < text.len() {
        let code = match text.get(at..at + 4) {
            Some([b'\\', b'x', digits @ ..]) => number(digits, 16),
            Some([b'\\', digits @ ..]) => number(digits, 8),
            _ => None,
        };
        out.push(code.unwrap_or(text[at]));
        at += if code.is_some() { 4 } else { 1 };
    }
    out
}

fn number(digits: &[u8], radix: u32) -> Option<u8> {
    u8::from_str_radix(std::str::from_utf8(digits).ok()?, radix).ok()
}

#[cfg(unix)]
fn path_from(bytes: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStrExt;
    PathBuf::from(std::ffi::OsStr::from_bytes(bytes))
}

// Only the tests get here, which run on every system.
#[cfg(not(unix))]
fn path_from(bytes: &[u8]) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::super::choose;
    use super::*;

    const TABLE: &str = "\
22 28 0:21 / /proc rw,nosuid shared:12 - proc proc rw
24 28 0:5 / /dev rw,nosuid shared:2 - devtmpfs udev rw,size=8000k
28 1 259:2 / / rw,relatime shared:1 - ext4 /dev/none-root rw
31 28 0:26 / /run rw,nosuid shared:5 - tmpfs tmpfs rw,size=1600k
40 28 7:1 / /snap/core/1 ro,nodev shared:20 - squashfs /dev/none-loop1 ro
41 28 259:1 / /boot/efi rw,relatime shared:30 - vfat /dev/none-efi rw
50 28 8:17 / /media/me/Backup\\040SSD rw,nosuid shared:40 master:3 - exfat /dev/none-usb rw
51 28 0:60 / /mnt/media rw,relatime shared:41 - cifs //me@nas/media rw,vers=3.0
52 28 259:2 /srv /mnt/bind rw,relatime - ext4 /dev/none-root rw
53 28 0:61 / /mnt/old rw,relatime - nfs4 nas:/export/old rw

broken line
";

    #[test]
    fn real_disks_are_picked_out_of_the_mount_table() {
        let labels = HashMap::from([(PathBuf::from("/dev/none-usb"), "Backups".to_string())]);
        let mounts = choose(parse(TABLE.as_bytes(), &labels), "/home/me".as_ref());
        let found: Vec<_> = mounts
            .iter()
            .map(|(m, scanned)| {
                let path = m.path.to_str().unwrap();
                (m.name.as_str(), m.device.as_str(), path, *scanned)
            })
            .collect();
        let expected = [
            ("System", "/dev/none-root", "/", true),
            ("efi", "/dev/none-efi", "/boot/efi", false),
            ("Backups", "/dev/none-usb", "/media/me/Backup SSD", false),
            ("media", "//nas/media", "/mnt/media", false),
            ("old", "nas:/export/old", "/mnt/old", false),
        ];
        assert_eq!(found, expected);
    }

    #[test]
    fn a_container_shows_its_overlay_when_it_is_scanned() {
        let table = b"1 0 0:50 / / rw - overlay overlay rw\n2 1 0:51 / /proc rw - proc proc rw\n";
        let mounts = choose(parse(table, &HashMap::new()), "/work".as_ref());
        assert_eq!(mounts.len(), 1);
        assert!(mounts[0].1);
    }

    #[test]
    fn escapes_are_undone() {
        assert_eq!(unescape(br"a\040b\134c"), br"a b\c");
        assert_eq!(unescape(br"end\04"), br"end\04");
        assert_eq!(unescape(br"My\x20Disk"), b"My Disk");
        assert_eq!(unescape(br"odd\xzz\x2"), br"odd\xzz\x2");
    }
}
