//! Drives and file identity on Linux. Windows has letters and volume numbers.
//! Here a drive is a folder where people keep files. Its number comes from the
//! ID of the file system, so it stays the same after a restart or in another
//! USB port. Device numbers do not.
use anyhow::{Context, Result, ensure};
use std::{
    ffi::OsString,
    fs::{self, File},
    os::{
        fd::AsRawFd,
        unix::{
            ffi::OsStringExt,
            fs::{FileTypeExt, MetadataExt},
        },
    },
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

struct Mount {
    id: u64,
    path: PathBuf,
    kind: String,
    source: PathBuf,
}
pub(crate) struct Drive {
    pub path: PathBuf,
    pub number: u32,
    pub label: String,
    pub format: &'static str,
}

// Local file systems. Network folders and system folders are not drives.
const LOCAL: &[&str] = &[
    "ext2", "ext3", "ext4", "btrfs", "xfs", "f2fs", "bcachefs", "zfs", "jfs", "nilfs2", "ntfs",
    "ntfs3", "fuseblk", "exfat", "vfat",
];
const SYSTEM: &[&str] = &[
    "/boot", "/dev", "/efi", "/etc", "/nix", "/opt", "/ostree", "/proc", "/root", "/run", "/snap",
    "/sys", "/sysroot", "/tmp", "/usr", "/var",
];

// The kernel writes spaces and other separators as three octal digits.
fn unescape(raw: &[u8]) -> PathBuf {
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while let Some(&byte) = raw.get(i) {
        if byte == b'\\'
            && let Some(digits) = raw.get(i + 1..i + 4)
            && digits.iter().all(|d| (b'0'..=b'7').contains(d))
        {
            out.push(digits.iter().fold(0u8, |n, d| n.wrapping_mul(8) + d - b'0'));
            i += 4;
        } else {
            out.push(byte);
            i += 1;
        }
    }
    PathBuf::from(OsString::from_vec(out))
}
fn parse(table: &[u8]) -> Vec<Mount> {
    table
        .split(|&b| b == b'\n')
        .filter_map(|line| {
            let fields: Vec<_> = line.split(|&b| b == b' ').collect();
            // Optional fields end with a single dash.
            let end = 6 + fields.get(6..)?.iter().position(|f| f == b"-")?;
            Some(Mount {
                id: std::str::from_utf8(fields[0]).ok()?.parse().ok()?,
                path: unescape(fields[4]),
                kind: String::from_utf8_lossy(fields.get(end + 1)?).into_owned(),
                source: unescape(fields.get(end + 2)?),
            })
        })
        .collect()
}
fn mounts() -> Vec<Mount> {
    parse(&fs::read("/proc/self/mountinfo").unwrap_or_default())
}
fn holding(file: &File) -> Option<Mount> {
    let info = fs::read_to_string(format!("/proc/self/fdinfo/{}", file.as_raw_fd())).ok()?;
    let id: u64 = info
        .lines()
        .find_map(|l| l.strip_prefix("mnt_id:"))?
        .trim()
        .parse()
        .ok()?;
    // The newest mount wins, as it does for the kernel.
    mounts().into_iter().rfind(|m: &Mount| m.id == id)
}

// udev keeps one link for each ID and each label.
fn link_name(list: &str, source: &Path) -> Option<String> {
    let block = |path: &Path| {
        let meta = fs::metadata(path).ok()?;
        meta.file_type().is_block_device().then(|| meta.rdev())
    };
    let device = block(source)?;
    fs::read_dir(list).ok()?.flatten().find_map(|link| {
        (block(&link.path()) == Some(device))
            .then(|| link.file_name().to_string_lossy().into_owned())
    })
}
fn uuid(source: &Path) -> Option<String> {
    link_name("/dev/disk/by-uuid", source).or_else(|| {
        // Btrfs can use several disks, but only one of them has the link.
        let disk = source.canonicalize().ok()?;
        let list = fs::read_dir("/sys/fs/btrfs").ok()?.flatten();
        list.map(|e| e.path())
            .find(|p| {
                p.join("devices")
                    .join(disk.file_name().unwrap_or_default())
                    .exists()
            })
            .and_then(|p| Some(p.file_name()?.to_str()?.to_owned()))
    })
}
fn label(source: &Path) -> Option<String> {
    let name = link_name("/dev/disk/by-label", source)?;
    let mut parts = name.split("\\x");
    let mut out = parts.next()?.to_owned();
    for part in parts {
        let code = part.get(..2).and_then(|h| u8::from_str_radix(h, 16).ok());
        match code.filter(u8::is_ascii) {
            Some(c) => {
                out.push(c as char);
                out.push_str(&part[2..]);
            }
            None => out.push_str(part),
        }
    }
    Some(out.chars().filter(|c| !c.is_control()).take(64).collect())
}
fn inner_id(file: &File) -> u64 {
    rustix::fs::fstatvfs(file).map_or(0, |info| info.f_fsid)
}
// These keep their ID on the disk. Others report the device number instead.
fn own_id(kind: &str) -> bool {
    matches!(
        kind,
        "ext2" | "ext3" | "ext4" | "btrfs" | "f2fs" | "bcachefs" | "zfs"
    )
}
fn number(mount: &Mount, file: &File) -> u32 {
    let id = uuid(&mount.source).unwrap_or_else(|| {
        if own_id(&mount.kind) {
            format!("{} {}", mount.kind, inner_id(file))
        } else {
            format!("{} {}", mount.kind, mount.source.display())
        }
    });
    let hash = blake3::hash(id.as_bytes());
    let bytes = hash.as_bytes();
    // Zero stands for an unknown drive.
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]).max(1)
}
fn exfat(mount: &Mount) -> bool {
    // Older systems use one name for all drives that run outside the kernel.
    mount.kind == "exfat"
        || mount.kind == "fuseblk" && uuid(&mount.source).is_some_and(|id| id.len() == 9)
}

