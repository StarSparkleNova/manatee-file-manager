//! Mounted filesystems and removable devices, read from /proc/self/mounts.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

// ---------------------------------------------------------------------------
// Mount discovery
// ---------------------------------------------------------------------------

/// A user-visible mount: a data partition, removable drive or network share.
#[derive(Clone, Debug)]
pub struct Mount {
    pub device: String,
    pub path: PathBuf,
    pub label: String,
    pub icon: String,
    pub removable: bool,
    pub network: bool,
}

/// Enumerate interesting mounts by parsing `/proc/self/mounts`.
///
/// Pseudo filesystems, boot partitions and the long tail of system mounts are
/// filtered out; what remains is the root, home, removable media, GVfs network
/// shares and real data partitions. The result is sorted root → removable →
/// data → network.
pub fn list() -> Vec<Mount> {
    let mut mounts = Vec::new();
    let Ok(text) = fs::read_to_string("/proc/self/mounts") else {
        return mounts;
    };
    let home = dirs::home_dir();
    let uid = unsafe { libc::getuid() };
    let gvfs_prefix = format!("/run/user/{uid}/gvfs");

    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let Some(device) = parts.next() else { continue };
        let Some(mountpoint) = parts.next() else {
            continue;
        };
        let Some(fstype) = parts.next() else { continue };
        let mountpoint = unescape(mountpoint);
        let path = PathBuf::from(&mountpoint);

        if is_pseudo(fstype) {
            continue;
        }
        if mountpoint == "/boot"
            || mountpoint.starts_with("/boot/")
            || mountpoint.starts_with("/sys")
            || mountpoint.starts_with("/proc")
            || mountpoint.starts_with("/dev")
        {
            continue;
        }

        let is_gvfs = mountpoint.starts_with(&gvfs_prefix) || fstype == "fuse.gvfsd-fuse";
        let removable = mountpoint.starts_with("/run/media/") || mountpoint.starts_with("/media/");
        let is_root = mountpoint == "/";
        let is_home = home.as_deref() == Some(path.as_path());

        if !is_root && !is_home && !removable && !is_gvfs {
            // Only show data filesystems and network mounts, not the long tail of
            // system mounts that most users never browse.
            let looks_like_data = device.starts_with("/dev/")
                && matches!(
                    fstype,
                    "ext2"
                        | "ext3"
                        | "ext4"
                        | "xfs"
                        | "btrfs"
                        | "f2fs"
                        | "vfat"
                        | "exfat"
                        | "ntfs"
                        | "ntfs3"
                        | "iso9660"
                        | "udf"
                );
            if !looks_like_data {
                continue;
            }
        }

        let (label, icon) = if is_root {
            ("File System".to_string(), "drive-harddisk")
        } else if is_home {
            ("Home".to_string(), "drive-harddisk")
        } else if is_gvfs {
            (gvfs_label(&mountpoint), "network-workgroup")
        } else {
            let label = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| device.to_string());
            let icon = if fstype == "iso9660" || fstype == "udf" {
                "media-optical"
            } else if removable {
                "drive-removable-media"
            } else {
                "drive-harddisk"
            };
            (label, icon)
        };

        if mounts.iter().any(|m: &Mount| m.path == path) {
            continue;
        }

        mounts.push(Mount {
            device: device.to_string(),
            path,
            label,
            icon: icon.to_string(),
            removable,
            network: is_gvfs || matches!(fstype, "nfs" | "nfs4" | "cifs" | "smb3" | "fuse.sshfs"),
        });
    }

    mounts.sort_by(|a, b| {
        let rank = |m: &Mount| {
            if m.path == Path::new("/") {
                0
            } else if m.removable {
                1
            } else if m.network {
                3
            } else {
                2
            }
        };
        rank(a)
            .cmp(&rank(b))
            .then_with(|| a.label.to_lowercase().cmp(&b.label.to_lowercase()))
    });
    mounts
}

/// Filesystems that never represent user data.
fn is_pseudo(fstype: &str) -> bool {
    matches!(
        fstype,
        "proc"
            | "sysfs"
            | "devtmpfs"
            | "devpts"
            | "tmpfs"
            | "ramfs"
            | "cgroup"
            | "cgroup2"
            | "pstore"
            | "securityfs"
            | "debugfs"
            | "tracefs"
            | "configfs"
            | "fusectl"
            | "mqueue"
            | "hugetlbfs"
            | "bpf"
            | "autofs"
            | "rpc_pipefs"
            | "nsfs"
            | "efivarfs"
            | "selinuxfs"
            | "binfmt_misc"
            | "squashfs"
            | "overlay"
            | "fuse.portal"
            | "fuse.doc"
    )
}

/// Decode `/proc` octal escapes (e.g. `\040`) into a real path.
fn unescape(input: &str) -> String {
    // Mount points are byte strings with octal escapes; decode to bytes first
    // so non-ASCII UTF-8 paths are not mangled.
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 3 < bytes.len() {
            let octal = &input[i + 1..i + 4];
            if let Ok(value) = u8::from_str_radix(octal, 8) {
                out.push(value);
                i += 4;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Turn a GVfs mount directory name into a friendly `scheme: host` label.
fn gvfs_label(mountpoint: &str) -> String {
    let name = mountpoint
        .rsplit('/')
        .next()
        .unwrap_or(mountpoint)
        .to_string();
    if let Some((scheme, rest)) = name.split_once(':') {
        let host = rest
            .split(',')
            .next()
            .unwrap_or(rest)
            .trim_start_matches("host=");
        return format!("{scheme}: {host}");
    }
    name
}

// ---------------------------------------------------------------------------
// Ejection
// ---------------------------------------------------------------------------

/// Unmount a removable device or disconnect a network share.
pub fn eject(mount: &Mount) -> std::io::Result<String> {
    if mount.device.starts_with("/dev/") {
        let output = Command::new("udisksctl")
            .args(["unmount", "-b", &mount.device])
            .output()?;
        if output.status.success() {
            Ok(format!("Unmounted {}", mount.label))
        } else {
            Err(std::io::Error::new(
                std::io::ErrorKind::Other,
                String::from_utf8_lossy(&output.stderr).trim().to_string(),
            ))
        }
    } else if mount.network {
        let output = Command::new("gio")
            .args(["mount", "-u", &mount.path.to_string_lossy()])
            .output()?;
        if output.status.success() {
            Ok(format!("Disconnected {}", mount.label))
        } else {
            Err(std::io::Error::new(
                std::io::ErrorKind::Other,
                String::from_utf8_lossy(&output.stderr).trim().to_string(),
            ))
        }
    } else {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "This location cannot be ejected",
        ))
    }
}

/// The most specific mount containing `path`.
#[allow(dead_code)]
pub fn device_for_path(path: &Path) -> Option<Mount> {
    list()
        .into_iter()
        .filter(|m| path.starts_with(&m.path))
        .max_by_key(|m| m.path.components().count())
}
