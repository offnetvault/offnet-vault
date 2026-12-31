//! Local drive matching and optional details from the system. Do not expose PnP IDs.
use crate::catalog::{Catalog, plain};
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub fn matches(root: &Path) -> bool {
    plain(root)
        .and_then(|_| plain(&root.join("Kit")))
        .and_then(|_| plain(&root.join("Kit/catalog.json")))
        .and_then(|_| Catalog::ensure_root(root))
        .is_ok()
}
pub fn select(candidates: impl Iterator<Item = PathBuf>) -> Result<PathBuf> {
    let mut valid = candidates.filter(|x| matches(x));
    let first = valid.next();
    ensure!(
        valid.next().is_none(),
        "Multiple archives found. Use --root to select one."
    );
    first.ok_or_else(|| {
        anyhow::anyhow!(if cfg!(windows) {
            r"Use --root DRIVE:\OfflineVault"
        } else {
            "Use --root FOLDER/OfflineVault"
        })
    })
}
pub fn info(s: &crate::runtime::Shared) -> Result<Value> {
    #[cfg(windows)]
    if let Ok(letter) = crate::backup::source_drive(s)
        && !s.temporary
    {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _guard = LOCK
            .try_lock()
            .map_err(|_| anyhow::anyhow!("Drive information is already being checked."))?;
        if let Some(report) = letter.chars().next().and_then(windows::inspect) {
            return Ok(report);
        }
    }
    #[cfg(not(windows))]
    if !s.temporary
        && let Some(report) = linux::inspect(&s.root)
    {
        return Ok(report);
    }
    let _ = s;
    Ok(json!({"message":"Drive details are unavailable. File checks still work."}))
}

/// Linux describes each disk in small text files. Nothing here opens a disk.
#[cfg(not(windows))]
mod linux {
    use serde_json::{Value, json};
    use std::{fs, path::Path};

    pub(super) fn inspect(root: &Path) -> Option<Value> {
        let mut disk = crate::mounts::device(root)?;
        // Encrypted drives lie on top of another one. Follow a single one only.
        for _ in 0..4 {
            let mut below = fs::read_dir(disk.join("slaves"))
                .into_iter()
                .flatten()
                .flatten();
            let Some(next) = below.next() else { break };
            if below.next().is_some() {
                return None;
            }
            disk = next.path().canonicalize().ok()?;
        }
        if disk.join("partition").exists() {
            disk.pop();
        }
        let read = |path: &Path| {
            let text = fs::read_to_string(path).ok()?;
            Some(text.trim().to_owned()).filter(|t| !t.is_empty())
        };
        let name = disk.file_name()?.to_str()?;
        let usb = disk
            .ancestors()
            .find(|p| p.join("idVendor").exists() && p.join("speed").exists());
        let bus = if usb.is_some() {
            "USB"
        } else if name.starts_with("nvme") {
            "NVMe"
        } else if name.starts_with("mmcblk") {
            "SD"
        } else if disk.to_str()?.contains("/ata") {
            "SATA"
        } else if name.starts_with("sd") {
            "SCSI"
        } else if name.starts_with("vd") || name.starts_with("xvd") {
            "Virtual"
        } else {
            return None;
        };
        let (mut link, mut limited) = ("", false);
        if let Some(port) = usb {
            link = match read(&port.join("speed"))?.as_str() {
                "1.5" => "Low speed",
                "12" => "Full speed",
                "480" => "High speed (USB 2.0)",
                "5000" => "SuperSpeed",
                "10000" | "20000" | "40000" => "SuperSpeedPlus",
                _ => "",
            };
            limited = link.ends_with("speed") || link.ends_with("(USB 2.0)");
            limited &= fs::read(port.join("bos_descriptors")).is_ok_and(|b| superspeed(&b));
        }
        let model = read(&disk.join("device/model"));
        Some(json!({"bus":bus,"health":null,"model":model,"link":link,"limited":limited}))
    }
    // The device lists what it can do. Look for 5 Gbit/s in the USB 3 entry.
    fn superspeed(mut list: &[u8]) -> bool {
        while let Some(&length) = list.first() {
            let Some((entry, rest)) = list.split_at_checked(usize::from(length)) else {
                break;
            };
            if entry.len() >= 6 && entry[1] == 0x10 && entry[2] == 3 {
                return entry[4] & 8 != 0;
            }
            if length == 0 {
                break;
            }
            list = rest;
        }
        false
    }
    #[test]
    fn reads_the_usb_capability_list() {
        let head = [5, 15, 22, 0, 2];
        let usb2 = [7, 16, 2, 6, 0, 0, 0];
        let fast = [10, 16, 3, 0, 14, 0, 1, 10, 255, 7];
        assert!(superspeed(&[&head[..], &usb2, &fast].concat()));
        assert!(!superspeed(&[&head[..], &usb2].concat()));
        let slow = [10, 16, 3, 0, 6, 0, 1, 10, 255, 7];
        assert!(!superspeed(&[&head[..], &slow].concat()));
        for broken in [&[][..], &[0], &[9, 16, 3], &[0, 0, 0, 0]] {
            assert!(!superspeed(broken));
        }
    }
}