pub(crate) fn file_id(file: &File) -> Option<String> {
    let meta = file.metadata().ok()?;
    let mount = holding(file)?;
    let (part, node) = if exfat(&mount) || matches!(mount.kind.as_str(), "vfat" | "msdos") {
        // These have no file numbers. Linux makes up a new one whenever it
        // reads the file again. The time of creation stays with the file, and
        // the disk keeps it in steps of ten milliseconds.
        let made = meta.created().ok()?.duration_since(UNIX_EPOCH).ok()?;
        (0, u64::try_from(made.as_millis() / 10).ok()?)
    } else if mount.kind == "btrfs" {
        // Each subvolume counts its files from the start.
        (inner_id(file), meta.ino())
    } else {
        (0, meta.ino())
    };
    (node != 0).then(|| format!("{}-{part}-{node}", number(&mount, file)))
}

fn for_people(path: &Path) -> bool {
    path.starts_with("/run/media")
        || path != Path::new("/") && !SYSTEM.iter().any(|dir| path.starts_with(dir))
}
fn describe(path: PathBuf) -> Option<Drive> {
    let folder = File::open(&path).ok()?;
    let mount = holding(&folder)?;
    let format = match mount.kind.as_str() {
        _ if exfat(&mount) => "exFAT",
        "ntfs" | "ntfs3" | "fuseblk" => "NTFS",
        "vfat" | "msdos" => "FAT32",
        "ext2" => "ext2",
        "ext3" => "ext3",
        "ext4" => "ext4",
        "btrfs" => "Btrfs",
        "xfs" => "XFS",
        "f2fs" => "F2FS",
        "zfs" => "ZFS",
        "bcachefs" => "bcachefs",
        "jfs" => "JFS",
        "nilfs2" => "NILFS2",
        _ => "unknown",
    };
    Some(Drive {
        number: number(&mount, &folder),
        label: label(&mount.source).unwrap_or_default(),
        format,
        path,
    })
}
/// The home folder first, then each other connected drive once.
pub(crate) fn list() -> Vec<Drive> {
    let home = std::env::home_dir().and_then(|p| p.canonicalize().ok());
    let mut found: Vec<Drive> = Vec::new();
    let others = mounts()
        .into_iter()
        .filter(|m| LOCAL.contains(&m.kind.as_str()) && for_people(&m.path))
        .map(|m| m.path);
    for path in home.into_iter().chain(others) {
        // Names that are not plain text cannot go through the pages.
        if path.to_str().is_some()
            && let Some(drive) = describe(path)
            && !found.iter().any(|known| known.number == drive.number)
        {
            found.push(drive);
        }
    }
    found
}
pub(crate) fn number_of(path: &Path) -> Option<u32> {
    let folder = File::open(path).ok()?;
    Some(number(&holding(&folder)?, &folder))
}