#[cfg(windows)]
mod windows {
    use serde_json::{Value, json};
    use std::{
        os::windows::process::CommandExt,
        path::PathBuf,
        process::{Command, Stdio},
        time::{Duration, Instant},
    };
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE},
        Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING},
        System::IO::DeviceIoControl,
    };

    pub(super) fn inspect(letter: char) -> Option<Value> {
        if !letter.is_ascii_uppercase() {
            return None;
        }
        let sys =
            PathBuf::from(std::env::var_os("SystemRoot")?).join(r"System32\WindowsPowerShell\v1.0");
        let mut child = Command::new(sys.join("powershell.exe"))
            .current_dir(&sys)
            .env("PSModulePath", sys.join("Modules"))
            .env("VAULT_VOLUME", letter.to_string())
            .args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                include_str!("../native/drive.ps1"),
            ])
            .creation_flags(0x08000000)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let started = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) if status.success() => break,
                Ok(None) if started.elapsed() < Duration::from_secs(12) => {
                    std::thread::sleep(Duration::from_millis(70))
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
            }
        }
        let raw: Value = serde_json::from_slice(&child.wait_with_output().ok()?.stdout).ok()?;
        let (link, limited) = usb(&raw).unwrap_or(("", false));
        Some(
            json!({"bus":raw["bus"].as_str()?,"health":raw["health"],"model":raw["model"],"link":link,"limited":limited}),
        )
    }
    struct Hub(HANDLE);
    impl Drop for Hub {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
    impl Hub {
        fn query(&self, request: u32, data: &mut [u8]) -> Option<usize> {
            if !matches!(request, 274 | 279) {
                return None;
            }
            let len = data.len() as u32;
            let ptr = data.as_mut_ptr().cast();
            let mut n = 0;
            // Synchronous, buffered USB connection info EX or EX_V2. No disk handle is opened.
            let success = unsafe {
                DeviceIoControl(
                    self.0,
                    (0x22 << 16) | (request << 2),
                    ptr,
                    len,
                    ptr,
                    len,
                    &mut n,
                    std::ptr::null_mut(),
                )
            };
            (success != 0 && n <= len).then_some(n as usize)
        }
    }
    fn usb(v: &Value) -> Option<(&'static str, bool)> {
        if v["bus"] != "USB" {
            return None;
        }
        let parent = v["parent"].as_str()?;
        let port = u8::try_from(v["port"].as_u64()?).ok()?;
        let vendor = u16::try_from(v["vendor"].as_u64()?).ok()?;
        let product = u16::try_from(v["product"].as_u64()?).ok()?;
        if port == 0
            || !parent.starts_with("USB\\")
            || !parent
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"\\&_-".contains(&b))
        {
            return None;
        }
        let name = format!(
            r"\\?\{}#{{f18a0e88-c30c-11d0-8815-00a0c906bed8}}",
            parent.replace('\\', "#")
        )
        .encode_utf16()
        .chain([0])
        .collect::<Vec<_>>();
        let handle = unsafe {
            CreateFileW(
                name.as_ptr(),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return None;
        }
        let hub = Hub(handle);
        let mut descriptor = [0u8; 4096];
        descriptor[0] = port;
        let n = hub.query(274, &mut descriptor)?;
        let mut extended = [0u8; 16];
        extended[0] = port;
        extended[4] = 16;
        extended[8] = 4;
        let flags = (hub.query(279, &mut extended) == Some(16) && extended[0] == port)
            .then_some(extended[12]);
        classify(&descriptor[..n], port, vendor, product, flags)
    }
    fn classify(
        d: &[u8],
        port: u8,
        vendor: u16,
        product: u16,
        flags: Option<u8>,
    ) -> Option<(&'static str, bool)> {
        if d.len() < 35
            || d[0] != port
            || d[12..14] != vendor.to_le_bytes()
            || d[14..16] != product.to_le_bytes()
            || d[24] != 0
            || d[31..35] != 1u32.to_le_bytes()
        {
            return None;
        }
        let flags = flags.unwrap_or_default();
        if flags & 4 != 0 {
            return Some(("SuperSpeedPlus", false));
        }
        if flags & 1 != 0 || d[23] == 3 {
            return Some(("SuperSpeed", false));
        }
        let speed = ["Low speed", "Full speed", "High speed (USB 2.0)"].get(d[23] as usize)?;
        Some((*speed, flags & 2 != 0))
    }
    #[test]
    fn slower_link_needs_a_matching_connected_device_and_capability() {
        let mut d = [0u8; 35];
        d[0] = 5;
        d[12] = 10;
        d[14] = 11;
        d[31] = 1;
        d[23] = 2;
        assert!(classify(&d, 5, 10, 11, Some(2)).unwrap().1);
        assert!(!classify(&d, 5, 10, 11, None).unwrap().1);
        assert_eq!(
            classify(&d, 5, 10, 11, Some(3)),
            Some(("SuperSpeed", false))
        );
        assert_eq!(classify(&d, 5, 10, 12, Some(2)), None);
        assert_eq!(classify(&d[..10], 5, 10, 11, Some(2)), None);
        d[31] = 0;
        assert_eq!(classify(&d, 5, 10, 11, Some(2)), None);
    }
}
#[test]
fn only_one_matching_archive_is_accepted() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let first = dir.path().join("A");
    let second = dir.path().join("B");
    let candidates = || [first.clone(), second.clone()].into_iter();
    assert!(select(candidates()).is_err());
    for drive in candidates() {
        std::fs::create_dir_all(drive.join("Kit"))?;
        std::fs::write(
            drive.join("Kit/catalog.json"),
            include_bytes!("../assets/catalog.json"),
        )?;
        if drive == first {
            assert_eq!(select(candidates())?, first)
        }
    }
    assert!(select(candidates()).is_err());
    Ok(())
}