// The app keeps its files on drives of this PC, as on Windows.
const REMOTE: &[&str] = &[
    "9p",
    "afs",
    "ceph",
    "cifs",
    "coda",
    "davfs",
    "glusterfs",
    "ncpfs",
    "nfs",
    "nfs4",
    "smb3",
    "smbfs",
];
/// A folder of this PC that is still there after a restart. It does not have to
/// exist yet.
pub(crate) fn check(path: &Path) -> Result<()> {
    let table = mounts();
    let kind = table
        .iter()
        .filter(|m| path.starts_with(&m.path))
        .max_by_key(|m| m.path.components().count())
        .map(|m| m.kind.strip_prefix("fuse.").unwrap_or(&m.kind))
        .context("Choose a connected local drive.")?;
    ensure!(
        !REMOTE.contains(&kind)
            && !["sshfs", "rclone", "gvfs", "s3fs", "curlftpfs"]
                .iter()
                .any(|name| kind.starts_with(name)),
        "Choose a drive of this PC. Network folders are not supported."
    );
    ensure!(
        !["tmpfs", "ramfs", "devtmpfs", "proc", "sysfs"].contains(&kind),
        "Choose another folder. This one is only kept in memory and is empty after a restart."
    );
    Ok(())
}
/// These answer from memory even when a program asks for the disk itself.
pub(crate) fn reads_directly(file: &File) -> bool {
    holding(file).is_some_and(|m| !matches!(m.kind.as_str(), "fuseblk" | "zfs" | "tmpfs"))
}

/// The disk behind a folder, as its folder below /sys/dev/block.
pub(crate) fn device(path: &Path) -> Option<PathBuf> {
    let mount = holding(&File::open(path).ok()?)?;
    let meta = fs::metadata(&mount.source).ok()?;
    if !meta.file_type().is_block_device() {
        return None;
    }
    let (major, minor) = (
        rustix::fs::major(meta.rdev()),
        rustix::fs::minor(meta.rdev()),
    );
    fs::canonicalize(format!("/sys/dev/block/{major}:{minor}")).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::ffi::OsStrExt;

    #[test]
    fn mount_table_with_spaces_and_optional_fields() {
        let table = b"24 30 0:22 / /proc rw,nosuid shared:12 - proc proc rw\n\
36 35 8:17 / /media/sam/My\\040Drive\\134x rw master:1 shared:9 - exfat /dev/sdb1 rw\n\
40 35 0:45 /home /home rw,relatime - btrfs /dev/nvme0n1p2 rw,subvol=/home\n\
broken line\n";
        let all = parse(table);
        assert_eq!(all.len(), 3);
        assert_eq!(all[1].id, 36);
        assert_eq!(all[1].path, Path::new("/media/sam/My Drive\\x"));
        assert_eq!(
            (all[1].kind.as_str(), all[1].source.as_path()),
            ("exfat", Path::new("/dev/sdb1"))
        );
        assert_eq!(all[2].path, Path::new("/home"));
    }
    #[test]
    fn system_folders_are_not_drives() {
        for path in [
            "/",
            "/boot/efi",
            "/snap/core",
            "/var/lib/docker",
            "/run/user",
        ] {
            assert!(!for_people(Path::new(path)), "{path}");
        }
        for path in [
            "/home",
            "/mnt/data",
            "/media/sam/USB",
            "/run/media/sam/USB",
            "/data",
        ] {
            assert!(for_people(Path::new(path)), "{path}");
        }
    }
    #[test]
    fn identity_follows_the_file_and_not_its_name() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        fs::write(&a, b"one")?;
        let first = file_id(&File::open(&a)?).unwrap();
        fs::rename(&a, &b)?;
        assert_eq!(file_id(&File::open(&b)?).unwrap(), first);
        fs::write(&a, b"two")?;
        assert_ne!(file_id(&File::open(&a)?).unwrap(), first);
        let folder = file_id(&File::open(dir.path())?).unwrap();
        assert_eq!(folder.split('-').next(), first.split('-').next());
        assert_eq!(
            number_of(dir.path()).unwrap().to_string(),
            first.split('-').next().unwrap()
        );
        Ok(())
    }
    #[test]
    fn home_comes_first_and_no_drive_twice() {
        let all = list();
        if let Some(home) = std::env::home_dir().and_then(|p| p.canonicalize().ok())
            && !all.is_empty()
        {
            assert_eq!(all[0].path, home);
        }
        for (i, drive) in all.iter().enumerate() {
            assert!(drive.number != 0 && drive.path.is_absolute());
            assert!(all[..i].iter().all(|d| d.number != drive.number));
        }
    }
    #[test]
    fn only_folders_that_stay() {
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        check(&here.join("not there yet")).unwrap();
        for path in ["relative", "/proc/new", "/sys/new", "/dev/shm/new"] {
            assert!(check(Path::new(path)).is_err(), "{path}");
        }
    }
    #[test]
    fn odd_bytes_in_names_survive() {
        assert_eq!(unescape(b"/a\xffb").as_os_str().as_bytes(), b"/a\xffb");
        assert_eq!(unescape(b"/end\\04"), Path::new("/end\\04"));
    }
}
